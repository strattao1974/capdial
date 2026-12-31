//! Previous and next track, through the media keys, so it works with whatever is playing.

use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Returns whether Windows took the key press; not whether anything is playing.
pub fn skip(next: bool) -> bool {
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: if next { VK_MEDIA_NEXT_TRACK } else { VK_MEDIA_PREV_TRACK }, dwFlags: KEYEVENTF_EXTENDEDKEY | flags, ..Default::default() } },
    };
    let keys = [key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)];
    unsafe { SendInput(&keys, std::mem::size_of::<INPUT>() as i32) == keys.len() as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    /// Catches the keys as hotkeys, so the music doesn't skip. Fails if another program has claimed them.
    #[test]
    #[ignore]
    fn presses_the_right_media_key() {
        for (next, key) in [(true, VK_MEDIA_NEXT_TRACK), (false, VK_MEDIA_PREV_TRACK)] {
            unsafe {
                RegisterHotKey(None, 1, HOT_KEY_MODIFIERS(0), key.0 as u32).unwrap();
                assert!(skip(next));
                std::thread::sleep(std::time::Duration::from_millis(200));
                let mut msg = MSG::default();
                assert!(PeekMessageW(&mut msg, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE).as_bool());
                assert_eq!((msg.lParam.0 >> 16) as u16, key.0);
                UnregisterHotKey(None, 1).unwrap();
            }
        }
    }
}
