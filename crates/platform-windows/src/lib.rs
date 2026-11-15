use std::{fs, path::Path};

mod network;
pub use network::NetworkWatcher;
mod route;
pub use route::has_ready_peer_route;
mod power;
pub use power::PowerWatcher;
mod autostart;
pub use autostart::{autostart_enabled, set_autostart};
mod ble;
pub use ble::{BleNudge, SERVICE_UUID_TEXT};
#[cfg(windows)]
mod instance;
#[cfg(windows)]
pub use instance::SingleInstance;
pub mod clipboard;
pub use clipboard::{ClipboardWatcher, write_clipboard};
pub mod explorer;
pub use explorer::*;

#[cfg(windows)]
pub fn load_or_create_key(path: &Path) -> Result<[u8; 32], String> {
    use ring::rand::{SecureRandom, SystemRandom};
    if path.exists() {
        return unprotect(&fs::read(path).map_err(|e| format!("read protected key: {e}"))?);
    }

    let mut key = [0u8; 32];
    SystemRandom::new()
        .fill(&mut key)
        .map_err(|_| "OS random generation failed".to_owned())?;
    let protected = protect(&key)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create key directory: {e}"))?;
    }
    let temp = path.with_extension(format!("key-{}.tmp", std::process::id()));
    let result = (|| {
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|e| format!("create protected key temporary file: {e}"))?;
        file.write_all(&protected)
            .map_err(|e| format!("write protected key: {e}"))?;
        file.sync_all()
            .map_err(|e| format!("flush protected key: {e}"))?;
        match fs::hard_link(&temp, path) {
            Ok(()) => Ok(key),
            Err(_) if path.exists() => {
                unprotect(&fs::read(path).map_err(|e| format!("read protected key: {e}"))?)
            }
            Err(e) => Err(format!("install protected key: {e}")),
        }
    })();
    let _ = fs::remove_file(temp);
    result
}

#[cfg(windows)]
fn protect(bytes: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(
            &input,
            windows::core::PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    }
    .map_err(|e| format!("Windows key protection failed: {e}"))?;
    Ok(unsafe { copy_and_free(output) })
}

#[cfg(windows)]
fn unprotect(bytes: &[u8]) -> Result<[u8; 32], String> {
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    }
    .map_err(|e| format!("Windows key unprotection failed: {e}"))?;
    let clear = unsafe { copy_and_free(output) };
    clear
        .try_into()
        .map_err(|_| "protected key has invalid length".to_owned())
}

#[cfg(windows)]
unsafe fn copy_and_free(
    blob: windows::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB,
) -> Vec<u8> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    let bytes = unsafe { std::slice::from_raw_parts(blob.pbData, blob.cbData as usize) }.to_vec();
    unsafe {
        LocalFree(Some(HLOCAL(blob.pbData.cast())));
    }
    bytes
}

#[cfg(not(windows))]
pub fn load_or_create_key(_path: &Path) -> Result<[u8; 32], String> {
    Err("Windows DPAPI key wrapping is unavailable on this platform".into())
}
