//! The icons from assets/, built into the program.

use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{HICON, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW};
use windows::core::{PCWSTR, Result};

/// Numbers from assets/icons.rc.
#[derive(Clone, Copy, Debug)]
pub enum Icon { Normal = 1, Paused = 2 }

pub fn load(icon: Icon, size: i32) -> Result<HICON> {
    unsafe { LoadImageW(Some(GetModuleHandleW(None)?.into()), PCWSTR(icon as usize as *const u16), IMAGE_ICON, size, size, LR_DEFAULTCOLOR).map(|h| HICON(h.0)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_icons_are_built_in() {
        for size in [16, 24, 32, 256] {
            assert!(load(Icon::Normal, size).is_ok());
            assert!(load(Icon::Paused, size).is_ok());
        }
    }
}
