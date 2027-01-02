//! Where the database key is kept: encrypted by Windows for this account (DPAPI), in the macOS
//! Keychain, or in the Linux Secret Service. A Linux desktop without one gets a private file.

use super::Key;
use std::io::Write;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

fn file(folder: &Path) -> PathBuf {
    folder.join("database.key")
}

/// Complete or not there at all, and never readable by another account.
#[allow(dead_code)]
fn write(folder: &Path, bytes: &[u8]) -> Result<(), String> {
    let text = |e: std::io::Error| format!("The database key could not be saved: {e}");
    let mut temp = tempfile::NamedTempFile::new_in(folder).map_err(text)?; // 0600 on Linux and macOS.
    temp.write_all(bytes).map_err(text)?;
    temp.as_file().sync_all().map_err(text)?;
    temp.persist(file(folder)).map_err(|e| text(e.error))?;
    Ok(())
}

#[allow(dead_code)]
fn read(folder: &Path) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
    match std::fs::read(file(folder)) {
        Ok(bytes) => Ok(Some(Zeroizing::new(bytes))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("The database key could not be read: {e}")),
    }
}

/// Save, then read back: a key that did not arrive would lock the user out.
pub async fn save(folder: &Path, key: &Key) -> Result<(), String> {
    system::save(folder, key).await?;
    match load(folder).await? {
        Some(saved) if *saved.0 == *key.0 => Ok(()),
        _ => Err("The system's key store did not keep the database key.".into()),
    }
}

pub async fn load(folder: &Path) -> Result<Option<Key>, String> {
    system::load(folder).await
}

pub fn is_protected(folder: &Path) -> bool {
    !cfg!(target_os = "linux") || !file(folder).exists()
}

#[cfg(windows)]
mod system {
    use super::*;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    const PURPOSE: &[u8] = b"zdr-note-taker database key";

    fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr() as *mut u8 }
    }

    fn convert(input: &[u8], protect: bool) -> std::io::Result<Zeroizing<Vec<u8>>> {
        let (input, purpose) = (blob(input), blob(PURPOSE));
        let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: the blobs point to live slices; Windows allocates the output, which is copied and freed.
        unsafe {
            let (none, flags) = (std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN);
            let ok = if protect {
                CryptProtectData(&input, none, &purpose, none as _, none as _, flags, &mut output)
            } else {
                CryptUnprotectData(&input, std::ptr::null_mut(), &purpose, none as _, none as _, flags, &mut output)
            };
            if ok == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let found = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
            let copy = Zeroizing::new(found.to_vec());
            zeroize::Zeroize::zeroize(found);
            LocalFree(output.pbData as _);
            Ok(copy)
        }
    }

    pub async fn save(folder: &Path, key: &Key) -> Result<(), String> {
        let sealed = convert(&key.0[..], true).map_err(|e| format!("Windows could not protect the database key: {e}"))?;
        write(folder, &sealed)
    }

    pub async fn load(folder: &Path) -> Result<Option<Key>, String> {
        let Some(sealed) = read(folder)? else { return Ok(None) };
        let bytes = convert(&sealed, false).map_err(|e| {
            log::error!("Windows did not open the database key: {e}");
            "Windows cannot open the database key for this account. Enter your recovery key.".to_string()
        })?;
        Key::from_bytes(&bytes).map(Some).ok_or_else(|| "The saved database key is damaged. Enter your recovery key.".into())
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::*;
    use security_framework::passwords::{get_generic_password, set_generic_password};

    const SERVICE: &str = "ZDR Note Taker";
    const NOT_FOUND: i32 = -25300;

    /// One key for each data folder, so tests and copies do not overwrite each other's.
    fn account(folder: &Path) -> String {
        format!("database key for {}", folder.file_name().unwrap_or_default().to_string_lossy())
    }

    pub async fn save(folder: &Path, key: &Key) -> Result<(), String> {
        set_generic_password(SERVICE, &account(folder), &key.0[..]).map_err(|e| format!("The Keychain did not save the database key: {e}"))
    }

    pub async fn load(folder: &Path) -> Result<Option<Key>, String> {
        match get_generic_password(SERVICE, &account(folder)) {
            Ok(bytes) => Key::from_bytes(&Zeroizing::new(bytes)).map(Some)
                .ok_or_else(|| "The saved database key is damaged. Enter your recovery key.".into()),
            Err(e) if e.code() == NOT_FOUND => Ok(None),
            Err(e) => Err(format!("The Keychain did not give access to the database key. Allow it, then try again. ({e})")),
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use super::*;
    use secret_service::{EncryptionType, SecretService};
    use std::collections::HashMap;
    use std::time::Duration;

    fn labels(folder: &Path) -> HashMap<String, String> {
        HashMap::from([
            ("application".into(), "zdr-note-taker".into()),
            ("folder".into(), folder.file_name().unwrap_or_default().to_string_lossy().into_owned()),
        ])
    }

    /// The desktop may ask for a password first, so this waits, but not for ever.
    async fn patient<T>(work: impl std::future::Future<Output = Result<T, secret_service::Error>>) -> Result<T, String> {
        match tokio::time::timeout(Duration::from_secs(120), work).await {
            Ok(result) => result.map_err(|e| e.to_string()),
            Err(_) => Err("no answer".into()),
        }
    }

    async fn store(folder: &Path, key: &Key) -> Result<(), String> {
        patient(async {
            let service = SecretService::connect(EncryptionType::Dh).await?;
            let collection = service.get_default_collection().await?;
            collection.unlock().await?;
            let labels = labels(folder);
            let labels = labels.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            collection.create_item("ZDR Note Taker database key", labels, &key.0[..], true, "application/octet-stream").await?;
            Ok(())
        })
        .await
    }

    async fn find(folder: &Path) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
        patient(async {
            let service = SecretService::connect(EncryptionType::Dh).await?;
            let labels = labels(folder);
            let found = service.search_items(labels.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect()).await?;
            let Some(item) = found.unlocked.first().or(found.locked.first()) else { return Ok(None) };
            item.unlock().await?;
            Ok(Some(Zeroizing::new(item.get_secret().await?)))
        })
        .await
    }

    pub async fn save(folder: &Path, key: &Key) -> Result<(), String> {
        match store(folder, key).await {
            Ok(()) => {
                let _ = super::super::wipe(&file(folder));
                Ok(())
            }
            Err(e) if crate::policy::get().require_system_key_store => {
                Err(format!("Your organization requires a system key store, and none is available: {e}"))
            }
            Err(e) => {
                log::warn!("No system key store, so the database key goes in a private file: {e}");
                write(folder, &key.0[..])
            }
        }
    }

    pub async fn load(folder: &Path) -> Result<Option<Key>, String> {
        let damaged = || "The saved database key is damaged. Enter your recovery key.".to_string();
        if let Some(bytes) = read(folder)? {
            let key = Key::from_bytes(&bytes).ok_or_else(damaged)?;
            if crate::policy::get().require_system_key_store {
                store(folder, &key).await.map_err(|e| format!("Your organization requires a system key store, and none is available: {e}"))?;
                super::super::wipe(&file(folder)).map_err(|e| e.to_string())?;
            }
            return Ok(Some(key));
        }
        match find(folder).await {
            Ok(Some(bytes)) => Key::from_bytes(&bytes).map(Some).ok_or_else(damaged),
            Ok(None) => Ok(None),
            // A new database can use a file. An existing one needs the key store back.
            Err(_) if !super::super::exists(&folder.join(super::super::DATABASE)) => Ok(None),
            Err(e) => {
                let path = folder.join(super::super::DATABASE);
                if super::super::is_plain(&path).unwrap_or(false) {
                    return Ok(None);
                }
                Err(format!("The system's key store did not answer. Unlock it, then try again. ({e})"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_key_comes_back_and_is_not_readable_on_windows() {
        let parent = tempfile::tempdir().unwrap();
        let folder = parent.path().join(format!("test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        assert!(load(&folder).await.unwrap().is_none());
        let key = Key::new().unwrap();
        save(&folder, &key).await.unwrap();
        assert_eq!(*load(&folder).await.unwrap().unwrap().0, *key.0);
        let again = Key::new().unwrap();
        save(&folder, &again).await.unwrap();
        assert_eq!(*load(&folder).await.unwrap().unwrap().0, *again.0);
        #[cfg(windows)]
        assert!(!std::fs::read(file(&folder)).unwrap().windows(32).any(|w| w == &again.0[..]));
        #[cfg(unix)]
        if file(&folder).exists() {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(file(&folder)).unwrap().permissions().mode() & 0o777, 0o600);
        }
        #[cfg(target_os = "macos")]
        {
            assert!(!file(&folder).exists());
            let account = format!("database key for {}", folder.file_name().unwrap().to_string_lossy());
            security_framework::passwords::delete_generic_password("ZDR Note Taker", &account).unwrap();
        }
    }
}
