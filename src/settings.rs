//! The choices made in the Settings window, stored in %APPDATA%\CapDial\settings.json.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

/// These use the SpaceMouse themselves.
const PROGRAMS_3D: [&str; 10] = ["Fusion360.exe", "SLDWORKS.exe", "Inventor.exe", "acad.exe", "Revit.exe", "Rhino.exe", "SketchUp.exe", "blender.exe", "3dsmax.exe", "maya.exe"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `Operation::NextOutput` goes through these in order.
    pub outputs: Vec<Output>,
    pub speed: Speed,
    pub firmness: Firmness,
    pub dial_size: DialSize,
    pub controls: Controls,
    /// Program file names, such as "Fusion360.exe", in which CapDial does nothing.
    pub ignored_programs: Vec<String>,
    /// Device name of the output to go to when Windows starts; None leaves it alone.
    pub login_output: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Output { /** Windows' name for it, or a part of that name. */ pub device: String, /** What the pop-up says. */ pub label: String }

/// What each movement and button does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Controls {
    pub press: Operation,
    pub double_press: Operation,
    pub hold: Operation,
    pub left_button: Operation,
    pub right_button: Operation,
    pub tilt_sideways: Pair,
    pub tilt_front: Pair,
    /// With a YouTube video in front, tilting skips through it instead.
    pub youtube: bool,
    /// How soon after a press the next one must start to make a double press.
    pub double_press_ms: u64,
    pub hold_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation { Nothing, Mute, NextOutput, /** To the output with this device name. */ Output(String), PlayPause, NextTrack, PreviousTrack, OpenSettings }

/// What a tilt does one way and the other: the previous one to the left or back, the next one to the right or forward.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pair { Nothing, Tracks, Outputs }

impl Default for Controls {
    fn default() -> Self {
        Self {
            press: Operation::Mute,
            double_press: Operation::NextOutput,
            hold: Operation::Mute,
            left_button: Operation::Nothing,
            right_button: Operation::Nothing,
            tilt_sideways: Pair::Tracks,
            tilt_front: Pair::Nothing,
            youtube: true,
            double_press_ms: 400,
            hold_ms: 600,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Speed { Slow, #[default] Normal, Fast }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Firmness { Light, #[default] Normal, Firm }

/// How big the pop-up is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DialSize { Small, #[default] Medium, Large }

impl DialSize {
    /// Across, in pixels at 100% scaling.
    pub fn pixels(self) -> f32 { match self { Self::Small => 120.0, Self::Medium => 144.0, Self::Large => 172.0 } }
}

impl Speed {
    pub fn factor(self) -> f32 { match self { Self::Slow => 0.5, Self::Normal => 1.0, Self::Fast => 1.8 } }
}

impl Firmness {
    /// How far down counts as a press. A resting hand reaches 207 and the cap's maximum is 350.
    pub fn push(self) -> i16 { match self { Self::Light => 250, Self::Normal => 300, Self::Firm => 340 } }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            outputs: Vec::new(),
            speed: Speed::default(),
            firmness: Firmness::default(),
            dial_size: DialSize::default(),
            controls: Controls::default(),
            ignored_programs: PROGRAMS_3D.map(String::from).to_vec(),
            login_output: None,
        }
    }
}

/// Where a settings file that can't be understood is kept.
pub const DAMAGED: &str = "settings.damaged.json";

impl Settings {
    pub fn exist(dir: &Path) -> bool { dir.join("settings.json").exists() }

    pub fn load(dir: &Path) -> Self {
        std::fs::read(dir.join("settings.json")).ok().and_then(|b| Self::parse(&b)).unwrap_or_default()
    }

    fn parse(file: &[u8]) -> Option<Self> {
        let mut settings: Self = serde_json::from_slice(file).ok()?;
        // Until 1.4 one switch turned all tilting on or off.
        #[derive(Deserialize)]
        struct Old { tilt_for_tracks: Option<bool> }
        if serde_json::from_slice::<Old>(file).is_ok_and(|old| old.tilt_for_tracks == Some(false)) {
            settings.controls.tilt_sideways = Pair::Nothing;
            settings.controls.youtube = false;
        }
        Some(settings)
    }

    /// Whether the settings file is there but can't be understood. Keeps a copy of it, as the next save replaces it.
    pub fn keep_damaged(dir: &Path) -> bool {
        let Ok(found) = std::fs::read(dir.join("settings.json")) else { return false };
        if Self::parse(&found).is_some() { return false; }
        let _ = std::fs::write(dir.join(DAMAGED), found);
        true
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join("settings.json.tmp");
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(&serde_json::to_vec_pretty(self)?)?;
        // Without this a power cut just after saving can leave an empty file.
        file.sync_all()?;
        drop(file);
        std::fs::rename(tmp, dir.join("settings.json"))
    }

    pub fn ignores(&self, program: &str) -> bool { self.ignored_programs.iter().any(|p| p.eq_ignore_ascii_case(program)) }
}

pub fn dir() -> PathBuf { std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("CapDial") }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_saving_and_missing_or_broken_files() {
        let dir = std::env::temp_dir().join(format!("capdial-test-{}", std::process::id()));
        assert_eq!(Settings::load(&dir), Settings::default());
        assert!(!Settings::exist(&dir));
        let changed = Settings { speed: Speed::Fast, firmness: Firmness::Light, dial_size: DialSize::Small, login_output: Some("X".into()), outputs: vec![], ..Default::default() };
        changed.save(&dir).unwrap();
        assert!(Settings::exist(&dir));
        assert_eq!(Settings::load(&dir), changed);
        std::fs::write(dir.join("settings.json"), r#"{"speed":"slow"}"#).unwrap();
        assert_eq!(Settings::load(&dir), Settings { speed: Speed::Slow, ..Default::default() });
        std::fs::write(dir.join("settings.json"), "{oops").unwrap();
        assert_eq!(Settings::load(&dir), Settings::default());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn keeps_what_each_control_does() {
        let controls = Controls { press: Operation::PlayPause, left_button: Operation::Output("Speakers (X)".into()), tilt_front: Pair::Outputs, hold_ms: 800, ..Default::default() };
        let changed = Settings { controls, ..Default::default() };
        assert_eq!(Settings::parse(&serde_json::to_vec(&changed).unwrap()), Some(changed));
    }

    #[test]
    fn tilting_stays_off_for_those_who_turned_it_off_before() {
        let controls = |file: &str| Settings::parse(file.as_bytes()).unwrap().controls;
        assert_eq!(controls(r#"{"tilt_for_tracks":true}"#), Controls::default());
        assert_eq!(controls(r#"{"tilt_for_tracks":false}"#), Controls { tilt_sideways: Pair::Nothing, youtube: false, ..Default::default() });
    }

    #[test]
    fn a_damaged_file_is_noticed_and_kept() {
        let dir = std::env::temp_dir().join(format!("capdial-damaged-{}", std::process::id()));
        let kept = dir.join(DAMAGED);
        assert!(!Settings::keep_damaged(&dir), "there is no file yet");
        Settings::default().save(&dir).unwrap();
        assert!(!Settings::keep_damaged(&dir));
        assert!(!kept.exists());
        for broken in [&b"{oops"[..], b"", &[0; 300]] {
            std::fs::write(dir.join("settings.json"), broken).unwrap();
            assert!(Settings::keep_damaged(&dir));
            assert_eq!(std::fs::read(&kept).unwrap(), broken);
        }
        Settings::default().save(&dir).unwrap();
        assert!(!Settings::keep_damaged(&dir), "saving repairs it");
        assert!(kept.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ignores_programs_whatever_the_case() {
        assert!(Settings::default().ignores("FUSION360.EXE"));
        assert!(!Settings::default().ignores("chrome.exe"));
    }
}
