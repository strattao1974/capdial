//! Opens the real Settings window and works its controls.
use capdial::options::*;
use capdial::settings::*;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

fn send(h: HWND, m: u32, w: usize, l: isize) -> isize { unsafe { SendMessageW(h, m, Some(WPARAM(w)), Some(LPARAM(l))).0 } }

/// Runs `work` against the open window; it must end by closing it.
fn with_window(form: Form, connected: Vec<String>, work: impl FnOnce(HWND)) -> Option<Form> {
    let asked = std::thread::spawn(move || ask(&form, &connected));
    let mut hwnd = HWND::default();
    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(20));
        if let Ok(h) = unsafe { FindWindowW(CLASS, None) } && unsafe { IsWindowVisible(h) }.as_bool() { hwnd = h; break; }
    }
    assert!(!hwnd.is_invalid(), "the window did not open");
    work(hwnd);
    for _ in 0..250 {
        if asked.is_finished() { return asked.join().unwrap(); }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the window did not close");
}

// One test: windows of the same class must not be open side by side.
#[test]
fn the_settings_window() {
    let connected: Vec<String> = ["MSI G27C4X (NVIDIA)", "Headset Earphone (CORSAIR VOID WIRELESS v2 Gaming Headset)", "Speakers (Realtek(R) Audio)"].map(String::from).to_vec();
    let outputs = [("CORSAIR VOID WIRELESS", "Headset"), ("Speakers (Realtek(R) Audio)", "Speakers")].map(|(d, l)| Output { device: d.into(), label: l.into() }).to_vec();
    let ignored_programs = vec!["Fusion360.exe".into(), "Fusion.exe".into()];
    let form = Form { settings: Settings { outputs, ignored_programs, login_output: Some("CORSAIR VOID WIRELESS".into()), ..Default::default() }, start_with_windows: true };
    let item = |h: HWND, id: i32| unsafe { GetDlgItem(Some(h), id).unwrap() };
    let press = |h: HWND, id: i32| { send(item(h, id), BM_CLICK, 0, 0); };

    let same = with_window(form.clone(), connected.clone(), |h| press(h, IDOK.0)).unwrap();
    assert_eq!(same.settings.outputs.iter().map(|o| o.label.as_str()).collect::<Vec<_>>(), ["Headset", "Speakers"]);
    assert_eq!(same.settings.outputs[0].device, connected[1]);
    assert_eq!(same.settings.login_output.as_ref(), Some(&connected[1]));
    assert_eq!((same.settings.speed, same.settings.firmness, &same.settings.ignored_programs, same.start_with_windows), (Speed::Normal, Firmness::Normal, &form.settings.ignored_programs, true));
    let again = with_window(same.clone(), connected.clone(), |h| press(h, IDOK.0)).unwrap();
    assert_eq!(again, same, "saving without changes changes nothing");

    assert_eq!(with_window(form.clone(), connected.clone(), |h| { press(h, ID_TICK); press(h, IDCANCEL.0) }), None);

    let changed = with_window(form, connected.clone(), |h| {
        press(h, ID_TICK + 1);
        press(h, ID_TICK + 2);
        let name: Vec<u16> = "Monitor\0".encode_utf16().collect();
        send(item(h, ID_NAME + 2), WM_SETTEXT, 0, name.as_ptr() as isize);
        send(item(h, ID_SPEED), CB_SETCURSEL, 2, 0);
        send(item(h, ID_FIRMNESS), CB_SETCURSEL, 0, 0);
        send(item(h, ID_SIZE), CB_SETCURSEL, 0, 0);
        send(item(h, ID_LOGIN), CB_SETCURSEL, 0, 0);
        send(item(h, ID_PROGRAMS), LB_SETCURSEL, 1, 0);
        press(h, ID_REMOVE);
        send(h, WM_COMMAND, (CBN_DROPDOWN as usize) << 16 | ID_OPEN as usize, 0);
        send(item(h, ID_OPEN), CB_SETCURSEL, 0, 0);
        press(h, ID_ADD);
        press(h, ID_STARTUP);
        send(item(h, ID_OPERATION), CB_SETCURSEL, 3, 0);
        send(item(h, ID_OPERATION + 1), CB_SETCURSEL, 0, 0);
        send(item(h, ID_OPERATION + 3), CB_SETCURSEL, 7, 0);
        send(item(h, ID_OPERATION + 4), CB_SETCURSEL, 6, 0);
        send(item(h, ID_TILT_SIDEWAYS), CB_SETCURSEL, 0, 0);
        send(item(h, ID_TILT_FRONT), CB_SETCURSEL, 2, 0);
        send(item(h, ID_DOUBLE), CB_SETCURSEL, 2, 0);
        send(item(h, ID_HOLD), CB_SETCURSEL, 3, 0);
        press(h, ID_YOUTUBE);
        press(h, IDOK.0);
    }).unwrap();
    assert_eq!(changed.settings.outputs.iter().map(|o| (o.device.as_str(), o.label.as_str())).collect::<Vec<_>>(), [(connected[1].as_str(), "Headset"), (connected[0].as_str(), "Monitor")]);
    assert_eq!((changed.settings.speed, changed.settings.firmness, changed.settings.login_output.clone(), changed.start_with_windows), (Speed::Fast, Firmness::Light, None, false));
    assert_eq!((same.settings.dial_size, changed.settings.dial_size), (DialSize::Medium, DialSize::Small));
    assert_eq!(same.settings.controls, Controls::default());
    let expected = Controls {
        press: Operation::PlayPause, double_press: Operation::Nothing, hold: Operation::Mute, left_button: Operation::Output(connected[1].clone()), right_button: Operation::OpenSettings,
        tilt_sideways: Pair::Nothing, tilt_front: Pair::Outputs, youtube: false, double_press_ms: 500, hold_ms: 1000,
    };
    assert_eq!(changed.settings.controls, expected);
    assert_eq!(with_window(changed.clone(), connected.clone(), |h| press(h, IDOK.0)).unwrap().settings.controls, expected, "it shows what was saved");
    assert_eq!(changed.settings.ignored_programs.len(), 2);
    assert_eq!(changed.settings.ignored_programs[0], "Fusion360.exe");
    assert!(changed.settings.ignored_programs[1].to_lowercase().ends_with(".exe"));
}
