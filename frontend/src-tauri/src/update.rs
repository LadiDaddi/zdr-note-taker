//! Asks GitHub for the newest version, only when the user clicks the button.
//! Nothing is downloaded or installed.

use serde::Serialize;

const LATEST: &str = "https://api.github.com/repos/LadiDaddi/zdr-note-taker/releases/latest";
const PAGE: &str = "https://github.com/LadiDaddi/zdr-note-taker/releases/latest";

#[derive(Serialize)]
pub struct Update {
    current: &'static str,
    latest: String,
    newer: bool,
    url: &'static str,
}

#[tauri::command]
pub async fn check_for_update(app: tauri::AppHandle) -> Result<Update, String> {
    crate::policy::allow_update_check()?;
    let failed = |e: reqwest::Error| format!("GitHub could not be reached: {}", e.without_url());
    let client = reqwest::Client::builder()
        .https_only(true)
        .timeout(std::time::Duration::from_secs(20))
        .user_agent("zdr-note-taker")
        .build()
        .map_err(failed)?;
    let reply = client.get(LATEST).send().await.and_then(|r| r.error_for_status()).map_err(failed)?.bytes().await.map_err(failed)?;
    let reply: serde_json::Value = serde_json::from_slice(&reply).map_err(|_| "GitHub's answer was not understood.")?;
    let latest = reply["tag_name"].as_str().unwrap_or_default().trim_start_matches('v').to_string();
    let current = env!("CARGO_PKG_VERSION");
    let newest = crate::policy::version(&latest).ok_or("GitHub's answer was not understood.")?;
    let newer = crate::policy::version(current) < Some(newest);
    crate::audit::note(&app, "update_checked", "").await;
    Ok(Update { current, latest, newer, url: PAGE })
}
