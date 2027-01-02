//! The app had other names and folders before 0.14. This moves what they hold, once, at startup.
//!
//! Nothing is ever overwritten. What cannot be moved, such as a file open in another program, stays
//! where it is, and the next start tries again.

use sqlx::SqlitePool;
use std::io;
use std::path::{Path, PathBuf};

const OLD_ID: &str = "com.local.zeroaudionotes";
const HOME: &str = "zdr-note-taker";
const OLD_HOMES: [&str; 2] = ["Zero Audio Notes", "ZDR Note Taker"];
/// Another app also uses this folder, so only meetings from this app's database leave it.
const OLD_TRANSCRIPTS: &str = "meetily-recordings";

fn documents() -> PathBuf {
    dirs::document_dir().or_else(dirs::home_dir).unwrap_or_else(|| PathBuf::from("."))
}

/// Notes go here, unless the user picked another folder.
pub fn home() -> PathBuf {
    documents().join(HOME)
}

/// Transcript files go here.
pub fn transcripts() -> PathBuf {
    home().join("transcripts")
}

/// True for a folder that was once the default, so it does not count as the user's own choice.
pub fn is_old_home(folder: &Path) -> bool {
    OLD_HOMES.iter().any(|name| folder == documents().join(name))
}

/// Rename the folders with settings, database and models. Returns the ID to run with: the old one if
/// they are in use, because starting with an empty database would look like everything was lost.
pub fn settle_id(new: &str) -> String {
    #[allow(unused_mut)]
    let mut places: Vec<PathBuf> =
        [dirs::cache_dir(), dirs::config_dir(), dirs::data_local_dir(), dirs::data_dir()].into_iter().flatten().collect();
    #[cfg(target_os = "macos")]
    if let Some(library) = dirs::home_dir().map(|h| h.join("Library")) {
        places.insert(0, library.join("WebKit"));
        places.insert(0, library.join("Logs"));
    }
    // The web view of the version that was just closed can hold its files a little longer.
    for _ in 0..10 {
        match rename_all(&places, OLD_ID, new) {
            Ok(()) => return new.to_string(),
            Err(error) => eprintln!("Settings are still in use: {error}"),
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    OLD_ID.to_string()
}

/// All or none.
fn rename_all(places: &[PathBuf], old: &str, new: &str) -> io::Result<()> {
    let mut renamed = Vec::new();
    for place in places {
        let (from, to) = (place.join(old), place.join(new));
        if !from.is_dir() || to.exists() {
            continue;
        }
        if let Err(error) = std::fs::rename(&from, &to) {
            for (from, to) in renamed.into_iter().rev() {
                let _: io::Result<()> = std::fs::rename::<PathBuf, PathBuf>(to, from);
            }
            return Err(error);
        }
        renamed.push((from, to));
    }
    Ok(())
}

/// Move everything in one folder into another, keeping what is already there.
fn merge(from: &Path, to: &Path) -> io::Result<()> {
    if std::fs::symlink_metadata(to).is_err() {
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if std::fs::rename(from, to).is_ok() {
            return Ok(());
        }
        std::fs::create_dir_all(to)?; // Another drive, or something inside is in use.
    }
    let mut problem = None;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type()?;
        let result = if kind.is_dir() {
            merge(&source, &target)
        } else if std::fs::symlink_metadata(&target).is_ok() {
            Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("{} exists already", target.display())))
        } else if std::fs::rename(&source, &target).is_ok() {
            Ok(())
        } else if kind.is_file() {
            copy(&source, to, &target).and_then(|_| std::fs::remove_file(&source))
        } else {
            Err(io::Error::other(format!("{} is a link", source.display())))
        };
        if let Err(error) = result {
            problem = Some(error);
        }
    }
    match problem {
        Some(problem) => Err(problem),
        None => std::fs::remove_dir(from),
    }
}

/// Complete or not there at all, also when the computer turns off halfway.
fn copy(source: &Path, folder: &Path, target: &Path) -> io::Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(folder)?;
    io::copy(&mut std::fs::File::open(source)?, &mut temp)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(target).map_err(|e| e.error)?;
    Ok(())
}

/// Never over another file.
pub fn move_file(source: &Path, target: &Path) -> io::Result<()> {
    if std::fs::symlink_metadata(target).is_ok() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("{} exists already", target.display())));
    }
    if std::fs::rename(source, target).is_ok() {
        return Ok(());
    }
    copy(source, target.parent().unwrap_or(Path::new(".")), target)?;
    std::fs::remove_file(source)
}

pub async fn move_files(pool: Option<&SqlitePool>) {
    for name in OLD_HOMES {
        let old = documents().join(name);
        if old.is_dir() {
            match merge(&old, &home()) {
                Ok(()) => log::info!("Moved the notes from the \"{name}\" folder"),
                Err(e) => log::warn!("Some notes are still in the \"{name}\" folder: {e}"),
            }
        }
    }
    let Some(pool) = pool else { return };
    let places: Vec<PathBuf> = [dirs::audio_dir(), dirs::video_dir(), dirs::document_dir(), Some(PathBuf::from("."))]
        .into_iter().flatten().map(|p| p.join(OLD_TRANSCRIPTS)).collect();
    if let Err(e) = move_transcripts(pool, &places, &transcripts()).await {
        log::warn!("Transcript files were not moved: {e}");
    }
}

async fn move_transcripts(pool: &SqlitePool, places: &[PathBuf], to: &Path) -> sqlx::Result<()> {
    let meetings: Vec<(String, String)> =
        sqlx::query_as("SELECT id, folder_path FROM meetings WHERE folder_path IS NOT NULL").fetch_all(pool).await?;
    for (id, folder) in meetings {
        let from = Path::new(&folder);
        let (Some(name), Some(parent)) = (from.file_name(), from.parent()) else { continue };
        if !places.iter().any(|p| p == parent) {
            continue;
        }
        let target = to.join(name);
        if from.is_dir() {
            if let Err(e) = merge(from, &target) {
                log::warn!("The transcript files of {id} were not all moved: {e}");
                continue;
            }
        } else if !target.is_dir() {
            continue; // Deleted by the user.
        }
        sqlx::query("UPDATE meetings SET folder_path = ? WHERE id = ?")
            .bind(target.to_string_lossy().as_ref()).bind(&id).execute(pool).await?;
    }
    for place in places {
        let _ = std::fs::remove_dir(place); // Only works if it is empty.
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{create_dir_all, read_to_string, write};

    #[test]
    fn merging_keeps_both_sides() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("old"), dir.path().join("new"));
        create_dir_all(old.join("Project/Deep")).unwrap();
        create_dir_all(new.join("Project")).unwrap();
        write(old.join("Project/Deep/a.md"), "a").unwrap();
        write(old.join("same.md"), "old").unwrap();
        write(new.join("same.md"), "new").unwrap();
        assert!(merge(&old, &new).is_err());
        assert_eq!(read_to_string(new.join("Project/Deep/a.md")).unwrap(), "a");
        assert_eq!((read_to_string(new.join("same.md")).unwrap(), read_to_string(old.join("same.md")).unwrap()), ("new".into(), "old".into()));
        assert!(!old.join("Project").exists());
        std::fs::remove_file(new.join("same.md")).unwrap();
        merge(&old, &new).unwrap(); // The next start finishes it.
        assert!(!old.exists() && read_to_string(new.join("same.md")).unwrap() == "old");
    }

    #[test]
    fn copying_never_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        write(&a, "a").unwrap();
        copy(&a, dir.path(), &b).unwrap();
        write(&a, "changed").unwrap();
        assert!(copy(&a, dir.path(), &b).is_err());
        assert_eq!(read_to_string(&b).unwrap(), "a");
    }

    #[test]
    fn settings_move_together_or_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        let places = [dir.path().join("local"), dir.path().join("roaming")];
        for place in &places {
            create_dir_all(place.join("old.id")).unwrap();
        }
        write(places[1].join("old.id/db"), "meetings").unwrap();
        rename_all(&places, "old.id", "new.id").unwrap();
        assert_eq!(read_to_string(places[1].join("new.id/db")).unwrap(), "meetings");
        assert!(!places[0].join("old.id").exists());
        // Never over a database that is there already.
        create_dir_all(places[1].join("old.id")).unwrap();
        rename_all(&places, "old.id", "new.id").unwrap();
        assert_eq!(read_to_string(places[1].join("new.id/db")).unwrap(), "meetings");
    }

    #[tokio::test]
    async fn only_this_apps_transcripts_move() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join(OLD_TRANSCRIPTS), dir.path().join("Documents/zdr-note-taker/transcripts"));
        create_dir_all(old.join("Mine")).unwrap();
        create_dir_all(old.join("From another app")).unwrap();
        write(old.join("Mine/transcripts.json"), "{}").unwrap();
        let pool = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        for (id, folder) in [("a", old.join("Mine")), ("b", old.join("Deleted")), ("c", dir.path().join("Elsewhere"))] {
            sqlx::query("INSERT INTO meetings (id, title, created_at, updated_at, folder_path) VALUES (?, '', '', '', ?)")
                .bind(id).bind(folder.to_string_lossy().as_ref()).execute(&pool).await.unwrap();
        }
        move_transcripts(&pool, &[old.clone()], &new).await.unwrap();
        assert!(new.join("Mine/transcripts.json").exists() && old.join("From another app").exists() && !old.join("Mine").exists());
        let paths: Vec<String> = sqlx::query_scalar("SELECT folder_path FROM meetings ORDER BY id").fetch_all(&pool).await.unwrap();
        assert_eq!(paths[0], new.join("Mine").to_string_lossy());
        assert_eq!(paths[2], dir.path().join("Elsewhere").to_string_lossy());
    }
}
