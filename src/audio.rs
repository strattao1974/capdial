//! Volume and choice of Windows' default playback device.

use crate::settings::Output;
use std::ffi::c_void;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::core::{GUID, HRESULT, IUnknown, PCWSTR, Result};

const POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

// Windows has no public call for changing the default device. This is the undocumented interface the
// Sound control panel uses; the unused entries only keep set_default_endpoint at its place in the table.
#[windows_core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn unused1(&self) -> HRESULT;
    fn unused2(&self) -> HRESULT;
    fn unused3(&self) -> HRESULT;
    fn unused4(&self) -> HRESULT;
    fn unused5(&self) -> HRESULT;
    fn unused6(&self) -> HRESULT;
    fn unused7(&self) -> HRESULT;
    fn unused8(&self) -> HRESULT;
    fn unused9(&self) -> HRESULT;
    fn unused10(&self) -> HRESULT;
    fn set_default_endpoint(&self, id: PCWSTR, role: i32) -> HRESULT;
}

fn enumerator() -> Result<IMMDeviceEnumerator> { unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } }

/// # Safety
/// `p` must be a string Windows allocated for the caller, or null.
unsafe fn take_string(p: windows::core::PWSTR) -> String {
    if p.is_null() { return String::new(); }
    unsafe {
        let s = String::from_utf16_lossy(p.as_wide());
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

fn id_of(device: &IMMDevice) -> Result<String> { unsafe { Ok(take_string(device.GetId()?)) } }

fn name_of(device: &IMMDevice) -> Result<String> {
    unsafe {
        let value = device.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?;
        Ok(take_string(PropVariantToStringAlloc(&value)?))
    }
}

/// (id, name) of each connected playback device.
pub fn connected() -> Result<Vec<(String, String)>> {
    unsafe {
        let all = enumerator()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        (0..all.GetCount()?).map(|i| { let d = all.Item(i)?; Ok((id_of(&d)?, name_of(&d)?)) }).collect()
    }
}

pub fn default_id() -> Result<String> { unsafe { id_of(&enumerator()?.GetDefaultAudioEndpoint(eRender, eMultimedia)?) } }

pub fn set_default(id: &str) -> Result<()> {
    let id = crate::wide(id);
    unsafe {
        let policy: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)?;
        // Not eCommunications: calls keep their own device.
        for role in [eConsole, eMultimedia] { policy.set_default_endpoint(PCWSTR(id.as_ptr()), role.0).ok()?; }
    }
    Ok(())
}

/// Whether Windows' `name` is the device saved as `saved`. By name: Windows gives a device a new ID when it is
/// reinstalled or re-paired. It also puts a number in the name after a move to another USB port: "Speakers (2- EMEET)".
pub fn is_device(name: &str, saved: &str) -> bool {
    let plain = |s: &str| {
        let s = s.to_lowercase();
        match s.split_once(" (") {
            Some((kind, rest)) => {
                let unnumbered = rest.trim_start_matches(|c: char| c.is_ascii_digit()).strip_prefix("- ").filter(|_| rest.starts_with(|c: char| c.is_ascii_digit()));
                format!("{kind} ({}", unnumbered.unwrap_or(rest))
            }
            None => s,
        }
    };
    !saved.is_empty() && plain(name).contains(&plain(saved))
}

pub fn is_headphones(name: &str) -> bool { ["headset", "headphone", "earphone"].iter().any(|w| name.to_lowercase().contains(w)) }

pub fn find<'a>(connected: &'a [(String, String)], saved: &str) -> Option<&'a str> {
    connected.iter().find(|(_, name)| is_device(name, saved)).map(|(id, _)| id.as_str())
}

/// Label and device ID of the output after the current one, skipping any that aren't there. `Err` says why there is none.
pub fn next_output(outputs: &[Output], connected: &[(String, String)], current: &str) -> std::result::Result<(String, String), String> {
    let is_current = |o: &Output| find(connected, &o.device).is_some_and(|id| id.eq_ignore_ascii_case(current));
    let start = outputs.iter().position(is_current).map_or(0, |i| i + 1);
    let others: Vec<&Output> = (0..outputs.len()).map(|i| &outputs[(start + i) % outputs.len()]).filter(|o| !is_current(o)).collect();
    for output in &others {
        if let Some(id) = find(connected, &output.device) { return Ok((output.label.clone(), id.into())); }
    }
    Err(match others[..] {
        [] => "No other output chosen".into(),
        [one] => format!("{} not found", one.label),
        _ => "No other output found".into(),
    })
}

/// Label and device ID of the output with this device name.
pub fn output_named(outputs: &[Output], connected: &[(String, String)], device: &str) -> std::result::Result<(String, String), String> {
    let chosen = outputs.iter().find(|o| is_device(device, &o.device) || is_device(&o.device, device));
    let label = chosen.map_or_else(|| short_name(device), |o| o.label.clone());
    match find(connected, device) {
        Some(id) => Ok((label, id.into())),
        None => Err(format!("{label} not found")),
    }
}

/// "MSI G27C4X (NVIDIA High Definition Audio)" is best known by its first part, "Speakers (EMEET M0)" by its second.
pub fn short_name(device: &str) -> String {
    let Some((kind, rest)) = device.split_once(" (") else { return device.into() };
    let generic = ["speakers", "speaker", "headphones", "headphone", "headset", "headset earphone"].contains(&kind.to_lowercase().as_str());
    if generic { rest.strip_suffix(')').unwrap_or(rest).into() } else { kind.into() }
}

#[derive(Clone)]
pub struct Volume { endpoint: IAudioEndpointVolume, level: f32, sent: i32, muted: bool }

impl Volume {
    pub fn open() -> Result<Self> { Self::of(&unsafe { enumerator()?.GetDefaultAudioEndpoint(eRender, eMultimedia)? }) }

    pub fn open_id(id: &str) -> Result<Self> {
        let id = crate::wide(id);
        Self::of(&unsafe { enumerator()?.GetDevice(PCWSTR(id.as_ptr()))? })
    }

    fn of(device: &IMMDevice) -> Result<Self> {
        unsafe {
            let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            let level = endpoint.GetMasterVolumeLevelScalar()? * 100.0;
            let muted = endpoint.GetMute()?.as_bool();
            Ok(Self { endpoint, level, sent: level.round() as i32, muted })
        }
    }

    /// The volume in percent and whether it is muted.
    pub fn shown(&self) -> (i32, bool) { (self.level.round() as i32, self.muted) }

    pub fn set_muted(&mut self, muted: bool) -> Result<(i32, bool)> {
        unsafe { self.endpoint.SetMute(muted, std::ptr::null())?; }
        self.muted = muted;
        Ok(self.shown())
    }

    /// Returns what is `shown` afterwards. Only turning up ends a mute.
    pub fn change(&mut self, by: f32) -> Result<(i32, bool)> {
        self.level = (self.level + by).clamp(0.0, 100.0);
        let percent = self.level.round() as i32;
        unsafe {
            if percent != self.sent {
                self.endpoint.SetMasterVolumeLevelScalar(percent as f32 / 100.0, std::ptr::null())?;
                self.sent = percent;
            }
            if self.muted && by > 0.0 {
                self.endpoint.SetMute(false, std::ptr::null())?;
                self.muted = false;
            }
        }
        Ok(self.shown())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    fn chosen() -> Vec<Output> { [("CORSAIR VOID WIRELESS", "Headset"), (SPEAKERS, "Speakers")].map(|(d, l)| Output { device: d.into(), label: l.into() }).to_vec() }

    fn devices(names: &[&str]) -> Vec<(String, String)> { names.iter().map(|n| (format!("id-{}", &n[..4]), n.to_string())).collect() }
    const HEADSET: &str = "Headset Earphone (CORSAIR VOID WIRELESS v2 Gaming Headset)";
    const SPEAKERS: &str = "Speakers (Realtek(R) Audio)";
    const SCREEN: &str = "MSI G27C4X (NVIDIA High Definition Audio)";

    fn next(d: &[(String, String)], current: &str) -> std::result::Result<(String, String), String> { next_output(&chosen(), d, current) }
    fn ok(label: &str, id: &str) -> std::result::Result<(String, String), String> { Ok((label.into(), id.into())) }

    #[test]
    fn goes_back_and_forth() {
        let d = devices(&[SCREEN, HEADSET, SPEAKERS]);
        assert_eq!(next(&d, "id-Head"), ok("Speakers", "id-Spea"));
        assert_eq!(next(&d, "id-Spea"), ok("Headset", "id-Head"));
        assert_eq!(next(&d, "id-MSI "), ok("Headset", "id-Head"));
    }

    #[test]
    fn goes_round_three_and_skips_a_missing_one() {
        let mut outputs = chosen();
        outputs.push(Output { device: SCREEN.into(), label: "Screen".into() });
        let all = devices(&[SCREEN, HEADSET, SPEAKERS]);
        assert_eq!(next_output(&outputs, &all, "id-Head"), ok("Speakers", "id-Spea"));
        assert_eq!(next_output(&outputs, &all, "id-Spea"), ok("Screen", "id-MSI "));
        assert_eq!(next_output(&outputs, &all, "id-MSI "), ok("Headset", "id-Head"));
        assert_eq!(next_output(&outputs, &devices(&[SCREEN, SPEAKERS]), "id-MSI "), ok("Speakers", "id-Spea"));
        assert_eq!(next_output(&outputs, &devices(&[SPEAKERS]), "id-Spea"), Err("No other output found".into()));
    }

    #[test]
    fn says_which_one_is_missing() {
        assert_eq!(next(&devices(&[SPEAKERS]), "id-Spea"), Err("Headset not found".into()));
        assert_eq!(next(&devices(&[HEADSET]), "id-Head"), Err("Speakers not found".into()));
        assert_eq!(next(&devices(&[SPEAKERS, SCREEN]), "id-MSI "), ok("Speakers", "id-Spea"));
        assert_eq!(next_output(&[], &devices(&[SPEAKERS]), "id-Spea"), Err("No other output chosen".into()));
        assert_eq!(next_output(&chosen()[1..], &devices(&[SPEAKERS]), "id-Spea"), Err("No other output chosen".into()));
    }

    #[test]
    fn going_backwards_is_going_through_the_reversed_list() {
        let mut outputs = chosen();
        outputs.push(Output { device: SCREEN.into(), label: "Screen".into() });
        outputs.reverse();
        let all = devices(&[SCREEN, HEADSET, SPEAKERS]);
        assert_eq!(next_output(&outputs, &all, "id-Head"), ok("Screen", "id-MSI "));
        assert_eq!(next_output(&outputs, &all, "id-MSI "), ok("Speakers", "id-Spea"));
    }

    #[test]
    fn finds_one_output_by_name() {
        let all = devices(&[SCREEN, HEADSET]);
        assert_eq!(output_named(&chosen(), &all, HEADSET), ok("Headset", "id-Head"));
        assert_eq!(output_named(&chosen(), &all, "CORSAIR VOID WIRELESS"), ok("Headset", "id-Head"));
        assert_eq!(output_named(&chosen(), &all, SCREEN), ok("MSI G27C4X", "id-MSI "));
        assert_eq!(output_named(&chosen(), &all, SPEAKERS), Err("Speakers not found".into()));
    }

    #[test]
    fn short_names_say_what_the_device_is() {
        assert_eq!(short_name("Speakers (EMEET OfficeCore M0 Plus)"), "EMEET OfficeCore M0 Plus");
        assert_eq!(short_name(SPEAKERS), "Realtek(R) Audio");
        assert_eq!(short_name(SCREEN), "MSI G27C4X");
    }

    #[test]
    fn knows_a_device_after_it_moved_to_another_usb_port() {
        assert!(is_device("Speakers (2- EMEET M0)", "Speakers (EMEET M0)"));
        assert!(is_device("Speakers (EMEET M0)", "Speakers (3- EMEET M0)"));
        assert!(is_device(HEADSET, "CORSAIR VOID WIRELESS"));
        assert!(!is_device("Speakers (Steam Streaming Speakers)", SPEAKERS));
    }

    /// Uses this PC's real devices, but sets everything to what it already is, so nothing audible changes.
    #[test]
    #[ignore]
    fn real_devices() {
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
        let (all, current) = (connected().unwrap(), default_id().unwrap());
        for (id, name) in &all { println!("{} {name}", if *id == current { "*" } else { " " }); }
        println!("next: {:?}", next_output(&Settings::load(&crate::settings::dir()).outputs, &all, &current).map(|(label, _)| label));
        set_default(&current).unwrap();
        assert_eq!(default_id().unwrap(), current);
        let mut volume = Volume::open().unwrap();
        let before = volume.shown();
        println!("volume: {before:?}");
        assert_eq!(volume.change(0.0).unwrap(), before);
        assert_eq!(volume.set_muted(before.1).unwrap(), before);
        assert_eq!(Volume::open_id(&current).unwrap().shown(), before);
    }
}
