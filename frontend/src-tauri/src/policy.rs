//! Settings an administrator can fix for every user of a computer.
//!
//! Without a policy nothing changes, so the same app serves one person and an organization.
//! Windows: HKLM\SOFTWARE\Policies\ZDR Note Taker (Group Policy or Intune).
//! macOS: a managed profile for com.local.zdr-note-taker, or policy.json in
//! /Library/Application Support/ZDR Note Taker. Linux: /etc/zdr-note-taker/policy.json.
//! Only an administrator can write there. A policy the app cannot read or does not understand
//! turns recording, dictation, import, AI and export off, rather than being ignored.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all(deserialize = "PascalCase"))]
pub struct Policy {
    pub disable_recording: bool,
    pub disable_system_audio: bool,
    pub disable_dictation: bool,
    pub disable_dictation_history: bool,
    #[serde(rename(deserialize = "DisableAI"))]
    pub disable_ai: bool,
    pub disable_import: bool,
    /// Markdown notes, recaps and meeting records.
    pub disable_export: bool,
    pub disable_downloads: bool,
    pub disable_update_check: bool,
    pub require_name_removal: bool,
    pub require_acknowledgment: bool,
    /// Shown before each recording.
    pub acknowledgment_text: String,
    pub require_system_key_store: bool,
    pub notes_folder: String,
    pub block_synced_folders: bool,
    /// Meetings are deleted after this many days. Users can choose fewer. 0 means no limit.
    pub retention_days: u32,
    /// Nobody can delete a meeting, and automatic deletion stops. For a legal hold.
    pub prevent_deletion: bool,
    /// Written in notes, recaps and records, such as "Internal".
    pub classification_label: String,
    pub system_audit_log: bool,
    /// An older version does not record.
    pub minimum_version: String,
}

#[derive(Debug, Clone, Default)]
struct Loaded {
    policy: Policy,
    problem: Option<String>,
    managed: bool,
}

static LOADED: OnceLock<Loaded> = OnceLock::new();
static ACKNOWLEDGED: AtomicBool = AtomicBool::new(false);

fn loaded() -> &'static Loaded {
    LOADED.get_or_init(|| {
        if cfg!(test) {
            return Loaded::default();
        }
        understand(source::read())
    })
}

/// Read once. A change applies the next time the app starts.
pub fn get() -> &'static Policy {
    &loaded().policy
}

fn understand(found: Result<Option<Map<String, Value>>, String>) -> Loaded {
    let result = match found {
        Ok(None) => return Loaded::default(),
        Ok(Some(map)) => parse(map),
        Err(e) => Err(e),
    };
    match result {
        Ok(policy) => Loaded { policy, problem: None, managed: true },
        Err(e) => Loaded {
            // The safe side of every switch.
            policy: Policy {
                disable_recording: true,
                disable_system_audio: true,
                disable_dictation: true,
                disable_dictation_history: true,
                disable_ai: true,
                disable_import: true,
                disable_export: true,
                disable_downloads: true,
                disable_update_check: true,
                require_name_removal: true,
                prevent_deletion: true,
                ..Policy::default()
            },
            problem: Some(e),
            managed: true,
        },
    }
}

fn parse(mut map: Map<String, Value>) -> Result<Policy, String> {
    for (name, value) in map.iter_mut() {
        // The registry has no true and false, only 1 and 0.
        let switch = ["Disable", "Require", "Block", "Prevent", "SystemAudit"].iter().any(|start| name.starts_with(start));
        if switch {
            match value.as_u64() {
                Some(0) => *value = false.into(),
                Some(1) => *value = true.into(),
                _ => {}
            }
        }
    }
    let policy: Policy = serde_json::from_value(Value::Object(map)).map_err(|e| e.to_string())?;
    if !policy.minimum_version.is_empty() && version(&policy.minimum_version).is_none() {
        return Err("MinimumVersion must look like 0.15.0".into());
    }
    if !policy.notes_folder.is_empty() && !expand(&policy.notes_folder).is_absolute() {
        return Err("NotesFolder must be a full path".into());
    }
    Ok(policy)
}

/// "%USERPROFILE%\Notes" on Windows and "~/Notes" everywhere.
pub fn expand(path: &str) -> std::path::PathBuf {
    let home = dirs::home_dir().unwrap_or_default();
    for start in ["~/", "~\\", "%USERPROFILE%\\", "%USERPROFILE%/"] {
        if let Some(rest) = path.strip_prefix(start) {
            return home.join(rest);
        }
    }
    path.into()
}

pub fn version(text: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = text.trim().trim_start_matches('v').split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    parts.try_into().ok()
}

fn blocked(policy: &Policy, problem: &Option<String>, off: bool, what: &str) -> Result<(), String> {
    if let Some(problem) = problem.as_ref().filter(|_| off) {
        return Err(format!("{what} is off because your organization's policy could not be read. Ask IT to check it. ({problem})"));
    }
    if off {
        return Err(format!("{what} is turned off by your organization."));
    }
    let _ = policy;
    Ok(())
}

fn check(off: impl Fn(&Policy) -> bool, what: &str) -> Result<(), String> {
    let loaded = loaded();
    blocked(&loaded.policy, &loaded.problem, off(&loaded.policy), what)
}

pub fn problem() -> Option<&'static str> {
    loaded().problem.as_deref()
}

pub fn allow_ai() -> Result<(), String> {
    check(|p| p.disable_ai, "AI")
}
pub fn allow_import() -> Result<(), String> {
    check(|p| p.disable_import, "Import").and_then(|_| supported())
}
pub fn allow_dictation() -> Result<(), String> {
    check(|p| p.disable_dictation, "Dictation").and_then(|_| supported())
}
pub fn allow_dictation_history() -> Result<(), String> {
    check(|p| p.disable_dictation_history, "Keeping dictations")
}
pub fn allow_export() -> Result<(), String> {
    check(|p| p.disable_export, "Export")
}
pub fn allow_downloads() -> Result<(), String> {
    check(|p| p.disable_downloads, "Downloading")
}
pub fn allow_update_check() -> Result<(), String> {
    check(|p| p.disable_update_check, "Checking for updates")
}
pub fn allow_deletion() -> Result<(), String> {
    check(|p| p.prevent_deletion, "Deleting")
}

fn supported() -> Result<(), String> {
    let least = &get().minimum_version;
    if !least.is_empty() && version(env!("CARGO_PKG_VERSION")) < version(least) {
        return Err(format!("Your organization requires version {least} or later. Update the app first."));
    }
    Ok(())
}

/// Call at the start of every recording.
pub fn before_recording() -> Result<(), String> {
    check(|p| p.disable_recording, "Recording")?;
    supported()?;
    // Used up here, so the next recording asks again.
    if !ACKNOWLEDGED.swap(false, Ordering::SeqCst) && get().require_acknowledgment {
        return Err("Confirm the recording notice first.".into());
    }
    Ok(())
}

#[tauri::command]
pub fn acknowledge_recording() {
    ACKNOWLEDGED.store(true, Ordering::SeqCst);
}

#[derive(Serialize)]
pub struct View {
    managed: bool,
    problem: Option<String>,
    #[serde(flatten)]
    policy: Policy,
}

#[tauri::command]
pub fn get_policy() -> View {
    let loaded = loaded();
    View { managed: loaded.managed, problem: loaded.problem.clone(), policy: loaded.policy.clone() }
}

#[cfg(windows)]
mod source {
    use super::*;
    use winreg::enums::{RegType, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY};

    pub fn read() -> Result<Option<Map<String, Value>>, String> {
        let root = winreg::RegKey::predef(HKEY_LOCAL_MACHINE);
        let key = match root.open_subkey_with_flags(r"SOFTWARE\Policies\ZDR Note Taker", KEY_READ | KEY_WOW64_64KEY) {
            Ok(key) => key,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        let mut map = Map::new();
        for entry in key.enum_values() {
            let (name, value) = entry.map_err(|e| e.to_string())?;
            if name.is_empty() {
                continue; // "(Default)"
            }
            let value = match value.vtype {
                RegType::REG_DWORD => Value::from(key.get_value::<u32, _>(&name).map_err(|e| e.to_string())?),
                RegType::REG_SZ | RegType::REG_EXPAND_SZ => Value::from(key.get_value::<String, _>(&name).map_err(|e| e.to_string())?),
                _ => return Err(format!("{name} has a type the app does not know")),
            };
            map.insert(name, value);
        }
        Ok((!map.is_empty()).then_some(map))
    }
}

#[cfg(unix)]
mod source {
    use super::*;
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;

    /// A policy a user could write is not a policy.
    pub(super) fn json(path: &Path, owner: u32) -> Result<Option<Map<String, Value>>, String> {
        let name = path.display();
        for place in [Some(path), path.parent()].into_iter().flatten() {
            match std::fs::metadata(place) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(format!("{name}: {e}")),
                Ok(meta) if meta.uid() != owner || meta.mode() & 0o022 != 0 => {
                    return Err(format!("{name} and its folder must belong to root, and nobody else may change them"));
                }
                Ok(_) => {}
            }
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("{name}: {e}"))?;
        serde_json::from_str(&text).map(Some).map_err(|e| format!("{name}: {e}"))
    }

    #[cfg(target_os = "linux")]
    pub fn read() -> Result<Option<Map<String, Value>>, String> {
        json(Path::new("/etc/zdr-note-taker/policy.json"), 0)
    }

    #[cfg(target_os = "macos")]
    pub fn read() -> Result<Option<Map<String, Value>>, String> {
        let managed = Path::new("/Library/Managed Preferences");
        let file = "com.local.zdr-note-taker.plist";
        let user = dirs::home_dir().and_then(|h| h.file_name().map(|n| managed.join(n).join(file)));
        let mut map = Map::new();
        for path in [Some(managed.join(file)), user].into_iter().flatten().filter(|p| p.exists()) {
            let found: Map<String, Value> = plist::from_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            // macOS adds its own notes to a profile.
            map.extend(found.into_iter().filter(|(name, _)| !name.starts_with("Payload") && !name.starts_with("PFC_")));
        }
        if !map.is_empty() {
            return Ok(Some(map));
        }
        json(Path::new("/Library/Application Support/ZDR Note Taker/policy.json"), 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(text: &str) -> Map<String, Value> {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn a_policy_is_read_from_json_and_from_the_registry() {
        let policy = parse(map(r#"{"DisableAI": 1, "DisableDictation": true, "RetentionDays": 30, "BlockSyncedFolders": 0}"#)).unwrap();
        assert!(policy.disable_ai && policy.disable_dictation && !policy.block_synced_folders);
        assert_eq!(policy.retention_days, 30);
    }

    #[test]
    fn a_policy_with_a_mistake_turns_things_off() {
        for text in [r#"{"DisableAl": 1}"#, r#"{"RetentionDays": "soon"}"#, r#"{"DisableAI": 2}"#, r#"{"NotesFolder": "Notes"}"#, r#"{"MinimumVersion": "new"}"#] {
            let loaded = understand(Ok(Some(map(text))));
            assert!(loaded.problem.is_some() && loaded.policy.disable_recording && loaded.policy.prevent_deletion, "{text}");
            assert!(blocked(&loaded.policy, &loaded.problem, true, "Recording").unwrap_err().contains("could not be read"));
        }
        assert!(understand(Err("no access".into())).policy.disable_export);
        assert_eq!(understand(Ok(None)).policy, Policy::default());
    }

    #[test]
    fn the_files_for_administrators_match_the_app() {
        assert!(parse(map(include_str!("../../../packaging/policy/policy.json"))).is_ok());
        let admx = include_str!("../../../packaging/policy/zdr-note-taker.admx");
        let adml = include_str!("../../../packaging/policy/en-US/zdr-note-taker.adml");
        let guide = include_str!("../../../docs/ADMIN.md");
        let mut names = Vec::new();
        for (i, part) in admx.split("valueName=\"").enumerate().skip(1) {
            let name = part.split('"').next().unwrap();
            let before = admx.split("valueName=\"").nth(i - 1).unwrap();
            let value = if before.ends_with("Box\" ") && name == "RetentionDays" {
                Value::from(1)
            } else if before.ends_with("Box\" ") {
                Value::from(match name { "MinimumVersion" => "0.15.0", _ => "~/Notes" })
            } else {
                Value::from(1)
            };
            parse(Map::from_iter([(name.to_string(), value)])).unwrap();
            assert!(adml.contains(&format!("id=\"{name}\"")) && guide.contains(&format!("| `{name}` |")), "{name}");
            names.push(name);
        }
        names.sort();
        names.dedup();
        let all = serde_json::to_value(Policy::default()).unwrap().as_object().unwrap().len();
        assert_eq!(names.len(), all);
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(version("0.9.0") < version("v0.15.0") && version("1.2").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_policy_file_others_can_change_is_refused() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("policy.json");
        let me = std::fs::metadata(dir.path()).unwrap().uid();
        assert!(source::json(&path, me).unwrap().is_none());
        std::fs::write(&path, r#"{"DisableAI": true}"#).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(source::json(&path, me).unwrap().is_some());
        assert!(source::json(&path, me + 1).is_err());
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666)).unwrap();
        assert!(source::json(&path, me).is_err());
    }
}
