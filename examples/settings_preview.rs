//! Opens the Settings window without saving anything: with this PC's outputs, or with made-up ones after `sample`.
use capdial::settings::{Output, Settings, dir};
use capdial::{audio, options, startup};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

fn main() {
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
    let (settings, names, start_with_windows) = if std::env::args().any(|a| a == "sample") {
        let names = ["Headphones (USB Headset)", "Speakers (Realtek(R) Audio)", "Monitor (NVIDIA High Definition Audio)"].map(String::from).to_vec();
        let outputs = vec![Output { device: names[0].clone(), label: "Headset".into() }, Output { device: names[1].clone(), label: "Speakers".into() }];
        (Settings { login_output: Some(names[0].clone()), outputs, ..Default::default() }, names, true)
    } else {
        (Settings::load(&dir()), audio::connected().unwrap().into_iter().map(|(_, n)| n).collect(), startup::is_enabled())
    };
    println!("{:#?}", options::ask(&options::Form { settings, start_with_windows }, &names));
}
