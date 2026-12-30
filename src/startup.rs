const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "CapDial";
/// Tells a start with Windows from one by hand: only the first may change the output.
pub const LOGIN: &str = "--login";

pub fn is_enabled() -> bool { windows_registry::CURRENT_USER.open(RUN_KEY).and_then(|k| k.get_string(NAME)).is_ok() }

pub fn set(enabled: bool) -> Result<(), String> {
    let key = windows_registry::CURRENT_USER.create(RUN_KEY).map_err(|e| e.to_string())?;
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        key.set_string(NAME, format!("\"{}\" {LOGIN}", exe.display())).map_err(|e| e.to_string())
    } else if is_enabled() {
        key.remove_value(NAME).map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}
