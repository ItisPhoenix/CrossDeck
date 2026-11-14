use std::path::Path;

fn quote_windows_path(path: &[u16]) -> Result<Vec<u16>, String> {
    if path.is_empty() || path.contains(&0) {
        return Err("executable path is empty or contains NUL".into());
    }
    let mut quoted = vec![b'"' as u16];
    let mut slashes = 0usize;
    for &unit in path {
        if unit == b'\\' as u16 {
            slashes += 1;
        } else if unit == b'"' as u16 {
            quoted.extend(std::iter::repeat_n(b'\\' as u16, slashes * 2 + 1));
            quoted.push(unit);
            slashes = 0;
        } else {
            quoted.extend(std::iter::repeat_n(b'\\' as u16, slashes));
            quoted.push(unit);
            slashes = 0;
        }
    }
    quoted.extend(std::iter::repeat_n(b'\\' as u16, slashes * 2));
    quoted.push(b'"' as u16);
    quoted.push(0);
    Ok(quoted)
}

#[cfg(windows)]
pub fn set_autostart(enabled: bool, executable: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{Win32::System::Registry::*, core::w};

    if enabled && (!executable.is_absolute() || !executable.is_file()) {
        return Err("autostart requires an existing absolute executable path".into());
    }
    if enabled {
        let path: Vec<_> = executable.as_os_str().encode_wide().collect();
        let mut value = quote_windows_path(&path)?;
        value.pop();
        value.extend(" --background".encode_utf16());
        value.push(0);
        let key = create_key(
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            KEY_WRITE,
        )
        .map_err(|error| format!("create autostart registry key failed: {error}"))?;
        set_value(key.0, w!("CrossDeck3"), &value)?;
        if let Ok(appdata) = std::env::var("APPDATA") {
            let startup_dir = std::path::PathBuf::from(appdata)
                .join(r"Microsoft\Windows\Start Menu\Programs\Startup");
            if startup_dir.is_dir() {
                let startup_file = startup_dir.join("CrossDeck3.cmd");
                let content = format!("@start \"\" \"{}\" --background\r\n", executable.display());
                let _ = std::fs::write(startup_file, content);
            }
        }
        Ok(())
    } else {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let startup_file = std::path::PathBuf::from(appdata)
                .join(r"Microsoft\Windows\Start Menu\Programs\Startup\CrossDeck3.cmd");
            if startup_file.exists() {
                let _ = std::fs::remove_file(startup_file);
            }
        }
        let key = match open_key(
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            KEY_WRITE,
        ) {
            Ok(key) => key,
            Err(error) if error == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND.0 => {
                return Ok(());
            }
            Err(error) => return Err(format!("open autostart registry key failed: {error}")),
        };
        let status = unsafe { RegDeleteValueW(key.0, w!("CrossDeck3")) };
        if status == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND
            || status == windows::Win32::Foundation::NO_ERROR
        {
            Ok(())
        } else {
            Err(format!(
                "remove autostart registry value failed: {}",
                status.0
            ))
        }
    }
}

#[cfg(not(windows))]
pub fn set_autostart(_enabled: bool, _executable: &Path) -> Result<(), String> {
    Err("Windows autostart is unavailable on this platform".into())
}

#[cfg(windows)]
pub fn autostart_enabled() -> Result<bool, String> {
    use windows::{Win32::System::Registry::*, core::w};
    let registry_enabled = match open_key(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
        KEY_READ,
    ) {
        Ok(key) => read_value(key.0, w!("CrossDeck3"))
            .map(|value| value.is_some_and(|value| !value.is_empty()))?,
        Err(error) if error == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND.0 => false,
        Err(error) => return Err(format!("open autostart registry key failed: {error}")),
    };
    if registry_enabled {
        return Ok(true);
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        let startup_file = std::path::PathBuf::from(appdata)
            .join(r"Microsoft\Windows\Start Menu\Programs\Startup\CrossDeck3.cmd");
        if startup_file.is_file() {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(not(windows))]
pub fn autostart_enabled() -> Result<bool, String> {
    Err("Windows autostart is unavailable on this platform".into())
}

#[cfg(windows)]
struct RegistryKey(windows::Win32::System::Registry::HKEY);

#[cfg(windows)]
impl Drop for RegistryKey {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::System::Registry::RegCloseKey(self.0);
        }
    }
}

#[cfg(windows)]
fn create_key(
    path: windows::core::PCWSTR,
    access: windows::Win32::System::Registry::REG_SAM_FLAGS,
) -> Result<RegistryKey, u32> {
    use windows::Win32::System::Registry::*;
    let mut key = HKEY::default();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            path,
            None,
            windows::core::PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            access,
            None,
            &mut key,
            None,
        )
    };
    if status == windows::Win32::Foundation::NO_ERROR {
        Ok(RegistryKey(key))
    } else {
        Err(status.0)
    }
}

#[cfg(windows)]
fn open_key(
    path: windows::core::PCWSTR,
    access: windows::Win32::System::Registry::REG_SAM_FLAGS,
) -> Result<RegistryKey, u32> {
    use windows::Win32::System::Registry::*;
    let mut key = HKEY::default();
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path, None, access, &mut key) };
    if status == windows::Win32::Foundation::NO_ERROR {
        Ok(RegistryKey(key))
    } else {
        Err(status.0)
    }
}

#[cfg(windows)]
fn set_value(
    key: windows::Win32::System::Registry::HKEY,
    name: windows::core::PCWSTR,
    value: &[u16],
) -> Result<(), String> {
    use windows::Win32::System::Registry::{REG_SZ, RegSetValueExW};
    let bytes: Vec<u8> = value.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    let status = unsafe { RegSetValueExW(key, name, None, REG_SZ, Some(&bytes)) };
    if status == windows::Win32::Foundation::NO_ERROR {
        Ok(())
    } else {
        Err(format!(
            "write autostart registry value failed: {}",
            status.0
        ))
    }
}

#[cfg(windows)]
fn read_value(
    key: windows::Win32::System::Registry::HKEY,
    name: windows::core::PCWSTR,
) -> Result<Option<String>, String> {
    use windows::Win32::System::Registry::{REG_SZ, REG_VALUE_TYPE, RegQueryValueExW};
    let mut kind = REG_VALUE_TYPE(0);
    let mut size = 0u32;
    let status =
        unsafe { RegQueryValueExW(key, name, None, Some(&mut kind), None, Some(&mut size)) };
    if status == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if status != windows::Win32::Foundation::NO_ERROR {
        return Err(format!(
            "query autostart registry value failed: {}",
            status.0
        ));
    }
    if kind != REG_SZ || size > 65536 || !size.is_multiple_of(2) {
        return Err("autostart registry value has invalid type or size".into());
    }
    let mut bytes = vec![0u8; size as usize];
    let status = unsafe {
        RegQueryValueExW(
            key,
            name,
            None,
            Some(&mut kind),
            Some(bytes.as_mut_ptr()),
            Some(&mut size),
        )
    };
    if status != windows::Win32::Foundation::NO_ERROR || kind != REG_SZ {
        return Err(format!(
            "read autostart registry value failed: {}",
            status.0
        ));
    }
    bytes.truncate(size as usize);
    let mut units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    if units.last() == Some(&0) {
        units.pop();
    }
    String::from_utf16(&units)
        .map(Some)
        .map_err(|_| "autostart registry value is invalid UTF-16".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_path_quoting_handles_spaces_and_trailing_slashes() {
        let path: Vec<u16> = r"C:\Program Files\CrossDeck\app.exe"
            .encode_utf16()
            .collect();
        let quoted = quote_windows_path(&path).unwrap();
        assert_eq!(
            String::from_utf16(&quoted[..quoted.len() - 1]).unwrap(),
            r#""C:\Program Files\CrossDeck\app.exe""#
        );
        let trailing: Vec<u16> = r"C:\Folder Name\".encode_utf16().collect();
        let quoted = quote_windows_path(&trailing).unwrap();
        assert_eq!(
            String::from_utf16(&quoted[..quoted.len() - 1]).unwrap(),
            r#""C:\Folder Name\\""#
        );
        assert!(quote_windows_path(&[]).is_err());
        assert!(quote_windows_path(&[0]).is_err());
    }
}

#[cfg(all(test, windows))]
mod registry_tests {
    use super::*;
    use windows::{Win32::System::Registry::*, core::PCWSTR};

    #[test]
    fn temporary_registry_value_round_trips_without_touching_run_key() {
        let name = format!("Software\\CrossDeck3Tests\\{}", std::process::id());
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let value_name: Vec<u16> = "TemporaryValue".encode_utf16().chain([0]).collect();
        let value: Vec<u16> = r#""C:\Test Path\app.exe""#.encode_utf16().chain([0]).collect();
        {
            let key = create_key(PCWSTR(wide.as_ptr()), KEY_WRITE | KEY_READ).unwrap();
            set_value(key.0, PCWSTR(value_name.as_ptr()), &value).unwrap();
            assert_eq!(
                read_value(key.0, PCWSTR(value_name.as_ptr()))
                    .unwrap()
                    .as_deref(),
                Some(r#""C:\Test Path\app.exe""#)
            );
        }
        unsafe {
            let _ = RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(wide.as_ptr()));
        }
    }
}
