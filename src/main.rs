#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use capdial::audio::{self, Volume};
use capdial::dial::{Action, Button, Dial, Direction};
use capdial::osd::{Message, Osd};
use capdial::icon::{self, Icon};
use capdial::options::{self, Form};
use capdial::settings::{self, Operation, Output, Pair, Settings};
use capdial::{focus, media, spacemouse, startup};
use std::cell::{Cell, RefCell};
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const WM_TRAY: u32 = WM_APP + 1;
const WM_OPEN_SETTINGS: u32 = WM_APP + 2;
const WM_DAMAGED_SETTINGS: u32 = WM_APP + 3;
const TRAY_CLASS: PCWSTR = w!("CapDialTray");
const ID_PAUSE: usize = 1;
const ID_SETTINGS: usize = 2;
const ID_QUIT: usize = 3;
const LOGIN_TIMER: usize = 1;
const PRESS_TIMER: usize = 2;
/// At login a USB dongle can show up a little after the desktop does.
const LOGIN_WAIT_SECS: u64 = 90;
/// After this pause the volume is read again, in case something else changed it.
const VOLUME_STALE_MS: u128 = 400;

struct App {
    osd: Osd,
    start: Instant,
    settings: RefCell<Settings>,
    paused: Cell<bool>,
    dial: RefCell<Dial>,
    volume: RefCell<Option<(Volume, Instant)>>,
    /// What the last press is for, once it can no longer become a double press.
    waiting: RefCell<Option<Operation>>,
    /// The output the last press muted, for a double press to undo.
    muted_by_press: RefCell<Option<Volume>>,
    icons: [HICON; 2],
    taskbar_created: u32,
}

thread_local! { static APP: RefCell<Option<std::rc::Rc<App>>> = const { RefCell::new(None) }; }

fn app() -> Option<std::rc::Rc<App>> { APP.with(|a| a.borrow().clone()) }

impl App {
    fn on_input(&self, hwnd: HWND, lparam: LPARAM) {
        let suspended = self.paused.get() || self.settings.borrow().ignores(&focus::program_in_front());
        let now = self.start.elapsed().as_millis() as u64;
        for motion in spacemouse::read(lparam) {
            let action = self.dial.borrow_mut().moved(now, motion, suspended);
            match action {
                Some(Action::Volume(by)) => self.change_volume(by),
                Some(Action::Press) => self.press(hwnd),
                Some(Action::DoublePress) => self.double_press(hwnd),
                Some(Action::Hold) => {
                    self.finish_waiting(hwnd);
                    let operation = self.settings.borrow().controls.hold.clone();
                    self.perform(hwnd, operation, None);
                }
                Some(Action::Button(button)) => {
                    let controls = self.settings.borrow().controls.clone();
                    self.perform(hwnd, if button == Button::Left { controls.left_button } else { controls.right_button }, None);
                }
                Some(Action::Tilt { to, again }) => self.tilt(hwnd, to, again),
                None => {}
            }
        }
    }

    /// Mutes at once, for a double press to undo. Everything else waits until it can no longer become a double press,
    /// also ending a mute, which would let out a burst of sound.
    fn press(&self, hwnd: HWND) {
        self.finish_waiting(hwnd);
        self.muted_by_press.take();
        let controls = self.settings.borrow().controls.clone();
        match controls.press {
            now if controls.double_press == Operation::Nothing => return self.perform(hwnd, now, None),
            Operation::Nothing => return,
            Operation::Mute => self.with_volume(|v| {
                if v.shown().1 {
                    self.waiting.replace(Some(Operation::Mute));
                    return Ok(v.shown());
                }
                let shown = v.set_muted(true)?;
                self.muted_by_press.replace(Some(v.clone()));
                Ok(shown)
            }),
            later => { self.waiting.replace(Some(later)); }
        }
        // A little longer than the dial waits, so it can't happen just before a second press.
        if self.waiting.borrow().is_some() { unsafe { SetTimer(Some(hwnd), PRESS_TIMER, controls.double_press_ms as u32 + 50, None); } }
    }

    fn double_press(&self, hwnd: HWND) {
        self.waiting.take();
        let undo = self.muted_by_press.take();
        let operation = self.settings.borrow().controls.double_press.clone();
        self.perform(hwnd, operation, undo);
    }

    /// Does what the last press was for, if that is still to come.
    fn finish_waiting(&self, hwnd: HWND) {
        unsafe { let _ = KillTimer(Some(hwnd), PRESS_TIMER); }
        match self.waiting.take() {
            // Not the other way round: turning the volume up may have ended the mute already.
            Some(Operation::Mute) => self.with_volume(|v| v.set_muted(false)),
            Some(operation) => self.perform(hwnd, operation, None),
            None => {}
        }
    }

    /// `undo`: the output that the first half of a double press muted.
    fn perform(&self, hwnd: HWND, operation: Operation, undo: Option<Volume>) {
        match &operation {
            Operation::NextOutput => return self.switch_output(hwnd, undo, audio::next_output),
            Operation::Output(device) => return self.switch_output(hwnd, undo, |outputs, connected, _| audio::output_named(outputs, connected, device)),
            _ => {}
        }
        if let Some(mut muted) = undo {
            let _ = muted.set_muted(false);
            self.volume.take();
        }
        match operation {
            Operation::Mute => self.with_volume(|v| v.set_muted(!v.shown().1)),
            Operation::PlayPause => self.skip(media::play_pause(), Message::PlayPause),
            Operation::NextTrack => self.skip(media::track(true), Message::Track { next: true }),
            Operation::PreviousTrack => self.skip(media::track(false), Message::Track { next: false }),
            // Posted, because the window runs its own message loop until it is closed.
            Operation::OpenSettings => unsafe { let _ = PostMessageW(Some(hwnd), WM_OPEN_SETTINGS, WPARAM(0), LPARAM(0)); },
            Operation::Nothing | Operation::NextOutput | Operation::Output(_) => {}
        }
    }

    fn skip(&self, done: bool, message: Message) { self.osd.show(if done { message } else { Message::Text("Couldn't do that".into()) }); }

    fn tilt(&self, hwnd: HWND, to: Direction, again: bool) {
        let forward = matches!(to, Direction::Right | Direction::Forward);
        let sideways = matches!(to, Direction::Left | Direction::Right);
        let controls = self.settings.borrow().controls.clone();
        if controls.youtube && focus::youtube_in_front() {
            // YouTube shows what it does itself, and the pop-up would cover its progress bar.
            let done = if sideways { media::seek(forward) } else { again || media::chapter(forward) };
            if !done { self.osd.show(Message::Text("Couldn't skip".into())); }
            return;
        }
        if again { return; }
        match if sideways { controls.tilt_sideways } else { controls.tilt_front } {
            Pair::Nothing => {}
            Pair::Tracks => self.perform(hwnd, if forward { Operation::NextTrack } else { Operation::PreviousTrack }, None),
            Pair::Outputs if forward => self.perform(hwnd, Operation::NextOutput, None),
            Pair::Outputs => self.switch_output(hwnd, None, |outputs, connected, current| {
                let backwards: Vec<Output> = outputs.iter().rev().cloned().collect();
                audio::next_output(&backwards, connected, current)
            }),
        }
    }

    fn change_volume(&self, by: f32) { self.with_volume(|v| v.change(by)) }

    /// Does something to the volume and shows the result.
    fn with_volume(&self, act: impl FnOnce(&mut Volume) -> windows::core::Result<(i32, bool)>) {
        // Taken out rather than borrowed: audio calls can let other window messages in.
        let volume = self.volume.take().filter(|(_, used)| used.elapsed().as_millis() < VOLUME_STALE_MS).map(|(v, _)| Ok(v)).unwrap_or_else(Volume::open);
        let result = volume.and_then(|mut v| { let shown = act(&mut v)?; Ok((v, shown)) });
        match result {
            Ok((v, (percent, muted))) => {
                self.volume.replace(Some((v, Instant::now())));
                self.osd.show(Message::Volume { percent, muted });
            }
            Err(_) => self.osd.show(Message::Text("No audio output".into())),
        }
    }

    /// `pick` gets the chosen outputs, the connected ones and the current one.
    fn switch_output(&self, hwnd: HWND, undo: Option<Volume>, pick: impl FnOnce(&[Output], &[(String, String)], &str) -> Result<(String, String), String>) {
        self.stop_waiting(hwnd);
        self.volume.take();
        let outputs = self.settings.borrow().outputs.clone();
        let trouble = || "Couldn't switch".to_string();
        let switched = audio::connected().map_err(|_| trouble()).and_then(|all| {
            let (label, id) = pick(&outputs, &all, &audio::default_id().unwrap_or_default())?;
            audio::set_default(&id).map_err(|_| trouble())?;
            let headphones = all.iter().any(|(i, name)| *i == id && audio::is_headphones(name));
            Ok((label, id, headphones))
        });
        // After the switch, so the old output doesn't sound for a moment.
        if let Some(mut old) = undo { let _ = old.set_muted(false); }
        self.osd.show(match switched {
            Ok((label, id, headphones)) => Message::Output { label, headphones, level: Volume::open_id(&id).ok().map(|v| v.shown()) },
            Err(why) => Message::Text(why),
        });
    }

    /// Goes to the output chosen for login, once it is there.
    fn try_login_output(&self, hwnd: HWND) {
        let Some(chosen) = self.settings.borrow().login_output.clone() else { return self.stop_waiting(hwnd) };
        let all = audio::connected().unwrap_or_default();
        let done = audio::find(&all, &chosen).is_some_and(|id| audio::set_default(id).is_ok());
        if done || self.start.elapsed().as_secs() > LOGIN_WAIT_SECS { self.stop_waiting(hwnd); }
    }

    fn stop_waiting(&self, hwnd: HWND) { unsafe { let _ = KillTimer(Some(hwnd), LOGIN_TIMER); } }

    fn open_settings(&self) {
        let before = Form { settings: self.settings.borrow().clone(), start_with_windows: startup::is_enabled() };
        let names: Vec<String> = audio::connected().unwrap_or_default().into_iter().map(|(_, name)| name).collect();
        let Some(after) = options::ask(&before, &names) else { return };
        self.dial.borrow_mut().apply(&after.settings);
        self.osd.set_size(after.settings.dial_size);
        let resized = after.settings.dial_size != before.settings.dial_size;
        let saved = after.settings.save(&settings::dir()).is_ok();
        self.settings.replace(after.settings);
        let started = after.start_with_windows == before.start_with_windows || startup::set(after.start_with_windows).is_ok();
        if !(saved && started) { self.osd.show(Message::Text("Couldn't save that".into())); } else if resized { self.change_volume(0.0); }
    }

    fn notify(&self, hwnd: HWND, message: NOTIFY_ICON_MESSAGE) {
        let paused = self.paused.get();
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: self.icons[paused as usize],
            ..Default::default()
        };
        let tip = if paused { "CapDial (paused)" } else { "CapDial: twist for volume, click here for Settings" };
        for (to, from) in data.szTip.iter_mut().zip(tip.encode_utf16().take(127)) { *to = from; }
        unsafe { let _ = Shell_NotifyIconW(message, &data); }
    }

    fn show_menu(&self, hwnd: HWND) {
        let command = unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let item = |id: usize, checked: bool, text: PCWSTR| { let _ = AppendMenuW(menu, MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED }, id, text); };
            item(ID_PAUSE, self.paused.get(), w!("Pause"));
            item(ID_SETTINGS, false, w!("Settings…"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            item(ID_QUIT, false, w!("Quit"));
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            // Without this the menu stays open when you click elsewhere (documented TrackPopupMenu quirk).
            let _ = SetForegroundWindow(hwnd);
            let command = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, at.x, at.y, None, hwnd, None).0 as usize;
            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            command
        };
        match command {
            ID_PAUSE => {
                self.paused.set(!self.paused.get());
                self.notify(hwnd, NIM_MODIFY);
            }
            ID_SETTINGS => self.open_settings(),
            ID_QUIT => unsafe { let _ = DestroyWindow(hwnd); },
            _ => {}
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(app) = app() {
        match msg {
            WM_INPUT => app.on_input(hwnd, lparam),
            WM_TIMER if wparam.0 == LOGIN_TIMER => {
                app.try_login_output(hwnd);
                return LRESULT(0);
            }
            WM_TIMER if wparam.0 == PRESS_TIMER => {
                app.finish_waiting(hwnd);
                return LRESULT(0);
            }
            WM_OPEN_SETTINGS => {
                app.open_settings();
                return LRESULT(0);
            }
            WM_DAMAGED_SETTINGS => {
                let text = format!("CapDial couldn't read its settings, so it is using the standard ones.\n\nChoose your outputs again in the window that opens next. The damaged file is kept as {}.", settings::dir().join(settings::DAMAGED).display());
                unsafe { MessageBoxW(None, PCWSTR(capdial::wide(&text).as_ptr()), w!("CapDial"), MB_OK | MB_ICONWARNING | MB_SETFOREGROUND); }
                app.open_settings();
                return LRESULT(0);
            }
            WM_TRAY => {
                if matches!(lparam.0 as u32, WM_LBUTTONUP | WM_RBUTTONUP) { app.show_menu(hwnd); }
                return LRESULT(0);
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0); }
                return LRESULT(0);
            }
            // Explorer restarted: the icon has to be added again.
            m if m == app.taskbar_created => app.notify(hwnd, NIM_ADD),
            _ => {}
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn main() -> windows::core::Result<()> {
    unsafe {
        let _one = CreateMutexW(None, false, w!("CapDialRunning"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Started a second time, most likely by someone looking for it.
            if let Ok(running) = FindWindowW(TRAY_CLASS, None) { let _ = PostMessageW(Some(running), WM_OPEN_SETTINGS, WPARAM(0), LPARAM(0)); }
            return Ok(());
        }
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;

        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wnd_proc), hInstance: instance.into(), lpszClassName: TRAY_CLASS, ..Default::default() });
        // Hidden but not message-only: only ordinary windows are told when Explorer restarts.
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, TRAY_CLASS, w!("CapDial"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None)?;
        let size = GetSystemMetrics(SM_CXSMICON).max(16);
        let damaged = Settings::keep_damaged(&settings::dir());
        let settings = Settings::load(&settings::dir());
        let mut dial = Dial::default();
        dial.apply(&settings);
        let osd = Osd::create()?;
        osd.set_size(settings.dial_size);
        let app = std::rc::Rc::new(App {
            osd,
            start: Instant::now(),
            paused: Cell::new(false),
            settings: RefCell::new(settings),
            dial: RefCell::new(dial),
            volume: RefCell::new(None),
            waiting: RefCell::new(None),
            muted_by_press: RefCell::new(None),
            icons: [icon::load(Icon::Normal, size)?, icon::load(Icon::Paused, size)?],
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
        });
        APP.with(|a| *a.borrow_mut() = Some(app.clone()));
        app.notify(hwnd, NIM_ADD);
        startup::repair();
        spacemouse::listen(hwnd)?;
        if damaged { let _ = PostMessageW(Some(hwnd), WM_DAMAGED_SETTINGS, WPARAM(0), LPARAM(0)); }
        if std::env::args().any(|a| a == startup::LOGIN) {
            SetTimer(Some(hwnd), LOGIN_TIMER, 3000, None);
            app.try_login_output(hwnd);
        } else if !Settings::exist(&settings::dir()) {
            // The first time: switching does nothing until outputs are chosen.
            let _ = PostMessageW(Some(hwnd), WM_OPEN_SETTINGS, WPARAM(0), LPARAM(0));
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        app.notify(hwnd, NIM_DELETE);
    }
    Ok(())
}
