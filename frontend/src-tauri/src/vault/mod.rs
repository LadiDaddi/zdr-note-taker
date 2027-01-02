//! Encrypts the database on disk.
//!
//! The database is a SQLCipher file. Its key is 32 random bytes kept by the operating system, so
//! a copied database cannot be read on another computer or account. If the key is lost, the only
//! way in is the recovery key, which is the same key in writing.

mod key_store;

use crate::database::manager::DatabaseManager;
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection};
use sqlx::{ConnectOptions, Connection};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use zeroize::Zeroizing;

pub const DATABASE: &str = "meeting_minutes.sqlite";

#[derive(Clone)]
pub struct Key(Zeroizing<[u8; 32]>);

impl Key {
    fn new() -> Result<Self, String> {
        let mut bytes = Zeroizing::new([0u8; 32]);
        getrandom::fill(&mut *bytes).map_err(|e| format!("No random numbers are available: {e}"))?;
        Ok(Self(bytes))
    }

    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        Some(Self(Zeroizing::new(bytes.try_into().ok()?)))
    }

    fn hex(&self) -> Zeroizing<String> {
        Zeroizing::new(self.0.iter().map(|b| format!("{b:02x}")).collect())
    }

    /// In groups of four, so it can be copied by hand.
    fn written(&self) -> String {
        let hex = self.hex();
        hex.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-")
    }

    fn parse(written: &str) -> Option<Self> {
        let hex: Zeroizing<String> = Zeroizing::new(written.chars().filter(|c| !c.is_whitespace() && *c != '-').collect());
        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let bytes: Zeroizing<Vec<u8>> =
            Zeroizing::new((0..64).step_by(2).filter_map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok()).collect());
        Self::from_bytes(&bytes)
    }

    fn literal(&self) -> String {
        format!("\"x'{}'\"", *self.hex())
    }
}

/// How every connection to the encrypted database is opened.
pub fn options(path: &Path, key: &Key) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
        .pragma("key", key.literal())
        .pragma("cipher_memory_security", "ON")
        .pragma("secure_delete", "ON")
        .pragma("temp_store", "MEMORY")
        // A statement in the log could hold the key or meeting text.
        .disable_statement_logging()
}

/// Why the database is not open. Nothing is deleted or replaced in this state.
static LOCKED: Mutex<Option<String>> = Mutex::new(None);

pub fn set_locked(reason: Option<String>) {
    *LOCKED.lock().unwrap_or_else(|e| e.into_inner()) = reason;
}

pub fn locked() -> Option<String> {
    LOCKED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

/// The unencrypted database of an older version, while it is being replaced.
fn plain_copy(path: &Path) -> PathBuf {
    beside(path, ".before-encryption")
}

fn is_plain(path: &Path) -> std::io::Result<bool> {
    let mut start = [0u8; 16];
    let mut file = std::fs::File::open(path)?;
    Ok(file.metadata()?.len() >= 16 && file.read_exact(&mut start).is_ok() && &start == b"SQLite format 3\0")
}

pub fn exists(path: &Path) -> bool {
    path.exists() || plain_copy(path).exists()
}

/// Write over a file before deleting it. An SSD may still keep an old copy of the blocks.
pub fn wipe(path: &Path) -> std::io::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let mut file = std::fs::OpenOptions::new().write(true).open(path)?;
    let mut left = file.metadata()?.len();
    let zeros = vec![0u8; 1 << 20];
    while left > 0 {
        let part = left.min(zeros.len() as u64) as usize;
        file.write_all(&zeros[..part])?;
        left -= part as u64;
    }
    file.sync_all()?;
    drop(file);
    std::fs::remove_file(path)
}

fn wipe_database(path: &Path) -> std::io::Result<()> {
    for ending in ["-wal", "-shm", "-journal"] {
        wipe(&beside(path, ending))?;
    }
    wipe(path)
}

async fn counts(db: &mut SqliteConnection) -> sqlx::Result<Vec<(String, i64)>> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
    )
    .fetch_all(&mut *db)
    .await?;
    let mut out = Vec::new();
    for table in tables {
        let count = sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM \"{}\"", table.replace('"', "\"\"")));
        out.push((table, sqlx::query_scalar(count).fetch_one(&mut *db).await?));
    }
    Ok(out)
}

/// Replace an unencrypted database with an encrypted copy. The original goes only after the copy
/// was read back and holds the same number of rows in every table.
async fn encrypt(path: &Path, key: &Key) -> Result<(), String> {
    let text = |e: sqlx::Error| e.to_string();
    let copy = beside(path, ".encrypting");
    wipe_database(&copy).map_err(|e| e.to_string())?;
    // Attaching a new file needs the permission to create one.
    let mut plain = SqliteConnectOptions::new().filename(path).create_if_missing(true).disable_statement_logging().connect().await.map_err(text)?;
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)").execute(&mut plain).await.map_err(text)?;
    let before = counts(&mut plain).await.map_err(text)?;
    let attach = format!("ATTACH DATABASE ? AS encrypted KEY {}", key.literal());
    sqlx::query(sqlx::AssertSqlSafe(attach)).bind(copy.to_string_lossy().as_ref()).execute(&mut plain).await.map_err(text)?;
    sqlx::query("SELECT sqlcipher_export('encrypted')").execute(&mut plain).await.map_err(text)?;
    sqlx::query("DETACH DATABASE encrypted").execute(&mut plain).await.map_err(text)?;
    plain.close().await.map_err(text)?;

    let mut check = options(&copy, key).connect().await.map_err(text)?;
    let sound: String = sqlx::query_scalar("PRAGMA integrity_check").fetch_one(&mut check).await.map_err(text)?;
    let after = counts(&mut check).await.map_err(text)?;
    check.close().await.map_err(text)?;
    if sound != "ok" || before != after || is_plain(&copy).unwrap_or(true) {
        let _ = wipe_database(&copy);
        return Err("The encrypted copy did not match the original.".into());
    }
    std::fs::File::options().write(true).open(&copy).and_then(|f| f.sync_all()).map_err(|e| e.to_string())?;
    std::fs::rename(path, plain_copy(path)).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(&copy, path) {
        let _ = std::fs::rename(plain_copy(path), path);
        return Err(e.to_string());
    }
    Ok(())
}

/// Open the database, creating or encrypting it if needed. An error says why it stays locked.
pub async fn open(path: &Path) -> Result<DatabaseManager, String> {
    let folder = path.parent().ok_or("The app data folder is unavailable.")?.to_path_buf();
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    private_folder(&folder);
    // The computer turned off between the two renames.
    if !path.exists() && plain_copy(path).exists() {
        std::fs::rename(plain_copy(path), path).map_err(|e| e.to_string())?;
    }
    let fresh = !path.exists();
    let plain = !fresh && is_plain(path).map_err(|e| format!("The database cannot be read: {e}"))?;
    let key = match key_store::load(&folder).await? {
        Some(key) => key,
        None if fresh || plain => {
            let key = Key::new()?;
            key_store::save(&folder, &key).await?;
            key
        }
        None => return Err("The key that opens your meetings is missing from this account. Enter your recovery key.".into()),
    };
    open_with(path, &key, plain).await
}

async fn open_with(path: &Path, key: &Key, plain: bool) -> Result<DatabaseManager, String> {
    if plain {
        log::info!("Encrypting the database");
        encrypt(path, key).await.map_err(|e| {
            format!("Your meetings could not be encrypted, so they were left as they were. Free some disk space and try again. ({e})")
        })?;
    }
    let manager = DatabaseManager::open(path, key).await.map_err(|e| {
        let text = e.to_string();
        if text.contains("not a database") {
            "The key on this account does not fit this database. Enter your recovery key.".to_string()
        } else {
            format!("The database could not be opened: {text}")
        }
    })?;
    // Only now is the old file surely not needed.
    if let Err(e) = wipe_database(&plain_copy(path)).and_then(|_| {
        for ending in ["-wal", "-shm"] {
            let old = beside(path, ending);
            if old.exists() && is_plain_wal(&old) {
                log::warn!("An unencrypted log file is still beside the database");
            }
        }
        Ok(())
    }) {
        log::error!("The unencrypted copy could not be deleted and will be tried again: {e}");
    }
    Ok(manager)
}

/// SQLCipher leaves the header of a log file readable, so look at the page size only as a hint.
fn is_plain_wal(path: &Path) -> bool {
    std::fs::read(path).is_ok_and(|b| b.windows(13).any(|w| w == b"CREATE TABLE "))
}

/// Other accounts on the computer have no business here.
fn private_folder(_folder: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Err(e) = std::fs::set_permissions(_folder, std::fs::Permissions::from_mode(0o700)) {
            log::warn!("The app data folder's permissions were not changed: {e}");
        }
    }
}

/// Open with a key the user typed, then keep it on this account.
pub async fn recover(path: &Path, written: &str) -> Result<DatabaseManager, String> {
    let key = Key::parse(written).ok_or("A recovery key has 64 characters, from 0 to 9 and a to f.")?;
    let manager = DatabaseManager::open(path, &key).await.map_err(|_| "This recovery key does not open the database.")?;
    key_store::save(path.parent().ok_or("The app data folder is unavailable.")?, &key).await?;
    Ok(manager)
}

pub async fn recovery_key(path: &Path) -> Result<String, String> {
    let folder = path.parent().ok_or("The app data folder is unavailable.")?;
    Ok(key_store::load(folder).await?.ok_or("The key was not found.")?.written())
}

/// Where the key is, for the settings page. False means a file, which protects less.
pub fn key_is_protected(path: &Path) -> bool {
    path.parent().is_some_and(key_store::is_protected)
}

/// Put an unreadable database aside, so the app can start empty.
pub fn set_aside(path: &Path) -> Result<(), String> {
    let name = format!(".locked-{}", chrono::Local::now().format("%Y%m%d-%H%M%S"));
    for ending in ["-wal", "-shm"] {
        let file = beside(path, ending);
        if file.exists() {
            std::fs::rename(&file, beside(&beside(path, &name), ending)).map_err(|e| e.to_string())?;
        }
    }
    std::fs::rename(path, beside(path, &name)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn old_database(path: &Path) {
        let mut db = SqliteConnectOptions::new().filename(path).create_if_missing(true)
            .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal).connect().await.unwrap();
        sqlx::migrate!("./migrations").run(&mut db).await.unwrap();
        sqlx::query("INSERT INTO meetings (id, title, created_at, updated_at) VALUES ('m', 'Purple walrus', '', '')")
            .execute(&mut db).await.unwrap();
        db.close().await.unwrap();
    }

    fn holds(folder: &Path, text: &str) -> bool {
        std::fs::read_dir(folder).unwrap().any(|f| {
            std::fs::read(f.unwrap().path()).unwrap().windows(text.len()).any(|w| w == text.as_bytes())
        })
    }

    #[tokio::test]
    async fn an_old_database_is_encrypted_and_nothing_is_lost() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DATABASE);
        old_database(&path).await;
        assert!(is_plain(&path).unwrap() && holds(dir.path(), "Purple walrus"));
        let key = Key::new().unwrap();
        let db = open_with(&path, &key, true).await.unwrap();
        let title: String = sqlx::query_scalar("SELECT title FROM meetings").fetch_one(db.pool()).await.unwrap();
        assert_eq!(title, "Purple walrus");
        sqlx::query("UPDATE meetings SET title = 'Green walrus'").execute(db.pool()).await.unwrap();
        // Also while it is open, with its log file.
        assert!(!holds(dir.path(), "walrus") && !holds(dir.path(), "CREATE TABLE"));
        db.cleanup().await.unwrap();
        assert!(!is_plain(&path).unwrap() && !plain_copy(&path).exists());
        assert!(open_with(&path, &Key::new().unwrap(), false).await.err().unwrap().contains("recovery key"));
        let again = open_with(&path, &Key::parse(&key.written()).unwrap(), false).await.unwrap();
        let title: String = sqlx::query_scalar("SELECT title FROM meetings").fetch_one(again.pool()).await.unwrap();
        assert_eq!(title, "Green walrus");
        // SQLCipher wipes its memory on exit, which crashes a connection that is still open.
        again.cleanup().await.unwrap();
    }

    #[test]
    fn a_recovery_key_survives_being_written_down() {
        let key = Key::new().unwrap();
        assert_eq!(*Key::parse(&format!(" {} ", key.written().to_uppercase())).unwrap().0, *key.0);
        assert!(Key::parse("1234").is_none() && Key::parse(&"é".repeat(32)).is_none());
    }

    #[test]
    fn an_unreadable_database_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DATABASE);
        std::fs::write(&path, "x").unwrap();
        set_aside(&path).unwrap();
        assert!(!path.exists() && std::fs::read_dir(dir.path()).unwrap().count() == 1);
    }
}
