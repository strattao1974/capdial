pub mod audio;
pub mod dial;
pub mod focus;
pub mod options;
pub mod icon;
pub mod media;
pub mod osd;
pub mod settings;
pub mod spacemouse;
pub mod startup;

pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
