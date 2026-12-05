//! Own self-update from a folder (local network share or local path), with no link to the original author.
//!
//! The folder holds what `scripts/publish-update.ps1` writes there:
//!   latest.json            { "version": "2.1.4", "file": "VisualDoC_2.1.4_x64-setup.exe", "notes": "..." }
//!   VisualDoC_<v>_x64-setup.exe
//!   VisualDoC_<v>_x64-setup.exe.sig   (minisign signature made with the private key in %USERPROFILE%\.visualdoc-keys)
//!
//! Where the folder is: `%APPDATA%\visualdoc\update-source.txt` (one line, e.g. `\\SERVER\visualdoc`) if it exists,
//! otherwise the path baked in at build time (`VISUALDOC_UPDATE_SOURCE`). otherwise `DEFAULT_SOURCE`. A missing folder only fails the check quietly.
//! An installer runs only when its signature verifies against `update-pubkey.txt`, compiled into the exe.
//! One check 20 s after start, then every 6 h, and on demand from Settings. Dev builds never install.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use tauri::{AppHandle, Manager};

use crate::AppState;
use crate::win32::taskbar::{self, TaskbarMode};
use crate::win32::window_manager;

const FIRST_CHECK: Duration = Duration::from_secs(20);
const EVERY: Duration = Duration::from_secs(6 * 3600);
/// The project's own Updates folder. Other PCs on the network put `\\<this PC>\<share>` in `update-source.txt`.
const DEFAULT_SOURCE: &str = r"F:\Work\Programs\VisualDoC\Updates";
const PUBKEY: &str = include_str!("../update-pubkey.txt");
static BUSY: AtomicBool = AtomicBool::new(false);

#[derive(Deserialize)]
struct Manifest {
    version: String,
    file: String,
}

fn source() -> Option<PathBuf> {
    let from_file = std::env::var_os("APPDATA")
        .map(|a| PathBuf::from(a).join("visualdoc").join("update-source.txt"))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| s.trim().trim_matches('"').to_string());
    let path = from_file
        .filter(|s| !s.is_empty())
        .or_else(|| option_env!("VISUALDOC_UPDATE_SOURCE").map(str::to_string))
        .unwrap_or_else(|| DEFAULT_SOURCE.to_string());
    let path = path.trim();
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// "2.1.10" > "2.1.9"; missing parts count as 0, a suffix like "-beta" is ignored.
fn newer(candidate: &str, current: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> {
        v.trim().trim_start_matches('v').split(['.', '-', '+']).take(3).map(|p| p.parse().unwrap_or(0)).collect()
    };
    let (a, b) = (parts(candidate), parts(current));
    (0..3).map(|i| (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0))).find(|(x, y)| x != y).is_some_and(|(x, y)| x > y)
}

/// Tauri's signer writes the key and signature files base64-wrapped around minisign text.
fn verify(data: &[u8], sig_file: &str) -> Result<(), String> {
    let unwrap = |s: &str| -> Result<String, String> {
        let bytes = STANDARD.decode(s.trim()).map_err(|e| format!("bad base64: {e}"))?;
        String::from_utf8(bytes).map_err(|e| e.to_string())
    };
    let key_text = unwrap(PUBKEY)?;
    let key_line = key_text.lines().find(|l| !l.starts_with("untrusted comment") && !l.trim().is_empty()).ok_or("empty public key")?;
    let key = minisign_verify::PublicKey::from_base64(key_line.trim()).map_err(|e| format!("public key: {e}"))?;
    let sig = minisign_verify::Signature::decode(&unwrap(sig_file)?).map_err(|e| format!("signature: {e}"))?;
    key.verify(data, &sig, false).map_err(|_| "signature does not match: the installer was not signed with your key".to_string())
}

pub fn start(app: AppHandle) {
    if cfg!(debug_assertions) || source().is_none() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK).await;
        loop {
            if let Err(err) = check(&app).await {
                crate::win32::exit_log(&format!("update check failed: {err}"));
            }
            tokio::time::sleep(EVERY).await;
        }
    });
}

/// `None`: up to date (or no update folder configured). `Some(version)`: that version is being installed.
pub async fn check(app: &AppHandle) -> Result<Option<String>, String> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("an update check is already running".into());
    }
    let current = app.package_info().version.to_string();
    let result = tauri::async_runtime::spawn_blocking(move || prepare(&current)).await.map_err(|e| e.to_string()).and_then(|r| r);
    let (version, installer) = match result {
        Ok(Some(found)) if !cfg!(debug_assertions) => found,
        other => {
            BUSY.store(false, Ordering::SeqCst);
            return other.map(|f| f.map(|(v, _)| v));
        }
    };
    crate::win32::exit_log(&format!("update: installing {version}"));
    if let Err(err) = install(app, &installer) {
        crate::win32::exit_log(&format!("update install failed: {err}"));
        BUSY.store(false, Ordering::SeqCst);
        return Err(err);
    }
    Ok(Some(version))
}

/// Reads the manifest, copies a newer installer to %TEMP% and verifies it there (so the share cannot swap it after).
fn prepare(current: &str) -> Result<Option<(String, PathBuf)>, String> {
    let Some(dir) = source() else { return Ok(None) };
    let text = std::fs::read_to_string(dir.join("latest.json")).map_err(|e| format!("cannot read {}: {e}", dir.join("latest.json").display()))?;
    let manifest: Manifest = serde_json::from_str(&text).map_err(|e| format!("latest.json: {e}"))?;
    if !newer(&manifest.version, current) {
        return Ok(None);
    }
    let name = Path::new(&manifest.file).file_name().ok_or("latest.json: bad file name")?;
    let data = std::fs::read(dir.join(name)).map_err(|e| format!("cannot read installer: {e}"))?;
    let sig = std::fs::read_to_string(dir.join(format!("{}.sig", name.to_string_lossy()))).map_err(|e| format!("cannot read signature: {e}"))?;
    verify(&data, &sig)?;
    let local = std::env::temp_dir().join(name);
    std::fs::write(&local, &data).map_err(|e| format!("cannot write {}: {e}", local.display()))?;
    Ok(Some((manifest.version, local)))
}

fn install(app: &AppHandle, installer: &Path) -> Result<(), String> {
    taskbar::restore_for_exit();
    // NSIS (Tauri template): /P passive with progress, /R relaunch VisualDoC afterwards, /UPDATE keep shortcuts.
    match std::process::Command::new(installer).args(["/P", "/R", "/UPDATE"]).spawn() {
        Ok(_) => {
            app.exit(0);
            Ok(())
        }
        Err(err) => {
            taskbar::cancel_quit();
            let mode = app.state::<AppState>().settings.read().taskbar_mode.clone();
            taskbar::apply(TaskbarMode::parse(&mode));
            window_manager::layout_windows(app);
            Err(format!("could not start the installer: {err}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::newer;

    #[test]
    fn version_order() {
        assert!(newer("2.1.4", "2.1.3"));
        assert!(newer("2.1.10", "2.1.9"));
        assert!(newer("3.0", "2.9.9"));
        assert!(!newer("2.1.3", "2.1.3"));
        assert!(!newer("2.1.2", "2.1.3"));
    }
}
