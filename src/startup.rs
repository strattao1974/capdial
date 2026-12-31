use std::path::Path;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "CapDial";
/// Tells a start with Windows from one by hand: only the first may change the output.
pub const LOGIN: &str = "--login";

fn command(exe: &Path) -> String { format!("\"{}\" {LOGIN}", exe.display()) }

pub fn is_enabled() -> bool { windows_registry::CURRENT_USER.open(RUN_KEY).and_then(|k| k.get_string(NAME)).is_ok() }

pub fn set(enabled: bool) -> Result<(), String> {
    let key = windows_registry::CURRENT_USER.create(RUN_KEY).map_err(|e| e.to_string())?;
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        key.set_string(NAME, command(&exe)).map_err(|e| e.to_string())
    } else if is_enabled() {
        key.remove_value(NAME).map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}

/// The entry to write when CapDial was moved after "Start with Windows" was ticked. `None` while the program it names is
/// still there, so that trying out a second copy doesn't take over.
fn repaired(entry: &str, exe: &Path) -> Option<String> {
    let named = entry.strip_prefix('"').and_then(|e| e.split_once('"')).map_or(entry, |(path, _)| path);
    (!Path::new(named).exists()).then(|| command(exe))
}

pub fn repair() {
    let Ok(entry) = windows_registry::CURRENT_USER.open(RUN_KEY).and_then(|k| k.get_string(NAME)) else { return };
    if std::env::current_exe().is_ok_and(|exe| repaired(&entry, &exe).is_some()) { let _ = set(true); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_program_gets_a_new_entry() {
        assert_eq!(repaired(r#""C:\gone\capdial.exe" --login"#, Path::new(r"C:\new\capdial.exe")).as_deref(), Some(r#""C:\new\capdial.exe" --login"#));
    }

    #[test]
    fn an_entry_whose_program_is_still_there_is_left_alone() {
        let here = std::env::current_exe().unwrap();
        assert_eq!(repaired(&command(&here), Path::new(r"C:\new\capdial.exe")), None);
    }
}
