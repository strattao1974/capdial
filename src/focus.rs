//! Which programs are open, and which one is in front.

use std::cell::RefCell;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PWSTR};

const BROWSERS: [&str; 6] = ["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe"];

fn exe_name(process: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let found = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut len);
        let _ = CloseHandle(handle);
        found.ok()?;
        String::from_utf16_lossy(&buffer[..len as usize]).rsplit('\\').next().map(str::to_string)
    }
}

fn process_of(hwnd: HWND) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process)); }
    process
}

/// File name of the program in front, or an empty string.
pub fn program_in_front() -> String {
    // Asked at every report of the cap, so the answer is kept until another window comes to the front.
    thread_local! { static LAST: RefCell<(isize, u32, String)> = const { RefCell::new((0, 0, String::new())) }; }
    let hwnd = unsafe { GetForegroundWindow() };
    let (window, process) = (hwnd.0 as isize, process_of(hwnd));
    LAST.with(|l| {
        let mut l = l.borrow_mut();
        if (l.0, l.1) != (window, process) { *l = (window, process, exe_name(process).unwrap_or_default()); }
        l.2.clone()
    })
}

/// Whether a browser with this window title shows a YouTube page other than its home page.
fn is_youtube(program: &str, title: &str) -> bool {
    BROWSERS.iter().any(|b| b.eq_ignore_ascii_case(program))
        && title.split(" - YouTube").skip(1).any(|rest| rest.is_empty() || [" - ", " \u{2014} ", " and "].iter().any(|s| rest.starts_with(s)))
}

pub fn youtube_in_front() -> bool {
    let mut title = [0u16; 1024];
    let len = unsafe { GetWindowTextW(GetForegroundWindow(), &mut title) };
    is_youtube(&program_in_front(), &String::from_utf16_lossy(&title[..len as usize]))
}

/// File names of the programs with a window open, sorted.
pub fn open_programs() -> Vec<String> {
    unsafe extern "system" fn each(hwnd: HWND, processes: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(hwnd).as_bool() && GetWindowTextLengthW(hwnd) > 0 { (*(processes.0 as *mut Vec<u32>)).push(process_of(hwnd)); }
        }
        true.into()
    }
    let mut processes: Vec<u32> = Vec::new();
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut processes as *mut _ as isize)); }
    processes.sort_unstable();
    processes.dedup();
    let mut names: Vec<String> = processes.into_iter().filter(|p| *p != std::process::id()).filter_map(exe_name).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup_by_key(|n| n.to_lowercase());
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_program_name() { assert!(exe_name(std::process::id()).unwrap().starts_with("capdial")); }

    #[test]
    fn knows_a_youtube_video_by_the_window_title() {
        for (program, title) in [
            ("chrome.exe", "How to forge a knife - YouTube - Google Chrome"),
            ("Chrome.exe", "(3) How to forge a knife - YouTube - Google Chrome"),
            ("msedge.exe", "How to forge a knife - YouTube - Personal - Microsoft\u{200b} Edge"),
            ("msedge.exe", "How to forge a knife - YouTube and 3 more pages - Personal - Microsoft\u{200b} Edge"),
            ("firefox.exe", "How to forge a knife - YouTube \u{2014} Mozilla Firefox"),
        ] { assert!(is_youtube(program, title), "{title}"); }
        for (program, title) in [
            ("chrome.exe", "Some song - YouTube Music - Google Chrome"),
            ("chrome.exe", "YouTube - Google Chrome"),
            ("chrome.exe", "how to use youtube - Google Search - Google Chrome"),
            ("notepad.exe", "Ideas - YouTube - Notepad"),
        ] { assert!(!is_youtube(program, title), "{title}"); }
    }

    #[test]
    fn lists_open_programs() { assert!(open_programs().iter().any(|n| n.eq_ignore_ascii_case("explorer.exe"))); }
}
