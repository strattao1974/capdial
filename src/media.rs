//! Changes the track, or moves through a YouTube video, by pressing the keys for it.

use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Previous and next track, through the media keys, so it works with whatever is playing.
/// Like the others it returns whether Windows took the keys; not whether anything is playing.
pub fn track(next: bool) -> bool { press(&[if next { VK_MEDIA_NEXT_TRACK } else { VK_MEDIA_PREV_TRACK }]) }

pub fn play_pause() -> bool { press(&[VK_MEDIA_PLAY_PAUSE]) }

/// Five seconds in a YouTube video.
pub fn seek(forward: bool) -> bool { press(&[arrow(forward)]) }

/// A chapter in a YouTube video.
pub fn chapter(next: bool) -> bool { press(&[VK_CONTROL, arrow(next)]) }

fn arrow(right: bool) -> VIRTUAL_KEY { if right { VK_RIGHT } else { VK_LEFT } }

/// Presses the keys in order and lets them go in the opposite order.
fn press(keys: &[VIRTUAL_KEY]) -> bool {
    let input = |key: VIRTUAL_KEY, up: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, dwFlags: up | if key == VK_CONTROL { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_EXTENDEDKEY }, ..Default::default() } },
    };
    let inputs: Vec<INPUT> = keys.iter().map(|k| input(*k, KEYBD_EVENT_FLAGS(0))).chain(keys.iter().rev().map(|k| input(*k, KEYEVENTF_KEYUP))).collect();
    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) == inputs.len() as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    /// Catches the keys as hotkeys, so nothing skips. Fails if another program has claimed them.
    #[test]
    #[ignore]
    fn presses_the_right_keys() {
        let (none, ctrl) = (HOT_KEY_MODIFIERS(0), MOD_CONTROL);
        let cases: [(fn(bool) -> bool, bool, HOT_KEY_MODIFIERS, VIRTUAL_KEY); 7] = [
            (track, true, none, VK_MEDIA_NEXT_TRACK), (track, false, none, VK_MEDIA_PREV_TRACK),
            (|_| play_pause(), true, none, VK_MEDIA_PLAY_PAUSE),
            (seek, true, none, VK_RIGHT), (seek, false, none, VK_LEFT),
            (chapter, true, ctrl, VK_RIGHT), (chapter, false, ctrl, VK_LEFT),
        ];
        for (act, forward, modifiers, key) in cases {
            unsafe {
                RegisterHotKey(None, 1, modifiers, key.0 as u32).unwrap();
                assert!(act(forward));
                std::thread::sleep(std::time::Duration::from_millis(100));
                let mut msg = MSG::default();
                assert!(PeekMessageW(&mut msg, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE).as_bool(), "{key:?} {modifiers:?}");
                assert_eq!(((msg.lParam.0 >> 16) as u16, msg.lParam.0 as u16), (key.0, modifiers.0 as u16));
                UnregisterHotKey(None, 1).unwrap();
            }
        }
    }
}
