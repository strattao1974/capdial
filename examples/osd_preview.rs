//! Shows each pop-up in the three sizes, or all large after `large`, without touching the audio.
use capdial::osd::{Message, Osd};
use capdial::settings::DialSize;
use windows::Win32::UI::WindowsAndMessaging::*;

fn main() -> windows::core::Result<()> {
    let large = std::env::args().any(|a| a == "large");
    let osd = Osd::create()?;
    let messages = [Message::Volume { percent: 45, muted: false }, Message::Volume { percent: 30, muted: true }, Message::Volume { percent: 100, muted: false }, Message::Output { label: "Headset".into(), headphones: true, level: Some((80, false)) }, Message::Output { label: "Steam Streaming Microphone".into(), headphones: false, level: Some((35, true)) }, Message::Track { next: true }, Message::Track { next: false }, Message::PlayPause, Message::Text("Speakers not found".into())];
    for (i, message) in messages.into_iter().enumerate() {
        osd.set_size(if large { DialSize::Large } else { [DialSize::Small, DialSize::Medium, DialSize::Large][i % 3] });
        osd.show(message);
        let start = std::time::Instant::now();
        while start.elapsed().as_millis() < 700 {
            let mut msg = MSG::default();
            unsafe { while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&msg); } }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    Ok(())
}
