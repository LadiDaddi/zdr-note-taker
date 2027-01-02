//! The two required local models: who is speaking, and what is personal information.
//! Files are pinned by commit and SHA-256. IT can pre-place them so no download is needed.

use anyhow::{anyhow, Result};
use futures_util::StreamExt;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use tauri::{AppHandle, Emitter, Manager, Runtime};

struct Item {
    name: &'static str,
    url: &'static str,
    bytes: u64,
    sha256: &'static str,
}

const SPEAKER: Item = Item {
    name: "nemotron-3-diarization.onnx",
    url: "https://huggingface.co/altunenes/parakeet-rs/resolve/6dc29320cd91b7f89552bd27cf2042faebc65f70/nemotron-3-diarization/nemotron3_diar_v3.onnx",
    bytes: 402_167_515,
    sha256: "c32d6056f1ca52bdd50a74e1e7c66d91e5147bc29f19ffa4c39cbe5452397d15",
};
const PRIVACY: Item = Item {
    name: "pii-redactor-small.onnx",
    url: "https://huggingface.co/Horizon-Labs/pii-redactor-small/resolve/d68e6d89698de9bd91c1dadc49d16479024b7213/onnx/model_quantized.onnx",
    bytes: 268_496_006,
    sha256: "0866ce86f352b1a1149049e87511aa68b1cb87958a3a4fa5ef5f63536d94ffa0",
};
const TOKENIZER: Item = Item {
    name: "pii-redactor-small-tokenizer.json",
    url: "https://huggingface.co/Horizon-Labs/pii-redactor-small/resolve/d68e6d89698de9bd91c1dadc49d16479024b7213/tokenizer.json",
    bytes: 34_363_288,
    sha256: "ac6fc8196d1db9ef82e68f6088e8d77d711b8c6f07589cec7d9d59c4adfc9a1e",
};
const ITEMS: [&Item; 3] = [&PRIVACY, &TOKENIZER, &SPEAKER];
/// Answers questions about a meeting. Downloaded only if the user asks for it.
const ANSWERS: Item = Item {
    name: "granite-4.2-3b-Q4_K_M.gguf",
    url: "https://huggingface.co/ibm-granite/granite-4.2-3b-GGUF/resolve/c40945d71cd90f249a56985e8155551a9188dc30/granite-4.2-3b-Q4_K_M.gguf",
    bytes: 2_244_011_552,
    sha256: "e0406663965846ae22a403456eb826ccce5f450840491f71952f18a7cb78e7d5",
};

static DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
/// Files (path, size, modified time) whose hash was checked in this run. Each stays open:
/// on Windows that stops every program from changing, replacing or deleting it until exit.
type Checked = std::collections::HashMap<(PathBuf, u64, Option<std::time::SystemTime>), std::fs::File>;
static VERIFIED: LazyLock<Mutex<Checked>> = LazyLock::new(Default::default);
static DOWNLOADING: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(Default::default);

pub fn set_directory<R: Runtime>(app: &AppHandle<R>) {
    if let Ok(dir) = app.path().app_data_dir() {
        *DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir.join("models").join("safety"));
    }
}

#[cfg(test)]
pub(crate) fn set_directory_for_test(dir: PathBuf) {
    *DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir);
}

fn user_dir() -> Option<PathBuf> {
    DIR.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Read-only location an administrator can fill for every user on a PC.
pub(crate) fn shared_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    return std::env::var_os("ProgramData").map(|p| PathBuf::from(p).join("ZDR Note Taker").join("models"));
    // Nobody can write to /usr/share on a Mac.
    #[cfg(target_os = "macos")]
    return Some(PathBuf::from("/Library/Application Support/ZDR Note Taker/models"));
    #[cfg(target_os = "linux")]
    return Some(PathBuf::from("/usr/share/zdr-note-taker/models"));
}

fn find(item: &Item) -> Option<PathBuf> {
    [shared_dir(), user_dir()]
        .into_iter()
        .flatten()
        .map(|dir| dir.join(item.name))
        .find(|p| std::fs::metadata(p).is_ok_and(|m| m.len() == item.bytes))
}

/// Open for reading. On Windows, others may read the file while it is open but not change it.
fn open_locked(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 1); // FILE_SHARE_READ
    options.open(path)
}

fn hash(mut file: &std::fs::File) -> Result<String> {
    let mut digest = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok(format!("{:x}", digest.finalize()));
        }
        digest.update(&buffer[..read]);
    }
}

/// Find the file and check it is exactly the pinned one before it is loaded.
fn verified(item: &Item) -> Result<PathBuf> {
    let path = find(item).ok_or_else(|| anyhow!("{} is not installed", item.name))?;
    check_file(&path, item.sha256)?;
    Ok(path)
}

/// Fail unless the file's SHA-256 is `expected`. A file that has not changed since it
/// passed in this run is not read again.
pub(crate) fn check_file(path: &Path, expected: &str) -> Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    // Held during the read, so a second caller waits for the result instead of reading again.
    let mut verified = VERIFIED.lock().unwrap_or_else(|e| e.into_inner());
    let file = open_locked(path).map_err(|e| anyhow!("{name} cannot be read: {e}"))?;
    let meta = file.metadata()?;
    let key = (path.to_path_buf(), meta.len(), meta.modified().ok());
    if verified.contains_key(&key) {
        return Ok(());
    }
    if hash(&file)? != expected {
        return Err(anyhow!("{name} does not match its expected checksum"));
    }
    verified.insert(key, file);
    Ok(())
}

/// Let go of checked files under `dir` so the app can delete them.
pub(crate) fn release(dir: &Path) {
    VERIFIED.lock().unwrap_or_else(|e| e.into_inner()).retain(|(path, ..), _| !path.starts_with(dir));
}

/// Check the installed files at startup, so pressing record does not wait for it.
pub fn check_installed() {
    for item in ITEMS {
        if find(item).is_some() {
            if let Err(e) = verified(item) {
                log::error!("Model check failed: {e}");
            }
        }
    }
}

/// An administrator turns off all downloads by creating a file named `no-downloads`
/// in the shared models folder. The app then uses only files already on the PC.
pub(crate) fn downloads_allowed() -> Result<()> {
    crate::policy::allow_downloads().map_err(|e| anyhow!(e))?;
    downloads_allowed_in(shared_dir().as_deref())
}

pub(crate) fn answer_model_name() -> &'static str {
    ANSWERS.name
}

fn downloads_allowed_in(shared: Option<&Path>) -> Result<()> {
    match shared {
        Some(dir) if dir.join("no-downloads").exists() => Err(anyhow!(
            "Downloads are turned off by your administrator. Ask IT to install the models."
        )),
        _ => Ok(()),
    }
}

pub fn speaker_model() -> Option<PathBuf> {
    verified(&SPEAKER).map_err(|e| log::warn!("Speaker model unavailable: {e}")).ok()
}

pub fn privacy_model() -> Result<(PathBuf, PathBuf)> {
    Ok((verified(&PRIVACY)?, verified(&TOKENIZER)?))
}

#[derive(Serialize, Clone)]
pub struct Status {
    ready: bool,
    total_mb: u64,
    missing_mb: u64,
}

#[tauri::command]
pub fn safety_models_status() -> Status {
    let mb = |items: &mut dyn Iterator<Item = &&Item>| items.map(|i| i.bytes).sum::<u64>() / 1_000_000;
    let missing_mb = mb(&mut ITEMS.iter().filter(|i| find(i).is_none()));
    Status { ready: ITEMS.iter().all(|i| find(i).is_some()), total_mb: mb(&mut ITEMS.iter()), missing_mb }
}

#[tauri::command]
pub async fn safety_models_download<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    // A second caller waits for the first, then finds the files already in place.
    let _one = DOWNLOADING.lock().await;
    download_all(&app, &ITEMS, "safety-models-progress").await.map_err(|e| {
        log::error!("Safety model download failed: {e}");
        format!("Could not download the speaker and privacy models: {e}")
    })
}

async fn download_all<R: Runtime>(app: &AppHandle<R>, items: &[&'static Item], progress: &str) -> Result<()> {
    let dir = user_dir().ok_or_else(|| anyhow!("App data folder is unavailable"))?;
    std::fs::create_dir_all(&dir)?;
    let missing: Vec<&Item> = items.iter().copied().filter(|i| find(i).is_none()).collect();
    if missing.is_empty() {
        return Ok(());
    }
    downloads_allowed()?;
    let client = reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(std::time::Duration::from_secs(30))
        .read_timeout(std::time::Duration::from_secs(60))
        .build()?;
    let total: u64 = missing.iter().map(|i| i.bytes).sum();
    let mut done = 0u64;
    let mut last = 101;
    for item in missing {
        let response = client.get(item.url).send().await?.error_for_status()?;
        let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
        let mut digest = Sha256::new();
        let mut size = 0u64;
        let mut stream = response.bytes_stream();
        while let Some(part) = stream.next().await {
            let part = part?;
            size += part.len() as u64;
            if size > item.bytes {
                break;
            }
            digest.update(&part);
            temp.write_all(&part)?;
            let percent = (done + size) * 100 / total.max(1);
            if percent != last {
                last = percent;
                let _ = app.emit(progress, percent);
            }
        }
        if size != item.bytes || format!("{:x}", digest.finalize()) != item.sha256 {
            return Err(anyhow!("{} did not match its expected checksum", item.name));
        }
        temp.as_file().sync_all()?;
        temp.persist(dir.join(item.name))?;
        done += size;
    }
    Ok(())
}

/// The answering model, once its checksum is confirmed. Reading it takes a few seconds.
pub(crate) fn answer_model() -> Result<PathBuf> {
    verified(&ANSWERS)
}

pub(crate) fn answer_model_ready() -> bool {
    find(&ANSWERS).is_some()
}

#[tauri::command]
pub fn answer_model_status() -> Status {
    let ready = find(&ANSWERS).is_some();
    let mb = ANSWERS.bytes / 1_000_000;
    Status { ready, total_mb: mb, missing_mb: if ready { 0 } else { mb } }
}

#[tauri::command]
pub async fn answer_model_download<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    let _one = DOWNLOADING.lock().await;
    download_all(&app, &[&ANSWERS], "answer-model-progress").await.map_err(|e| {
        log::error!("Answer model download failed: {e}");
        format!("Could not download the answer model: {e}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_file_is_refused_even_after_it_passed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("model.onnx");
        std::fs::write(&path, b"ABCD").unwrap();
        let good = hash(&open_locked(&path).unwrap()).unwrap();
        check_file(&path, &good).unwrap();
        #[cfg(windows)]
        {
            assert!(std::fs::write(&path, b"ABCDE").is_err(), "a checked file must be locked");
            assert!(std::fs::remove_file(&path).is_err());
            assert_eq!(std::fs::read(&path).unwrap(), b"ABCD");
        }
        release(dir.path());
        std::fs::write(&path, b"ABCDE").unwrap();
        assert!(check_file(&path, &good).is_err());
        assert!(check_file(&dir.path().join("missing"), &good).is_err());
    }

    #[test]
    fn administrator_can_turn_downloads_off() {
        let dir = tempfile::tempdir().unwrap();
        assert!(downloads_allowed_in(None).is_ok());
        assert!(downloads_allowed_in(Some(dir.path())).is_ok());
        std::fs::write(dir.path().join("no-downloads"), b"").unwrap();
        assert!(downloads_allowed_in(Some(dir.path())).is_err());
    }
}
