use capdial::osd::{Message, Osd};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsWindowVisible};

#[test]
fn the_popup_stays_in_one_place_while_it_updates() {
    let osd = Osd::create().unwrap();
    osd.show(Message::Volume { percent: 0, muted: false });
    let (window, done) = (osd.hwnd().0 as isize, Arc::new(AtomicBool::new(false)));
    let watcher = std::thread::spawn({
        let done = done.clone();
        move || {
            let mut seen = BTreeSet::new();
            let hwnd = HWND(window as *mut _);
            while !done.load(Ordering::Relaxed) {
                let mut r = RECT::default();
                unsafe { if IsWindowVisible(hwnd).as_bool() && GetWindowRect(hwnd, &mut r).is_ok() { seen.insert((r.left, r.top, r.right, r.bottom)); } }
            }
            seen
        }
    });
    for i in 0..300 {
        osd.show(Message::Volume { percent: i % 101, muted: false });
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    done.store(true, Ordering::Relaxed);
    let seen = watcher.join().unwrap();
    assert_eq!(seen.len(), 1, "{seen:?}");
}
