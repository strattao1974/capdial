//! The round pop-up that shows the volume or the output for a moment.

use crate::settings::DialSize;
use crate::wide;
use std::cell::RefCell;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR};

/// Sizes in pixels at 100% scaling, for the large dial; the others are the same drawing made smaller.
const DISC: f32 = 172.0;
/// Room around the disc for its shadow.
const MARGIN: f32 = 40.0;
const ABOVE_BOTTOM: f32 = 60.0;
const ARC_RADIUS: f32 = 74.0;
const ARC_WIDTH: f32 = 9.0;
/// Clockwise from 3 o'clock, as on the icon.
const ARC_START: f32 = 135.0;
const ARC_SWEEP: f32 = 270.0;
/// Half the width text may take.
const TEXT_HALF: f32 = 64.0;
/// The same lower down, where the ends of the arc are in the way.
const LABEL_HALF: f32 = 47.0;

const HOLD: Duration = Duration::from_millis(1400);
const FADE_IN: f32 = 0.12;
const FADE_OUT: f32 = 0.28;
const TIMER: usize = 1;

type Rgb = [f32; 3];
const PANEL: Rgb = [18.0, 22.0, 31.0];
const LINE: Rgb = [42.0, 51.0, 70.0];
const INK: Rgb = [242.0, 245.0, 250.0];
const DIM: Rgb = [154.0, 165.0, 184.0];
const GREY: Rgb = [126.0, 134.0, 147.0];
const BLUE: Rgb = [79.0, 125.0, 255.0];
const CYAN: Rgb = [53.0, 214.0, 255.0];

#[derive(Clone, Debug, PartialEq)]
pub enum Message { Volume { percent: i32, muted: bool }, Output { label: String, headphones: bool, /** Its volume in percent and whether it is muted, if known. */ level: Option<(i32, bool)> }, Track { next: bool }, PlayPause, Text(String) }

/// How visible the pop-up is, from 0 to 1.
#[derive(Debug)]
pub struct Fade { opacity: f32, until: Instant, last: Instant, animated: bool }

impl Fade {
    pub fn new(now: Instant) -> Self { Self { opacity: 0.0, until: now, last: now, animated: true } }

    /// Shown (again): fades in from wherever it is, then stays a while.
    pub fn show(&mut self, now: Instant, animated: bool) {
        self.until = now + HOLD;
        self.last = now;
        self.animated = animated;
        if !animated { self.opacity = 1.0; }
    }

    /// Returns the opacity and the wait until the next step; no wait once it is gone.
    pub fn step(&mut self, now: Instant) -> (f32, Option<Duration>) {
        // After the hold the last step is long ago, which must not make the fade jump.
        let passed = (now - self.last).as_secs_f32().min(0.04);
        self.last = now;
        let showing = now < self.until;
        self.opacity = match (showing, self.animated) {
            (true, true) => (self.opacity + passed / FADE_IN).min(1.0),
            (true, false) => 1.0,
            (false, true) => (self.opacity - passed / FADE_OUT).max(0.0),
            (false, false) => 0.0,
        };
        let wait = if showing && self.opacity >= 1.0 { Some(self.until - now) } else if self.opacity <= 0.0 && !showing { None } else { Some(Duration::from_millis(15)) };
        (self.opacity, wait)
    }
}

/// An off-screen picture with transparency.
struct Surface { dc: HDC, bitmap: HBITMAP, old: HGDIOBJ, bits: *mut u8, size: i32, /** The empty disc and its shadow, which never change: working them out each time is too slow for a smooth twist. */ disc: Vec<u8> }

impl Surface {
    fn new(size: i32) -> windows::core::Result<Self> {
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: size, biHeight: -size, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, bitmap.into());
            Ok(Self { dc, bitmap, old, bits: bits.cast(), size, disc: Vec::new() })
        }
    }

    fn pixels(&mut self) -> &mut [u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.size * self.size * 4) as usize)
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

struct State { dial: DialSize, fade: Fade, message: Option<Message>, picture: Option<Surface>, at: POINT }

thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }

#[derive(Clone, Copy)]
pub struct Osd { hwnd: HWND }

impl Osd {
    /// One per thread, which must run the message loop.
    pub fn create() -> windows::core::Result<Self> {
        let class = wide("CapDialOsd");
        unsafe {
            let instance = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wnd_proc), hInstance: instance.into(), lpszClassName: PCWSTR(class.as_ptr()), ..Default::default() });
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                PCWSTR(class.as_ptr()), PCWSTR(wide("CapDial").as_ptr()), WS_POPUP,
                0, 0, 1, 1, None, None, Some(instance.into()), None,
            )?;
            STATE.with(|s| *s.borrow_mut() = Some(State { dial: DialSize::default(), fade: Fade::new(Instant::now()), message: None, picture: None, at: POINT::default() }));
            Ok(Self { hwnd })
        }
    }

    pub fn hwnd(&self) -> HWND { self.hwnd }

    pub fn set_size(&self, dial: DialSize) { STATE.with(|s| if let Some(s) = s.borrow_mut().as_mut() { s.dial = dial }); }

    pub fn show(&self, message: Message) {
        let dial = STATE.with(|s| s.borrow().as_ref().map(|s| s.dial)).unwrap_or_default();
        let Some((at, scale)) = place(dial) else { return };
        let size = ((DISC + 2.0 * MARGIN) * scale).round() as i32;
        let ready = STATE.with(|s| {
            let mut s = s.borrow_mut();
            let Some(s) = s.as_mut() else { return false };
            let same_size = s.picture.as_ref().is_some_and(|p| p.size == size);
            if !same_size { s.picture = Surface::new(size).ok(); }
            let Some(picture) = s.picture.as_mut() else { return false };
            if !same_size || s.message.as_ref() != Some(&message) { draw(picture, scale, &message); }
            s.message = Some(message);
            s.at = at;
            s.fade.show(Instant::now(), animations_on());
            true
        });
        if ready { step(self.hwnd); }
    }
}

/// Top-left corner for the window on the screen the mouse is on, which is the one being looked at, and how much to scale the drawing.
fn place(dial: DialSize) -> Option<(POINT, f32)> {
    unsafe {
        let mut mouse = POINT::default();
        let _ = GetCursorPos(&mut mouse);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let monitor = MonitorFromPoint(mouse, MONITOR_DEFAULTTOPRIMARY);
        if !GetMonitorInfoW(monitor, &mut info).as_bool() { return None; }
        let (mut dpi, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        let scale = dpi as f32 / 96.0 * dial.pixels() / DISC;
        let size = ((DISC + 2.0 * MARGIN) * scale).round() as i32;
        let area = info.rcWork;
        Some((POINT { x: (area.left + area.right - size) / 2, y: area.bottom - size + ((MARGIN - ABOVE_BOTTOM) * scale).round() as i32 }, scale))
    }
}

/// Windows' own "Animation effects" switch.
fn animations_on() -> bool {
    let mut on = BOOL(1);
    unsafe { let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)); }
    on.as_bool()
}

fn step(hwnd: HWND) {
    let Some((opacity, wait, at, dc, size)) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let s = s.as_mut()?;
        let (opacity, wait) = s.fade.step(Instant::now());
        let picture = s.picture.as_ref()?;
        Some((opacity, wait, s.at, picture.dc, picture.size))
    }) else { return };
    unsafe {
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: (opacity * 255.0).round() as u8, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let _ = UpdateLayeredWindow(hwnd, None, Some(&at), Some(&SIZE { cx: size, cy: size }), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        match wait {
            Some(wait) => {
                if !IsWindowVisible(hwnd).as_bool() { let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW); }
                SetTimer(Some(hwnd), TIMER, wait.as_millis().max(10) as u32, None);
            }
            None => {
                let _ = KillTimer(Some(hwnd), TIMER);
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_TIMER => { step(hwnd); LRESULT(0) }
            // A plain `taskkill` may ask this window rather than the tray's.
            WM_CLOSE => { PostQuitMessage(0); LRESULT(0) }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Paints `colour` over a pixel. Windows wants the colours already multiplied by the alpha.
fn over(pixel: &mut [u8], colour: Rgb, alpha: f32) {
    if alpha <= 0.0 { return; }
    for (i, c) in [colour[2], colour[1], colour[0], 255.0].into_iter().enumerate() {
        pixel[i] = (c * alpha + pixel[i] as f32 * (1.0 - alpha)).round() as u8;
    }
}

/// Distance from (x, y), measured from the centre, to the middle line of the arc's first `sweep` degrees.
fn arc_distance(x: f32, y: f32, sweep: f32) -> f32 {
    let along = (y.atan2(x).to_degrees() - ARC_START).rem_euclid(360.0);
    if along <= sweep { return (x.hypot(y) - ARC_RADIUS).abs(); }
    let to_end = |degrees: f32| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        (x - ARC_RADIUS * cos).hypot(y - ARC_RADIUS * sin)
    };
    to_end(ARC_START).min(to_end(ARC_START + sweep))
}

fn draw(picture: &mut Surface, scale: f32, message: &Message) {
    let (size, radius) = (picture.size, DISC / 2.0);
    let cover = |inside: f32| (inside * scale + 0.5).clamp(0.0, 1.0);
    let level = match message {
        Message::Volume { percent, muted } => Some((*percent, *muted)),
        Message::Output { level, .. } => *level,
        Message::Track { .. } | Message::PlayPause | Message::Text(_) => None,
    };
    let volume = level.map(|(percent, muted)| (percent as f32 / 100.0 * ARC_SWEEP, muted));
    let place = |i: usize| {
        let at = |v: i32| (v as f32 + 0.5 - size as f32 / 2.0) / scale;
        (at(i as i32 % size), at(i as i32 / size))
    };
    let mut disc = std::mem::take(&mut picture.disc);
    let missing = disc.is_empty();
    if missing { disc.resize((size * size * 4) as usize, 0); }
    for (i, pixel) in disc.chunks_exact_mut(4).enumerate().filter(|_| missing) {
        let (x, y) = place(i);
        let d = x.hypot(y);
        let fall = ((radius + 28.0 - x.hypot(y - 10.0)) / 56.0).clamp(0.0, 1.0);
        over(pixel, [0.0; 3], 0.45 * fall * fall * (3.0 - 2.0 * fall));
        over(pixel, LINE, cover(radius - d));
        over(pixel, PANEL, cover(radius - 1.0 - d));
    }
    picture.pixels().copy_from_slice(&disc);
    picture.disc = disc;
    let (inner, outer) = ((ARC_RADIUS - ARC_WIDTH).powi(2), radius.powi(2));
    if let Some((sweep, muted)) = volume {
        for (i, pixel) in picture.pixels().chunks_exact_mut(4).enumerate() {
            let (x, y) = place(i);
            if !(inner..outer).contains(&(x * x + y * y)) { continue; }
            over(pixel, LINE, cover(ARC_WIDTH / 2.0 - arc_distance(x, y, ARC_SWEEP)));
            if sweep > 0.0 {
                let t = ((x - y) / (2.0 * ARC_RADIUS) + 0.5).clamp(0.0, 1.0);
                let colour = if muted { GREY } else { std::array::from_fn(|c| BLUE[c] + (CYAN[c] - BLUE[c]) * t) };
                over(pixel, colour, cover(ARC_WIDTH / 2.0 - arc_distance(x, y, sweep)));
            }
        }
    }
    const TEXT: &str = "Segoe UI";
    const SYMBOLS: &str = "Segoe Fluent Icons";
    match message {
        Message::Volume { percent, muted } => {
            write(picture, scale, &percent.to_string(), TEXT, 46.0, 600, INK, (-36.0, 20.0), TEXT_HALF);
            write(picture, scale, if *muted { "Muted" } else { "Volume" }, TEXT, 14.0, 400, DIM, (17.0, 37.0), TEXT_HALF);
        }
        Message::Output { label, headphones, level } => {
            write(picture, scale, if *headphones { "\u{E7F6}" } else { "\u{E7F5}" }, SYMBOLS, 42.0, 400, INK, (-46.0, 2.0), TEXT_HALF);
            write(picture, scale, label, TEXT, 17.0, 600, INK, (8.0, 54.0), LABEL_HALF);
            if let Some((percent, muted)) = level {
                let text = if *muted { "Muted".into() } else { format!("{percent}%") };
                write(picture, scale, &text, TEXT, 14.0, 400, DIM, (54.0, 76.0), LABEL_HALF);
            }
        }
        Message::Track { next } => {
            write(picture, scale, if *next { "\u{E893}" } else { "\u{E892}" }, SYMBOLS, 36.0, 400, INK, (-42.0, 2.0), TEXT_HALF);
            write(picture, scale, if *next { "Next track" } else { "Previous track" }, TEXT, 17.0, 600, INK, (8.0, 54.0), TEXT_HALF);
        }
        Message::PlayPause => {
            write(picture, scale, "\u{E768}\u{E769}", SYMBOLS, 36.0, 400, INK, (-42.0, 2.0), TEXT_HALF);
            write(picture, scale, "Play / pause", TEXT, 17.0, 600, INK, (8.0, 54.0), TEXT_HALF);
        }
        Message::Text(text) => write(picture, scale, text, TEXT, 17.0, 600, INK, (-36.0, 36.0), TEXT_HALF),
    }
}

/// Writes centred text between two heights, measured from the centre; words that don't fit on a line go to the next.
#[allow(clippy::too_many_arguments)]
fn write(picture: &mut Surface, scale: f32, text: &str, font: &str, height: f32, weight: i32, colour: Rgb, (top, bottom): (f32, f32), half: f32) {
    // GDI knows nothing of transparency, so the text goes white on black on a sheet of its own, which then serves as a stencil.
    let Ok(mut sheet) = Surface::new(picture.size) else { return };
    let px = |v: f32| (v * scale).round() as i32;
    let (middle, half) = (picture.size / 2, px(half));
    let whole = RECT { left: middle - half, top: middle + px(top), right: middle + half, bottom: middle + px(bottom) };
    unsafe {
        let font = CreateFontW(-px(height), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, PCWSTR(wide(font).as_ptr()));
        let old = SelectObject(sheet.dc, font.into());
        SetBkMode(sheet.dc, TRANSPARENT);
        SetTextColor(sheet.dc, COLORREF(0xFFFFFF));
        let mut text: Vec<u16> = text.encode_utf16().collect();
        let flags = DT_CENTER | DT_WORDBREAK | DT_NOPREFIX;
        let mut needed = whole;
        DrawTextW(sheet.dc, &mut text, &mut needed, flags | DT_CALCRECT);
        let spare = ((whole.bottom - whole.top) - (needed.bottom - needed.top)).max(0);
        let mut area = RECT { top: whole.top + spare / 2, ..whole };
        DrawTextW(sheet.dc, &mut text, &mut area, flags | DT_EDITCONTROL | DT_END_ELLIPSIS);
        SelectObject(sheet.dc, old);
        let _ = DeleteObject(font.into());
    }
    let rows = (whole.top * picture.size * 4) as usize..(whole.bottom * picture.size * 4) as usize;
    for (pixel, stencil) in picture.pixels()[rows.clone()].chunks_exact_mut(4).zip(sheet.pixels()[rows].chunks_exact(4)) { over(pixel, colour, stencil[1] as f32 / 255.0); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fades_in_stays_and_fades_out_without_jumps() {
        let start = Instant::now();
        let mut fade = Fade::new(start);
        fade.show(start, true);
        let (mut now, mut before, mut seen) = (start, 0.0, Vec::new());
        while let (opacity, Some(wait)) = fade.step(now) {
            assert!((opacity - before).abs() < 0.35, "{before} to {opacity}");
            before = opacity;
            seen.push((now - start, opacity));
            now += wait;
        }
        let full: Vec<_> = seen.iter().filter(|s| s.1 >= 1.0).map(|s| s.0.as_millis()).collect();
        assert!(full[0] <= 160, "{full:?}");
        assert!((1650..1750).contains(&(now - start).as_millis()), "{:?}", now - start);
        assert!(seen.len() < 40, "it must sleep while it just stays: {}", seen.len());
    }

    #[test]
    fn showing_it_again_while_it_fades_out_brings_it_back_from_there() {
        let start = Instant::now();
        let mut fade = Fade::new(start);
        fade.show(start, false);
        fade.show(start, true);
        let late = start + HOLD + Duration::from_millis(15);
        let (dimmer, _) = fade.step(late);
        assert!(dimmer > 0.5 && dimmer < 1.0);
        fade.show(late, true);
        assert!(fade.step(late + Duration::from_millis(15)).0 > dimmer);
    }

    #[test]
    fn no_fade_when_windows_animations_are_off() {
        let start = Instant::now();
        let mut fade = Fade::new(start);
        fade.show(start, false);
        assert_eq!(fade.step(start), (1.0, Some(HOLD)));
        assert_eq!(fade.step(start + HOLD), (0.0, None));
    }

    /// How many pixels of the arc are coloured in.
    fn lit(message: &Message) -> usize {
        let mut picture = Surface::new(252).unwrap();
        draw(&mut picture, 1.0, message);
        picture.pixels().chunks_exact(4).filter(|p| p[0] > 230 && p[2] < 90).count()
    }

    #[test]
    fn a_switch_shows_the_volume_of_the_new_output() {
        let output = |level| lit(&Message::Output { label: "Headset".into(), headphones: true, level });
        assert_eq!(output(Some((80, false))), lit(&Message::Volume { percent: 80, muted: false }));
        assert_eq!(output(Some((80, true))), 0);
        assert_eq!(output(None), 0);
    }

    #[test]
    fn the_arc_fills_with_the_volume() {
        let lit = |percent| lit(&Message::Volume { percent, muted: false });
        let (none, half, full) = (lit(0), lit(50), lit(100));
        assert_eq!(none, 0);
        assert!(half > 800 && (full as f32 / half as f32 - 2.0).abs() < 0.15, "{half} {full}");
    }
}
