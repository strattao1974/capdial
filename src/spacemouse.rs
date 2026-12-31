//! Reads the SpaceMouse through raw input, which works alongside 3Dconnexion's driver.

use crate::dial::Motion;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::Input::*;

/// Sends WM_INPUT to `hwnd` for every movement, also while another program is in front.
/// Stays valid when the SpaceMouse is unplugged and plugged in again.
pub fn listen(hwnd: HWND) -> windows::core::Result<()> {
    // Generic desktop page, multi-axis controller.
    let device = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 8, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
    unsafe { RegisterRawInputDevices(&[device], std::mem::size_of::<RAWINPUTDEVICE>() as u32) }
}

pub fn read(lparam: LPARAM) -> Vec<Motion> {
    let header = std::mem::size_of::<RAWINPUTHEADER>();
    let handle = HRAWINPUT(lparam.0 as *mut _);
    let mut size = 0u32;
    let mut data;
    unsafe {
        GetRawInputData(handle, RID_INPUT, None, &mut size, header as u32);
        if size == 0 { return Vec::new(); }
        data = vec![0u8; size as usize];
        if GetRawInputData(handle, RID_INPUT, Some(data.as_mut_ptr().cast()), &mut size, header as u32) != size { return Vec::new(); }
    }
    let number = |at: usize| data.get(at..at + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    if number(0) != RIM_TYPEHID.0 as usize { return Vec::new(); }
    let (len, count) = (number(header), number(header + 4));
    if len == 0 { return Vec::new(); }
    data[header + 8..].chunks_exact(len).take(count).flat_map(motions).collect()
}

/// Tilting to the right and tilting forwards count down in the reports.
/// Report 1 holds x, y and the push; report 2 the two tilts and the twist. Newer models put all six in report 1.
/// Report 3 holds the buttons.
fn motions(report: &[u8]) -> Vec<Motion> {
    let axis = |n: usize| report.get(1 + 2 * n..3 + 2 * n).map(|b| i16::from_le_bytes([b[0], b[1]]));
    let turns = |first: usize| {
        let tilt = axis(first).zip(axis(first + 1)).map(|(front, side)| Motion::Tilt { side: side.saturating_neg(), front: front.saturating_neg() });
        tilt.into_iter().chain(axis(first + 2).map(Motion::Twist))
    };
    match report[0] {
        1 => axis(2).map(Motion::Push).into_iter().chain(turns(3)).collect(),
        2 => turns(0).collect(),
        3 => report.get(1).map(|b| Motion::Buttons(*b)).into_iter().collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_push_and_twist() {
        assert_eq!(motions(&[1, 0, 0, 0, 0, 0x5E, 1]), [Motion::Push(350)]);
        assert_eq!(motions(&[2, 0, 0, 0, 0, 0xA2, 0xFE]), [Motion::Tilt { side: 0, front: 0 }, Motion::Twist(-350)]);
        assert_eq!(motions(&[2, 7, 0, 0xA2, 0xFE, 0, 0]), [Motion::Tilt { side: 350, front: -7 }, Motion::Twist(0)]);
        assert_eq!(motions(&[1, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 7, 0]), [Motion::Push(5), Motion::Tilt { side: 0, front: 0 }, Motion::Twist(7)]);
        assert_eq!(motions(&[3, 2, 0]), [Motion::Buttons(2)]);
        assert_eq!(motions(&[3]), []);
        assert_eq!(motions(&[23, 90]), []);
    }
}
