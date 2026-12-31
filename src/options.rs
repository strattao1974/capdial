//! The Settings window.

use crate::icon::{self, Icon};
use crate::settings::{Controls, DialSize, Firmness, Operation, Output, Pair, Settings, Speed};
use crate::audio::short_name;
use crate::{audio, focus, wide};
use std::cell::{Cell, RefCell};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

pub const CLASS: PCWSTR = w!("CapDialSettings");
const SPEEDS: [(Speed, &str); 3] = [(Speed::Slow, "Slow"), (Speed::Normal, "Normal"), (Speed::Fast, "Fast")];
const FIRMNESSES: [(Firmness, &str); 3] = [(Firmness::Light, "Light"), (Firmness::Normal, "Normal"), (Firmness::Firm, "Firm")];
const SIZES: [(DialSize, &str); 3] = [(DialSize::Small, "Small"), (DialSize::Medium, "Medium"), (DialSize::Large, "Large")];
const PAIRS: [(Pair, &str); 3] = [(Pair::Nothing, "Nothing"), (Pair::Tracks, "Previous / next track"), (Pair::Outputs, "Previous / next output")];
const DOUBLES: [(u64, &str); 5] = [(300, "0.3 seconds"), (400, "0.4 seconds"), (500, "0.5 seconds"), (600, "0.6 seconds"), (800, "0.8 seconds")];
const HOLDS: [(u64, &str); 5] = [(500, "0.5 seconds"), (600, "0.6 seconds"), (800, "0.8 seconds"), (1000, "1 second"), (1500, "1.5 seconds")];

pub const ID_STARTUP: i32 = 10;
pub const ID_LOGIN: i32 = 11;
pub const ID_SPEED: i32 = 12;
pub const ID_FIRMNESS: i32 = 13;
pub const ID_PROGRAMS: i32 = 14;
pub const ID_REMOVE: i32 = 15;
pub const ID_OPEN: i32 = 16;
pub const ID_ADD: i32 = 17;
pub const ID_SIZE: i32 = 18;
pub const ID_YOUTUBE: i32 = 19;
pub const ID_TILT_SIDEWAYS: i32 = 20;
pub const ID_TILT_FRONT: i32 = 21;
pub const ID_DOUBLE: i32 = 22;
pub const ID_HOLD: i32 = 23;
pub const ID_TABS: i32 = 24;
/// Plus the row.
pub const ID_TICK: i32 = 100;
pub const ID_NAME: i32 = 200;
/// Plus 0 for press, 1 for double press, 2 for hold, 3 for the left button and 4 for the right one.
pub const ID_OPERATION: i32 = 300;

const WIDTH: i32 = 570;
const ROW: i32 = 28;
/// Where a page starts, below the tabs.
const TOP: i32 = 50;

#[derive(Clone, Debug, PartialEq)]
pub struct Form { pub settings: Settings, pub start_with_windows: bool }

struct Row { device: String, tick: HWND, name: HWND }

struct State { rows: Vec<Row>, speed: HWND, firmness: HWND, size: HWND, operations: [HWND; 5], choices: Vec<Operation>, tilts: [HWND; 2], youtube: HWND, double: HWND, hold: HWND, tabs: HWND, pages: Vec<(HWND, usize)>, startup: HWND, login: HWND, logins: Vec<Option<String>>, list: HWND, programs: Vec<String>, open: HWND, result: Option<Form> }

thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }

/// Every output to offer: the chosen ones in their order, then the rest. The flag says whether it is connected.
pub fn output_rows(settings: &Settings, connected: &[String]) -> Vec<(Output, bool, bool)> {
    let mut rows: Vec<(Output, bool, bool)> = settings.outputs.iter().map(|o| {
        let found = connected.iter().find(|name| audio::is_device(name, &o.device));
        (Output { device: found.cloned().unwrap_or_else(|| o.device.clone()), label: o.label.clone() }, true, found.is_some())
    }).collect();
    for name in connected {
        if !rows.iter().any(|(o, _, _)| o.device == *name) { rows.push((Output { device: name.clone(), label: short_name(name) }, false, true)); }
    }
    rows
}

/// Everything a press or a button can do, with its name. `used` outputs that aren't offered are added.
fn operations(offered: &[(Output, bool, bool)], used: &[&Operation]) -> Vec<(Operation, String)> {
    let mut all: Vec<(Operation, String)> = [
        (Operation::Nothing, "Nothing"), (Operation::Mute, "Mute"), (Operation::NextOutput, "Next output"), (Operation::PlayPause, "Play / pause"),
        (Operation::NextTrack, "Next track"), (Operation::PreviousTrack, "Previous track"), (Operation::OpenSettings, "Open Settings"),
    ].map(|(o, name)| (o, name.to_string())).to_vec();
    all.extend(offered.iter().map(|(o, _, _)| (Operation::Output(o.device.clone()), format!("Go to {}", o.label))));
    for operation in used {
        if let Operation::Output(device) = operation && position(&all, operation).is_none() { all.push(((*operation).clone(), format!("Go to {}", short_name(device)))); }
    }
    all
}

fn position(all: &[(Operation, String)], wanted: &Operation) -> Option<usize> {
    all.iter().position(|(o, _)| match (o, wanted) {
        (Operation::Output(here), Operation::Output(saved)) => audio::is_device(here, saved) || audio::is_device(saved, here),
        _ => o == wanted,
    })
}

/// Controls made while `page` is `EVERY_PAGE` show on both tabs.
struct Ui { hwnd: HWND, font: HFONT, scale: f32, page: Cell<usize>, pages: RefCell<Vec<(HWND, usize)>> }
const EVERY_PAGE: usize = usize::MAX;

impl Ui {
    fn new() -> Option<Self> {
        unsafe {
            let instance = GetModuleHandleW(None).ok()?;
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wnd_proc), hInstance: instance.into(), lpszClassName: CLASS, hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut _), hCursor: LoadCursorW(None, IDC_ARROW).ok()?, ..Default::default() });
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, w!("CapDial settings"), WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU, CW_USEDEFAULT, CW_USEDEFAULT, 100, 100, None, None, Some(instance.into()), None).ok()?;
            let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
            for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
                if let Ok(icon) = icon::load(Icon::Normal, GetSystemMetrics(metric)) { SendMessageW(hwnd, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(icon.0 as isize))); }
            }
            let font = CreateFontW(-(12.0 * scale).round() as i32, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
            Some(Self { hwnd, font, scale, page: Cell::new(EVERY_PAGE), pages: RefCell::default() })
        }
    }

    fn s(&self, v: i32) -> i32 { (v as f32 * self.scale).round() as i32 }

    fn child(&self, class: PCWSTR, text: &str, style: WINDOW_STYLE, (x, y, w, h): (i32, i32, i32, i32), id: i32) -> HWND {
        unsafe {
            let ex = if class == w!("EDIT") || class == w!("LISTBOX") { WS_EX_CLIENTEDGE } else { WINDOW_EX_STYLE(0) };
            let hwnd = CreateWindowExW(ex, class, PCWSTR(wide(text).as_ptr()), WS_CHILD | WS_VISIBLE | style, self.s(x), self.s(y), self.s(w), self.s(h), Some(self.hwnd), Some(HMENU(id as usize as *mut _)), None, None).unwrap_or_default();
            SendMessageW(hwnd, WM_SETFONT, Some(WPARAM(self.font.0 as usize)), Some(LPARAM(1)));
            if self.page.get() != EVERY_PAGE { self.pages.borrow_mut().push((hwnd, self.page.get())); }
            hwnd
        }
    }

    fn label(&self, text: &str, x: i32, y: i32, w: i32) { self.child(w!("STATIC"), text, WINDOW_STYLE(0), (x, y, w, 18), -1); }

    fn combo(&self, items: &[&str], selected: usize, at: (i32, i32, i32), id: i32) -> HWND {
        let combo = self.child(WC_COMBOBOXW, "", WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE(CBS_DROPDOWNLIST as u32), (at.0, at.1, at.2, 240), id);
        for item in items { add(combo, CB_ADDSTRING, item); }
        send(combo, CB_SETCURSEL, selected, 0);
        combo
    }

    fn tabs(&self, names: &[&str], at: (i32, i32, i32, i32)) -> HWND {
        unsafe { let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_TAB_CLASSES }); }
        let tabs = self.child(WC_TABCONTROLW, "", WS_TABSTOP, at, ID_TABS);
        for (i, name) in names.iter().enumerate() {
            let mut name = wide(name);
            let item = TCITEMW { mask: TCIF_TEXT, pszText: windows::core::PWSTR(name.as_mut_ptr()), ..Default::default() };
            send(tabs, TCM_INSERTITEMW, i, &item as *const _ as isize);
        }
        tabs
    }

    /// A label with a list to choose from after it; `y` moves on to the next row.
    fn choice<T: PartialEq>(&self, label: &str, choices: &[(T, &str)], now: &T, default: usize, y: &mut i32, id: i32) -> HWND {
        self.label(label, 16, *y + 4, 160);
        let combo = self.combo(&choices.iter().map(|c| c.1).collect::<Vec<_>>(), choices.iter().position(|c| c.0 == *now).unwrap_or(default), (190, *y, 240), id);
        *y += 32;
        combo
    }

    fn tick(&self, text: &str, on: bool, at: (i32, i32, i32), id: i32) -> HWND {
        let tick = self.child(w!("BUTTON"), &text.replace('&', "&&"), WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32), (at.0, at.1, at.2, 22), id);
        send(tick, BM_SETCHECK, if on { BST_CHECKED.0 as usize } else { 0 }, 0);
        tick
    }

    fn show(&self, height: i32) {
        unsafe {
            let mut r = RECT { left: 0, top: 0, right: self.s(WIDTH), bottom: self.s(height) };
            let _ = AdjustWindowRectEx(&mut r, WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU, false, WINDOW_EX_STYLE(0));
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let _ = SetWindowPos(self.hwnd, None, (sw - w) / 2, ((sh - h) / 2).max(0), w, h, SWP_NOZORDER);
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    /// Runs until the window is closed; the cap and the tray keep working meanwhile.
    fn run(&self) {
        unsafe {
            let mut msg = MSG::default();
            while IsWindow(Some(self.hwnd)).as_bool() {
                match GetMessageW(&mut msg, None, 0, 0).0 {
                    0 => { PostQuitMessage(msg.wParam.0 as i32); break; }
                    -1 => break,
                    _ => {}
                }
                if IsDialogMessageW(self.hwnd, &msg).as_bool() { continue; }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(Some(self.hwnd)).as_bool() { let _ = DestroyWindow(self.hwnd); }
            let _ = DeleteObject(self.font.into());
        }
    }
}

fn send(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize { unsafe { SendMessageW(hwnd, msg, Some(WPARAM(w)), Some(LPARAM(l))).0 } }

fn add(hwnd: HWND, msg: u32, text: &str) { let t = wide(text); send(hwnd, msg, 0, t.as_ptr() as isize); }

fn text_of(hwnd: HWND) -> String {
    unsafe {
        let mut buffer = vec![0u16; GetWindowTextLengthW(hwnd) as usize + 1];
        let len = GetWindowTextW(hwnd, &mut buffer);
        String::from_utf16_lossy(&buffer[..len as usize])
    }
}

fn ticked(hwnd: HWND) -> bool { send(hwnd, BM_GETCHECK, 0, 0) == BST_CHECKED.0 as isize }

fn selected(combo: HWND) -> usize { send(combo, CB_GETCURSEL, 0, 0).max(0) as usize }

/// Blocks until closed. `None` when cancelled, or when the window is already open (it comes to the front).
pub fn ask(form: &Form, connected: &[String]) -> Option<Form> {
    unsafe {
        if STATE.with(|s| s.borrow().is_some()) {
            if let Ok(open) = FindWindowW(CLASS, None) { let _ = SetForegroundWindow(open); }
            return None;
        }
    }
    let ui = Ui::new()?;
    let settings = &form.settings;

    let tabs = ui.tabs(&["General", "Controls"], (12, 10, WIDTH - 24, 26));
    ui.page.set(0);
    ui.label("“Next output” goes through the ticked outputs", 16, TOP, 330);
    ui.label("Shown as", 396, TOP, 150);
    let mut y = TOP + 22;
    let offered = output_rows(settings, connected);
    let rows: Vec<Row> = offered.iter().enumerate().map(|(i, (output, on, here))| {
        let text = if *here { output.device.clone() } else { format!("{} (not connected)", output.device) };
        let tick = ui.tick(&text, *on, (16, y + 1, 372), ID_TICK + i as i32);
        let name = ui.child(w!("EDIT"), &output.label, WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32), (396, y, 158, 24), ID_NAME + i as i32);
        y += ROW;
        Row { device: output.device.clone(), tick, name }
    }).collect();

    y += 14;
    ui.label("Volume speed", 16, y + 4, 140);
    let speed = ui.combo(&SPEEDS.map(|s| s.1), SPEEDS.iter().position(|s| s.0 == settings.speed).unwrap_or(1), (160, y, 140), ID_SPEED);
    y += 32;
    ui.label("Dial size", 16, y + 4, 140);
    let size = ui.combo(&SIZES.map(|s| s.1), SIZES.iter().position(|s| s.0 == settings.dial_size).unwrap_or(1), (160, y, 140), ID_SIZE);

    y += 38;
    let startup = ui.tick("Start with Windows", form.start_with_windows, (16, y, 300), ID_STARTUP);
    y += 30;
    ui.label("Output at login", 16, y + 4, 140);
    let mut logins = vec![None];
    let mut names = vec!["Leave as it was"];
    for (output, _, _) in &offered { logins.push(Some(output.device.clone())); names.push(&output.device); }
    if let Some(chosen) = &settings.login_output && !offered.iter().any(|(o, _, _)| audio::is_device(&o.device, chosen)) {
        logins.push(Some(chosen.clone()));
        names.push(chosen);
    }
    let at = settings.login_output.as_ref().and_then(|chosen| logins.iter().position(|l| l.as_ref().is_some_and(|l| audio::is_device(l, chosen)))).unwrap_or(0);
    let login = ui.combo(&names, at, (160, y, 394), ID_LOGIN);
    unsafe { let _ = EnableWindow(login, form.start_with_windows); }

    y += 44;
    ui.label("CapDial does nothing while one of these programs is in front", 16, y, 500);
    y += 22;
    let list = ui.child(w!("LISTBOX"), "", WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE(LBS_NOINTEGRALHEIGHT as u32), (16, y, 438, 76), ID_PROGRAMS);
    ui.child(w!("BUTTON"), "Remove", WS_TABSTOP, (466, y, 88, 26), ID_REMOVE);
    y += 86;
    let open = ui.combo(&[], usize::MAX, (16, y + 1, 438), ID_OPEN);
    let cue = wide("Choose a program that is open now");
    send(open, CB_SETCUEBANNER, 0, cue.as_ptr() as isize);
    ui.child(w!("BUTTON"), "Add", WS_TABSTOP, (466, y, 88, 26), ID_ADD);

    let general_ends = y;
    ui.page.set(1);
    y = TOP - 4;
    let controls = &settings.controls;
    let used = [&controls.press, &controls.double_press, &controls.hold, &controls.left_button, &controls.right_button];
    let choices = operations(&offered, &used);
    let names: Vec<&str> = choices.iter().map(|c| c.1.as_str()).collect();
    let operation = |i: usize, label: &str, y: &mut i32| {
        ui.label(label, 16, *y + 4, 160);
        let combo = ui.combo(&names, position(&choices, used[i]).unwrap_or(0), (190, *y, 240), ID_OPERATION + i as i32);
        *y += 32;
        combo
    };
    let [press, double_press, hold_down] = ["Press", "Double press", "Hold down"].into_iter().enumerate().map(|(i, label)| operation(i, label, &mut y)).collect::<Vec<_>>().try_into().ok()?;
    let sideways = ui.choice("Tilt left / right", &PAIRS, &controls.tilt_sideways, 1, &mut y, ID_TILT_SIDEWAYS);
    let front = ui.choice("Tilt back / forward", &PAIRS, &controls.tilt_front, 0, &mut y, ID_TILT_FRONT);
    let youtube = ui.tick("With YouTube in front, tilt to skip and to change chapter instead", controls.youtube, (190, y, 370), ID_YOUTUBE);
    y += 34;
    let left = operation(3, "Left button", &mut y);
    let right = operation(4, "Right button", &mut y);
    y += 14;
    let firmness = ui.choice("Press firmness", &FIRMNESSES, &settings.firmness, 1, &mut y, ID_FIRMNESS);
    let double = ui.choice("Double press within", &DOUBLES, &controls.double_press_ms, 1, &mut y, ID_DOUBLE);
    let hold = ui.choice("Hold down for", &HOLDS, &controls.hold_ms, 1, &mut y, ID_HOLD);

    ui.page.set(EVERY_PAGE);
    y = general_ends.max(y - 26) + 46;
    ui.child(w!("BUTTON"), "Save", WS_TABSTOP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32), (370, y, 88, 28), IDOK.0);
    ui.child(w!("BUTTON"), "Cancel", WS_TABSTOP, (466, y, 88, 28), IDCANCEL.0);

    STATE.with(|s| *s.borrow_mut() = Some(State { rows, speed, firmness, size, operations: [press, double_press, hold_down, left, right], choices: choices.into_iter().map(|c| c.0).collect(), tilts: [sideways, front], youtube, double, hold, tabs, pages: ui.pages.take(), startup, login, logins, list, programs: settings.ignored_programs.clone(), open, result: None }));
    show_programs();
    show_page();
    ui.show(y + 44);
    ui.run();
    STATE.with(|s| s.borrow_mut().take())?.result
}

// Window calls below can come straight back into wnd_proc, so none is made while STATE is borrowed for writing.

fn show_page() {
    let Some((tabs, pages)) = STATE.with(|s| s.borrow().as_ref().map(|s| (s.tabs, s.pages.clone()))) else { return };
    let page = send(tabs, TCM_GETCURSEL, 0, 0).max(0) as usize;
    for (control, on) in pages { unsafe { let _ = ShowWindow(control, if on == page { SW_SHOW } else { SW_HIDE }); } }
}

fn show_programs() {
    let Some((list, programs)) = STATE.with(|s| s.borrow().as_ref().map(|s| (s.list, s.programs.clone()))) else { return };
    send(list, LB_RESETCONTENT, 0, 0);
    for p in &programs { add(list, LB_ADDSTRING, p); }
}

fn offer_open_programs() {
    let Some((open, programs)) = STATE.with(|s| s.borrow().as_ref().map(|s| (s.open, s.programs.clone()))) else { return };
    send(open, CB_RESETCONTENT, 0, 0);
    for name in focus::open_programs() {
        if !programs.iter().any(|p| p.eq_ignore_ascii_case(&name)) { add(open, CB_ADDSTRING, &name); }
    }
}

fn add_program() {
    let Some(open) = STATE.with(|s| s.borrow().as_ref().map(|s| s.open)) else { return };
    let name = text_of(open);
    if name.is_empty() { return; }
    STATE.with(|s| if let Some(s) = s.borrow_mut().as_mut() { s.programs.push(name) });
    send(open, CB_RESETCONTENT, 0, 0);
    show_programs();
}

fn remove_program() {
    let Some(list) = STATE.with(|s| s.borrow().as_ref().map(|s| s.list)) else { return };
    let Ok(at) = usize::try_from(send(list, LB_GETCURSEL, 0, 0)) else { return };
    STATE.with(|s| if let Some(s) = s.borrow_mut().as_mut() && at < s.programs.len() { s.programs.remove(at); });
    show_programs();
}

fn read_form() -> Option<Form> {
    STATE.with(|s| s.borrow().as_ref().map(|s| Form {
        settings: Settings {
            outputs: s.rows.iter().filter(|r| ticked(r.tick)).map(|r| {
                let label = text_of(r.name).trim().to_string();
                Output { device: r.device.clone(), label: if label.is_empty() { short_name(&r.device) } else { label } }
            }).collect(),
            speed: SPEEDS.get(selected(s.speed)).map_or_else(Speed::default, |s| s.0),
            firmness: FIRMNESSES.get(selected(s.firmness)).map_or_else(Firmness::default, |f| f.0),
            dial_size: SIZES.get(selected(s.size)).map_or_else(DialSize::default, |s| s.0),
            controls: {
                let operation = |i: usize| s.choices.get(selected(s.operations[i])).cloned().unwrap_or(Operation::Nothing);
                let pair = |i: usize| PAIRS.get(selected(s.tilts[i])).map_or(Pair::Nothing, |p| p.0);
                let standard = Controls::default();
                Controls {
                    press: operation(0),
                    double_press: operation(1),
                    hold: operation(2),
                    left_button: operation(3),
                    right_button: operation(4),
                    tilt_sideways: pair(0),
                    tilt_front: pair(1),
                    youtube: ticked(s.youtube),
                    double_press_ms: DOUBLES.get(selected(s.double)).map_or(standard.double_press_ms, |d| d.0),
                    hold_ms: HOLDS.get(selected(s.hold)).map_or(standard.hold_ms, |h| h.0),
                }
            },
            ignored_programs: s.programs.clone(),
            login_output: s.logins.get(selected(s.login)).cloned().flatten(),
        },
        start_with_windows: ticked(s.startup),
    }))
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // Closed by a sent rather than a posted message, `run` would go on waiting for the next one.
    if msg == WM_DESTROY { unsafe { let _ = PostMessageW(None, WM_NULL, WPARAM(0), LPARAM(0)); } }
    if msg == WM_NOTIFY && lparam.0 != 0 && unsafe { (*(lparam.0 as *const NMHDR)).code } == TCN_SELCHANGE {
        show_page();
        return LRESULT(0);
    }
    if msg == WM_COMMAND {
        let (id, what) = ((wparam.0 & 0xffff) as i32, (wparam.0 >> 16) as u32);
        match id {
            _ if id == IDOK.0 || id == IDCANCEL.0 => {
                if id == IDOK.0 {
                    let form = read_form();
                    STATE.with(|s| if let Some(s) = s.borrow_mut().as_mut() { s.result = form });
                }
                unsafe { let _ = DestroyWindow(hwnd); }
            }
            ID_STARTUP => if let Some((startup, login)) = STATE.with(|s| s.borrow().as_ref().map(|s| (s.startup, s.login))) {
                unsafe { let _ = EnableWindow(login, ticked(startup)); }
            },
            ID_OPEN if what == CBN_DROPDOWN => offer_open_programs(),
            ID_ADD => add_program(),
            ID_REMOVE => remove_program(),
            _ => {}
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_an_output_that_is_gone_but_still_in_use() {
        let offered = [(Output { device: "Speakers (Realtek(R) Audio)".into(), label: "Speakers".into() }, true, true)];
        let (here, gone) = (Operation::Output("Speakers (Realtek(R) Audio)".into()), Operation::Output("Speakers (EMEET M0)".into()));
        let all = operations(&offered, &[&here, &gone, &gone]);
        assert_eq!(all[7..].iter().map(|o| o.1.as_str()).collect::<Vec<_>>(), ["Go to Speakers", "Go to EMEET M0"]);
        assert_eq!((position(&all, &here), position(&all, &gone), position(&all, &Operation::Mute)), (Some(7), Some(8), Some(1)));
    }

    #[test]
    fn chosen_outputs_come_first_even_when_unplugged() {
        let connected = ["MSI (NVIDIA)".to_string(), "Speakers (Realtek(R) Audio)".to_string()];
        let outputs = [("CORSAIR VOID WIRELESS", "Headset"), ("Speakers (Realtek(R) Audio)", "Speakers")].map(|(d, l)| Output { device: d.into(), label: l.into() }).to_vec();
        let rows = output_rows(&Settings { outputs, ..Default::default() }, &connected);
        let seen: Vec<_> = rows.iter().map(|(o, on, here)| (o.device.as_str(), o.label.as_str(), *on, *here)).collect();
        assert_eq!(seen, [("CORSAIR VOID WIRELESS", "Headset", true, false), ("Speakers (Realtek(R) Audio)", "Speakers", true, true), ("MSI (NVIDIA)", "MSI", false, true)]);
    }
}
