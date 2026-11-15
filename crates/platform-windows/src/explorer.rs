use std::path::Path;

#[cfg(windows)]
pub fn register_explorer_context_menu(executable: &Path) -> Result<(), String> {
    use windows::{Win32::System::Registry::*, core::PCWSTR};

    if !executable.is_absolute() || !executable.is_file() {
        return Err("executable must be an absolute path to a file".into());
    }

    let exe_path_str = executable.to_string_lossy().into_owned();
    let command_str = format!("\"{}\" --send \"%1\"", exe_path_str);
    let icon_str = format!("\"{}\",0", exe_path_str);

    let targets = [
        "Software\\Classes\\*\\shell\\CrossDeck",
        "Software\\Classes\\Directory\\shell\\CrossDeck",
    ];

    for base in targets {
        let base_wide: Vec<u16> = format!("{base}\0").encode_utf16().collect();
        let cmd_wide: Vec<u16> = format!("{base}\\command\0").encode_utf16().collect();

        let menu_label: Vec<u16> = "Send with CrossDeck\0".encode_utf16().collect();
        let icon_val: Vec<u16> = format!("{icon_str}\0").encode_utf16().collect();
        let cmd_val: Vec<u16> = format!("{command_str}\0").encode_utf16().collect();

        let mut key = HKEY::default();
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(base_wide.as_ptr()),
                None,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut key,
                None,
            )
        };
        if status != windows::Win32::Foundation::NO_ERROR {
            return Err(format!("RegCreateKeyExW failed: {}", status.0));
        }

        unsafe {
            let _ = RegSetValueExW(
                key,
                PCWSTR::null(),
                None,
                REG_SZ,
                Some(std::slice::from_raw_parts(
                    menu_label.as_ptr() as *const u8,
                    menu_label.len() * 2,
                )),
            );
            let icon_name: Vec<u16> = "Icon\0".encode_utf16().collect();
            let _ = RegSetValueExW(
                key,
                PCWSTR(icon_name.as_ptr()),
                None,
                REG_SZ,
                Some(std::slice::from_raw_parts(
                    icon_val.as_ptr() as *const u8,
                    icon_val.len() * 2,
                )),
            );
            let _ = RegCloseKey(key);
        }

        let mut cmd_key = HKEY::default();
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(cmd_wide.as_ptr()),
                None,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut cmd_key,
                None,
            )
        };
        if status != windows::Win32::Foundation::NO_ERROR {
            return Err(format!("RegCreateKeyExW command failed: {}", status.0));
        }

        unsafe {
            let _ = RegSetValueExW(
                cmd_key,
                PCWSTR::null(),
                None,
                REG_SZ,
                Some(std::slice::from_raw_parts(
                    cmd_val.as_ptr() as *const u8,
                    cmd_val.len() * 2,
                )),
            );
            let _ = RegCloseKey(cmd_key);
        }
    }

    Ok(())
}

#[cfg(windows)]
pub fn unregister_explorer_context_menu() -> Result<(), String> {
    use windows::{Win32::System::Registry::*, core::PCWSTR};

    let subkeys = [
        "Software\\Classes\\*\\shell\\CrossDeck\\command",
        "Software\\Classes\\*\\shell\\CrossDeck",
        "Software\\Classes\\Directory\\shell\\CrossDeck\\command",
        "Software\\Classes\\Directory\\shell\\CrossDeck",
    ];

    for sub in subkeys {
        let wide: Vec<u16> = format!("{sub}\0").encode_utf16().collect();
        unsafe {
            let _ = RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(wide.as_ptr()));
        }
    }
    Ok(())
}

#[cfg(windows)]
pub fn is_explorer_context_menu_registered() -> bool {
    use windows::{Win32::System::Registry::*, core::PCWSTR};
    let wide: Vec<u16> = "Software\\Classes\\*\\shell\\CrossDeck\\command\0"
        .encode_utf16()
        .collect();
    let mut key = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wide.as_ptr()),
            None,
            KEY_READ,
            &mut key,
        )
    };
    if status == windows::Win32::Foundation::NO_ERROR {
        unsafe {
            let _ = RegCloseKey(key);
        }
        true
    } else {
        false
    }
}

pub fn open_path(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err("file does not exist".into());
    }
    std::process::Command::new("explorer")
        .arg(path)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn show_in_folder(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err("file does not exist".into());
    }
    std::process::Command::new("explorer")
        .arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_explorer_context_menu_registration_roundtrip() {
        let dummy_exe = std::env::current_exe().unwrap();
        register_explorer_context_menu(&dummy_exe).unwrap();
        assert!(is_explorer_context_menu_registered());

        unregister_explorer_context_menu().unwrap();
        assert!(!is_explorer_context_menu_registered());
    }
}
