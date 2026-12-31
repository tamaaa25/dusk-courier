//! GitHub Releases updater: non-blocking update check, guided download with progress,
//! portable binary self-replacement and browser fallback for managed installs
//! (Flatpak, RPM in /usr/bin, read-only directories).

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use semver::Version;
use serde_json::Value;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_URL: &str = "https://github.com/tamaaa25/dusk-courier/releases/latest";
pub const LATEST_API_URL: &str =
    "https://api.github.com/repos/tamaaa25/dusk-courier/releases/latest";
const USER_AGENT: &str = concat!("DuskCourier/", env!("CARGO_PKG_VERSION"));
const UPDATE_PART_PREFIX: &str = ".dusk-courier-update-";
const OLD_BINARY_PREFIX: &str = ".dusk-courier-old-";
const PROBE_PREFIX: &str = ".dusk-courier-probe-";
const MAX_UPDATE_BYTES: u64 = 180 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Linux,
    Other,
}

pub fn host_platform() -> Platform {
    if cfg!(target_os = "windows") {
        Platform::Windows
    } else if cfg!(target_os = "linux") {
        Platform::Linux
    } else {
        Platform::Other
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct ReleaseInfo {
    pub version: Version,
    pub tag: String,
    pub title: String,
    pub notes: String,
    pub html_url: String,
    /// Downloadable artifact matching this OS/architecture, when one exists.
    pub asset: Option<ReleaseAsset>,
}

// ---------------------------------------------------------------------------
// Pure helpers: version comparison, asset selection, changelog cleanup
// ---------------------------------------------------------------------------

pub fn current_version() -> Version {
    Version::parse(CURRENT_VERSION).unwrap_or_else(|_| Version::new(0, 0, 0))
}

pub fn is_newer(current: &Version, latest: &Version) -> bool {
    latest > current
}

/// Parses tags such as `v0.2.0`, `0.2.0` or `release-0.2.1` leniently.
pub fn parse_tag_version(tag: &str) -> Option<Version> {
    let trimmed = tag.trim();
    let trimmed = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    if let Ok(v) = Version::parse(trimmed) {
        return Some(v);
    }
    // Fall back to the first semver-looking token inside the tag.
    let start = trimmed.find(|c: char| c.is_ascii_digit())?;
    let candidate: String = trimmed[start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '+')
        .collect();
    Version::parse(&candidate).ok()
}

fn asset_is_linux_binary(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let packaged = n.ends_with(".tar.gz")
        || n.ends_with(".tgz")
        || n.ends_with(".zip")
        || n.ends_with(".rpm")
        || n.ends_with(".deb")
        || n.ends_with(".flatpak")
        || n.ends_with(".appimage")
        || n.ends_with(".sha256")
        || n.ends_with(".sha256sum")
        || n.ends_with(".txt")
        || n.ends_with(".sig")
        || n.ends_with(".asc");
    !packaged && n.contains("linux") && !n.contains("windows")
}

/// Picks the best release asset for auto-update on the given platform.
pub fn select_asset(assets: &[ReleaseAsset], platform: Platform) -> Option<&ReleaseAsset> {
    match platform {
        Platform::Windows => assets
            .iter()
            .find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with(".exe")
                    && (n.contains("windows") || n.contains("win"))
                    && n.contains("x86_64")
            })
            .or_else(|| assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))),
        Platform::Linux => assets
            .iter()
            .find(|a| {
                let n = a.name.to_ascii_lowercase();
                asset_is_linux_binary(&n) && n.contains("x86_64")
            })
            .or_else(|| {
                assets
                    .iter()
                    .find(|a| asset_is_linux_binary(&a.name.to_ascii_lowercase()))
            }),
        Platform::Other => None,
    }
}

/// Converts release-note markdown into tidy plain text for the in-game popup.
pub fn clean_changelog(raw: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut in_comment = false;
    for raw_line in raw.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        let mut line = raw_line.trim().to_string();
        if in_comment {
            if let Some(end) = line.find("-->") {
                line = line[end + 3..].trim().to_string();
                in_comment = false;
            } else {
                continue;
            }
        }
        while let Some(start) = line.find("<!--") {
            if let Some(end_rel) = line[start + 4..].find("-->") {
                let end = start + 4 + end_rel + 3;
                line = format!("{}{}", &line[..start], &line[end..]).trim().to_string();
            } else {
                line = line[..start].trim().to_string();
                in_comment = true;
                break;
            }
        }
        if in_comment && line.is_empty() {
            continue;
        }
        if line.is_empty() {
            if !lines.last().map(|l| l.is_empty()).unwrap_or(true) {
                lines.push(String::new());
            }
            continue;
        }
        // Strip markdown heading marks; uppercase the heading for display type.
        let heading = line.starts_with('#');
        let mut text = line.trim_start_matches('#').trim().to_string();
        if heading {
            text = text.to_ascii_uppercase();
        }
        // Bullet lists become a simple dot bullet that reads well in plain text.
        if let Some(rest) = text.strip_prefix("- ").or_else(|| text.strip_prefix("* ")) {
            text = format!("- {}", rest.trim());
        }
        // Remove inline emphasis/code markers.
        for marker in ["**", "__", "`"] {
            text = text.replace(marker, "");
        }
        if let Some(rest) = text.strip_prefix('>') {
            text = rest.trim().to_string();
        }
        lines.push(text);
    }
    while lines.last().map(|l| l.is_empty()).unwrap_or(false) {
        lines.pop();
    }
    let joined = lines.join("\n");
    truncate_chars(&joined, 1400)
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(3)).collect();
    out = out.trim_end().to_string();
    out.push_str("...");
    out
}

pub fn parse_latest_release(body: &str, platform: Platform) -> Result<ReleaseInfo, String> {
    let value: Value =
        serde_json::from_str(body).map_err(|_| "respons rilis dari GitHub tidak dapat dibaca".to_string())?;
    if value.get("draft").and_then(Value::as_bool).unwrap_or(false) {
        return Err("rilis terbaru masih berupa draf".to_string());
    }
    if value.get("prerelease").and_then(Value::as_bool).unwrap_or(false) {
        return Err("rilis terbaru masih berstatus pratinjau".to_string());
    }
    let tag = value
        .get("tag_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "rilis tidak memiliki tag versi".to_string())?
        .to_string();
    let version = parse_tag_version(&tag)
        .ok_or_else(|| format!("tag rilis '{tag}' bukan versi semver yang valid"))?;
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("Dusk Courier {tag}"));
    let notes = clean_changelog(value.get("body").and_then(Value::as_str).unwrap_or(""));
    let html_url = value
        .get("html_url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| s.starts_with("http"))
        .unwrap_or(RELEASES_URL)
        .to_string();

    let mut assets = Vec::new();
    if let Some(arr) = value.get("assets").and_then(Value::as_array) {
        for item in arr {
            let (Some(asset_name), Some(url)) = (
                item.get("name").and_then(Value::as_str),
                item.get("browser_download_url").and_then(Value::as_str),
            ) else {
                continue;
            };
            if asset_name.trim().is_empty() || !url.starts_with("https://") {
                continue;
            }
            assets.push(ReleaseAsset {
                name: asset_name.trim().to_string(),
                url: url.to_string(),
                size: item.get("size").and_then(Value::as_u64).unwrap_or(0),
            });
        }
    }
    let asset = select_asset(&assets, platform).cloned();

    Ok(ReleaseInfo {
        version,
        tag,
        title: name,
        notes,
        html_url,
        asset,
    })
}

// ---------------------------------------------------------------------------
// Network helpers (run only on worker threads)
// ---------------------------------------------------------------------------

#[allow(deprecated)]
fn build_agent(timeout: Duration) -> ureq::Agent {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(provider)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .user_agent(USER_AGENT)
        .timeout_global(Some(timeout))
        .build()
        .new_agent()
}

fn describe_fetch_error(err: &ureq::Error) -> String {
    match err {
        ureq::Error::StatusCode(404) => "belum ada rilis yang diterbitkan di GitHub (404)".to_string(),
        ureq::Error::StatusCode(code) => format!("GitHub mengembalikan status HTTP {code}"),
        ureq::Error::Timeout(_) => "waktu koneksi habis".to_string(),
        ureq::Error::HostNotFound => "server GitHub tidak ditemukan".to_string(),
        ureq::Error::ConnectionFailed | ureq::Error::Io(_) => {
            "tidak dapat terhubung ke GitHub; periksa koneksi internet".to_string()
        }
        ureq::Error::TooManyRedirects => "terlalu banyak pengalihan dari server".to_string(),
        other => truncate_chars(&format!("kesalahan jaringan: {other}"), 160),
    }
}

fn fetch_latest(platform: Platform) -> Result<ReleaseInfo, String> {
    let agent = build_agent(Duration::from_secs(12));
    let mut resp = agent
        .get(LATEST_API_URL)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(|e| describe_fetch_error(&e))?;
    let body = resp
        .body_mut()
        .with_config()
        .limit(512 * 1024)
        .read_to_string()
        .map_err(|e| describe_fetch_error(&e))?;
    parse_latest_release(&body, platform)
}

// ---------------------------------------------------------------------------
// Install location detection and browser fallback
// ---------------------------------------------------------------------------

/// Returns true when the executable lives in a system-managed, read-only location.
pub fn path_is_managed(path: &Path, platform: Platform) -> bool {
    let raw = path.to_string_lossy();
    match platform {
        Platform::Windows => {
            let lower = raw.replace('/', "\\").to_ascii_lowercase();
            let lower = lower.strip_prefix(r"\\?\").unwrap_or(&lower);
            [
                r"c:\program files",
                r"c:\program files (x86)",
                r"c:\windows",
                r"c:\programdata",
                r"c:\system32",
            ]
            .iter()
            .any(|prefix| lower.starts_with(prefix))
        }
        Platform::Linux => {
            let lower = raw.to_ascii_lowercase();
            [
                "/usr/",
                "/opt/",
                "/app/",
                "/snap/",
                "/nix/store/",
                "/var/lib/flatpak/",
                "/var/lib/snapd/",
                "/lib/",
                "/bin/",
                "/sbin/",
            ]
            .iter()
            .any(|prefix| lower.starts_with(prefix))
        }
        Platform::Other => raw.starts_with("/usr/") || raw.starts_with("/opt/") || raw.starts_with("/Applications/"),
    }
}

pub fn is_sandboxed() -> bool {
    std::env::var_os("FLATPAK_ID").is_some()
        || std::env::var_os("SNAP").is_some()
        || Path::new("/.flatpak-info").exists()
        || std::env::var_os("DUSK_COURIER_FORCE_BROWSER_UPDATE").is_some()
}

/// True if the running binary can replace itself in place.
pub fn can_self_update(exe: &Path) -> bool {
    if is_sandboxed() || path_is_managed(exe, host_platform()) {
        return false;
    }
    let Some(dir) = exe.parent() else {
        return false;
    };
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let probe = dir.join(format!("{PROBE_PREFIX}{}-{stamp}", std::process::id()));
    match OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(file) => {
            drop(file);
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Opens a URL in the user's default browser. Returns false if the launcher is missing.
pub fn open_url(url: &str) -> bool {
    let result = if cfg!(target_os = "windows") {
        Command::new("rundll32.exe")
            .arg("url.dll,FileProtocolHandler")
            .arg(url)
            .spawn()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg(url).spawn()
    } else {
        Command::new("xdg-open").arg(url).spawn()
    };
    result.is_ok()
}

fn current_exe_path() -> Option<PathBuf> {
    std::env::current_exe().ok().map(|p| fs::canonicalize(&p).unwrap_or(p))
}

/// Removes leftover `.part` / `.old` files from previous update attempts.
pub fn cleanup_stale_updates() {
    let Some(exe) = current_exe_path() else {
        return;
    };
    let Some(dir) = exe.parent() else {
        return;
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(UPDATE_PART_PREFIX) || name.starts_with(OLD_BINARY_PREFIX) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

// ---------------------------------------------------------------------------
// Worker: download into the executable directory and swap the binary
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UpdateErrorKind {
    Network,
    ReadOnly,
    Cancelled,
    Io,
}

#[derive(Debug)]
struct UpdateError {
    kind: UpdateErrorKind,
    message: String,
}

impl UpdateError {
    fn network(message: impl Into<String>) -> Self {
        Self {
            kind: UpdateErrorKind::Network,
            message: message.into(),
        }
    }

    fn cancelled() -> Self {
        Self {
            kind: UpdateErrorKind::Cancelled,
            message: "Pembaruan dibatalkan.".to_string(),
        }
    }

    fn io(err: std::io::Error) -> Self {
        let read_only = err.kind() == std::io::ErrorKind::PermissionDenied
            || err.raw_os_error() == Some(30); // EROFS
        Self {
            kind: if read_only {
                UpdateErrorKind::ReadOnly
            } else {
                UpdateErrorKind::Io
            },
            message: if read_only {
                "direktori aplikasi tidak dapat ditulis".to_string()
            } else {
                format!("gagal menulis berkas pembaruan: {err}")
            },
        }
    }
}

enum DownloadResult {
    Installed { exe_path: PathBuf },
}

enum UpdateEvent {
    Check(Result<Option<ReleaseInfo>, String>),
    Progress { received: u64, total: Option<u64> },
    Installing,
    Finished(Result<DownloadResult, UpdateError>),
}

fn download_and_swap(
    tx: &Sender<UpdateEvent>,
    asset: &ReleaseAsset,
    exe: &Path,
    cancel: &AtomicBool,
) -> Result<DownloadResult, UpdateError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(UpdateError::cancelled());
    }
    let dir = exe
        .parent()
        .ok_or_else(|| UpdateError::network("lokasi berkas aplikasi tidak diketahui"))?;
    let part = dir.join(format!("{UPDATE_PART_PREFIX}{}.part", std::process::id()));

    let outcome = (|| -> Result<DownloadResult, UpdateError> {
        let agent = build_agent(Duration::from_secs(900));
        let mut resp = agent
            .get(&asset.url)
            .header("Accept", "application/octet-stream")
            .call()
            .map_err(|e| UpdateError::network(describe_fetch_error(&e)))?;

        let header_len = resp.body().content_length();
        let expected = if asset.size > 0 {
            Some(asset.size)
        } else {
            header_len
        };
        if let Some(total) = expected {
            if total > MAX_UPDATE_BYTES {
                return Err(UpdateError::network("berkas pembaruan melebihi batas ukuran aman"));
            }
        }

        let mut reader = resp.body_mut().as_reader();
        let mut file = File::create(&part).map_err(UpdateError::io)?;
        let mut buf = vec![0u8; 64 * 1024];
        let mut received = 0u64;
        let mut last_sent = Instant::now();
        let _ = tx.send(UpdateEvent::Progress {
            received: 0,
            total: expected,
        });

        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(UpdateError::cancelled());
            }
            let n = match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(err) => return Err(UpdateError::network(format!("unduhan terputus: {err}"))),
            };
            received += n as u64;
            if received > MAX_UPDATE_BYTES {
                return Err(UpdateError::network("berkas pembaruan melebihi batas ukuran aman"));
            }
            file.write_all(&buf[..n]).map_err(UpdateError::io)?;
            if last_sent.elapsed() >= Duration::from_millis(80) {
                let _ = tx.send(UpdateEvent::Progress {
                    received,
                    total: expected,
                });
                last_sent = Instant::now();
            }
        }
        file.flush().map_err(UpdateError::io)?;
        drop(file);
        let _ = tx.send(UpdateEvent::Progress {
            received,
            total: expected,
        });

        if cancel.load(Ordering::Relaxed) {
            return Err(UpdateError::cancelled());
        }
        if let Some(total) = expected {
            if received != total {
                return Err(UpdateError::network(format!(
                    "unduhan tidak lengkap ({received} dari {total} bait)"
                )));
            }
        }
        if received < 1024 {
            return Err(UpdateError::network("berkas pembaruan tidak valid (terlalu kecil)"));
        }

        // Reject HTML error pages or truncated payloads by checking the binary header.
        let mut magic = [0u8; 4];
        File::open(&part)
            .and_then(|mut f| f.read_exact(&mut magic).map(|_| f))
            .map_err(|_| UpdateError::network("berkas pembaruan tidak dapat dibaca ulang"))?;
        let valid_binary = match host_platform() {
            Platform::Windows => &magic[..2] == b"MZ",
            Platform::Linux => &magic[..4] == b"\x7fELF",
            Platform::Other => true,
        };
        if !valid_binary {
            return Err(UpdateError::network(
                "berkas yang diunduh bukan aplikasi yang valid untuk sistem ini",
            ));
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&part, fs::Permissions::from_mode(0o755)).map_err(UpdateError::io)?;
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(UpdateError::cancelled());
        }
        let _ = tx.send(UpdateEvent::Installing);
        install_binary(&part, exe)?;
        Ok(DownloadResult::Installed {
            exe_path: exe.to_path_buf(),
        })
    })();

    if outcome.is_err() {
        let _ = fs::remove_file(&part);
    }
    outcome
}

#[cfg(unix)]
fn install_binary(part: &Path, exe: &Path) -> Result<(), UpdateError> {
    // Atomic replace on the same filesystem; the running image stays mapped until exit.
    fs::rename(part, exe).map_err(UpdateError::io)
}

#[cfg(windows)]
fn install_binary(part: &Path, exe: &Path) -> Result<(), UpdateError> {
    let old = exe.with_file_name(format!("{OLD_BINARY_PREFIX}{}.exe", std::process::id()));
    let _ = fs::remove_file(&old);
    let had_existing = exe.exists();
    if had_existing {
        fs::rename(exe, &old).map_err(UpdateError::io)?;
    }
    if let Err(err) = fs::rename(part, exe) {
        if had_existing {
            let _ = fs::rename(&old, exe);
        }
        return Err(UpdateError::io(err));
    }
    // The old image is still executing; it gets deleted on next launch if locked.
    let _ = fs::remove_file(&old);
    Ok(())
}

// ---------------------------------------------------------------------------
// UI-facing state machine
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckState {
    Idle,
    Checking,
    UpToDate,
    Available,
    Error(String),
}

#[derive(Clone, Debug)]
pub enum UpdatePhase {
    Available {
        info: ReleaseInfo,
        note: Option<String>,
    },
    Downloading {
        info: ReleaseInfo,
        received: u64,
        total: Option<u64>,
    },
    Installing {
        info: ReleaseInfo,
    },
    ReadyToRelaunch {
        info: ReleaseInfo,
    },
    NeedsBrowser {
        info: ReleaseInfo,
        message: String,
    },
    Failed {
        info: ReleaseInfo,
        message: String,
    },
}

impl UpdatePhase {
    pub fn info(&self) -> &ReleaseInfo {
        match self {
            UpdatePhase::Available { info, .. }
            | UpdatePhase::Downloading { info, .. }
            | UpdatePhase::Installing { info }
            | UpdatePhase::ReadyToRelaunch { info }
            | UpdatePhase::NeedsBrowser { info, .. }
            | UpdatePhase::Failed { info, .. } => info,
        }
    }
}

pub struct Updater {
    tx: Sender<UpdateEvent>,
    rx: Receiver<UpdateEvent>,
    cancel: Arc<AtomicBool>,
    pub check_state: CheckState,
    pub phase: Option<UpdatePhase>,
    pub available: Option<ReleaseInfo>,
    /// Short one-line status for the menu (result of a manual check).
    pub status_note: Option<String>,
    manual_check: bool,
    relaunch_path: Option<PathBuf>,
    auto_check_started: bool,
}

impl Default for Updater {
    fn default() -> Self {
        Self::new()
    }
}

impl Updater {
    pub fn new() -> Self {
        cleanup_stale_updates();
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            cancel: Arc::new(AtomicBool::new(false)),
            check_state: CheckState::Idle,
            phase: None,
            available: None,
            status_note: None,
            manual_check: false,
            relaunch_path: None,
            auto_check_started: false,
        }
    }

    /// Launches the silent startup check exactly once.
    pub fn maybe_auto_check(&mut self) {
        if !self.auto_check_started {
            self.auto_check_started = true;
            self.start_check(false);
        }
    }

    pub fn is_available(&self) -> bool {
        matches!(self.check_state, CheckState::Available)
    }

    pub fn can_check(&self) -> bool {
        self.phase.is_none() && self.check_state != CheckState::Checking
    }

    pub fn popup_open(&self) -> bool {
        self.phase.is_some()
    }


    pub fn start_check(&mut self, manual: bool) {
        if self.phase.is_some() {
            return;
        }
        match &self.check_state {
            CheckState::Checking => {
                if manual {
                    self.status_note = Some("Sedang memeriksa pembaruan...".to_string());
                }
                return;
            }
            CheckState::Available if manual => {
                // A newer version is already known: reopen the popup without hitting the network again.
                if let Some(info) = &self.available {
                    self.phase = Some(UpdatePhase::Available {
                        info: info.clone(),
                        note: None,
                    });
                    self.status_note = None;
                    return;
                }
            }
            _ => {}
        }
        if manual {
            self.status_note = None;
        }
        self.manual_check = manual;
        self.check_state = CheckState::Checking;
        let tx = self.tx.clone();
        let platform = host_platform();
        thread::spawn(move || {
            let result = fetch_latest(platform).and_then(|info| {
                if is_newer(&current_version(), &info.version) {
                    Ok(Some(info))
                } else {
                    Ok(None)
                }
            });
            let _ = tx.send(UpdateEvent::Check(result));
        });
    }

    /// Primary popup button: "Update Sekarang" / "Coba Lagi" / "Buka Halaman Rilis".
    pub fn primary_action(&mut self) {
        match &self.phase {
            Some(UpdatePhase::Available { .. }) | Some(UpdatePhase::Failed { .. }) => {
                self.begin_install();
            }
            Some(UpdatePhase::NeedsBrowser { .. }) => {
                open_url(RELEASES_URL);
            }
            _ => {}
        }
    }

    /// Secondary popup button: "Nanti" / "Tutup" / "Batal".
    pub fn secondary_action(&mut self) {
        match &self.phase {
            Some(UpdatePhase::Available { .. })
            | Some(UpdatePhase::Failed { .. })
            | Some(UpdatePhase::NeedsBrowser { .. }) => {
                self.phase = None;
            }
            Some(UpdatePhase::Downloading { .. }) => {
                self.cancel.store(true, Ordering::SeqCst);
            }
            _ => {}
        }
    }

    fn begin_install(&mut self) {
        let Some(info) = self.available.clone() else {
            return;
        };
        let Some(asset) = info.asset.clone() else {
            let opened = open_url(RELEASES_URL);
            self.phase = Some(UpdatePhase::NeedsBrowser {
                info,
                message: if opened {
                    "Pembaruan otomatis tidak tersedia untuk platform ini. Halaman rilis sudah dibuka di browser."
                        .to_string()
                } else {
                    "Pembaruan otomatis tidak tersedia untuk platform ini. Buka halaman rilis secara manual."
                        .to_string()
                },
            });
            return;
        };
        let Some(exe) = current_exe_path() else {
            self.phase = Some(UpdatePhase::Failed {
                info,
                message: "Lokasi berkas aplikasi tidak dapat ditentukan.".to_string(),
            });
            return;
        };
        if !can_self_update(&exe) {
            let opened = open_url(RELEASES_URL);
            self.phase = Some(UpdatePhase::NeedsBrowser {
                info,
                message: if opened {
                    "Instalasi ini dikelola sistem (Flatpak/RPM) atau berada di folder read-only. Halaman rilis sudah dibuka di browser."
                        .to_string()
                } else {
                    "Instalasi ini dikelola sistem (Flatpak/RPM) atau berada di folder read-only. Buka halaman rilis secara manual."
                        .to_string()
                },
            });
            return;
        }

        self.cancel.store(false, Ordering::SeqCst);
        let total = if asset.size > 0 { Some(asset.size) } else { None };
        self.phase = Some(UpdatePhase::Downloading {
            info: info.clone(),
            received: 0,
            total,
        });
        let tx = self.tx.clone();
        let cancel = self.cancel.clone();
        thread::spawn(move || {
            let outcome = download_and_swap(&tx, &asset, &exe, &cancel);
            let _ = tx.send(UpdateEvent::Finished(outcome));
        });
    }

    pub fn take_relaunch(&mut self) -> Option<PathBuf> {
        self.relaunch_path.take()
    }

    fn fallback_to_browser(&mut self, info: ReleaseInfo, reason: &str) {
        let opened = open_url(RELEASES_URL);
        let message = if opened {
            format!("{reason} Halaman rilis sudah dibuka di browser.")
        } else {
            format!("{reason} Buka halaman rilis secara manual di browser.")
        };
        self.phase = Some(UpdatePhase::NeedsBrowser { info, message });
    }

    /// Drains worker-thread events without ever blocking the render loop.
    pub fn handle_events(&mut self) {
        loop {
            match self.rx.try_recv() {
                Ok(event) => self.apply_event(event),
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
    }

    fn apply_event(&mut self, event: UpdateEvent) {
        match event {
            UpdateEvent::Check(Ok(Some(info))) => {
                self.check_state = CheckState::Available;
                self.available = Some(info.clone());
                self.status_note = None;
                self.phase = Some(UpdatePhase::Available { info, note: None });
            }
            UpdateEvent::Check(Ok(None)) => {
                self.check_state = CheckState::UpToDate;
                if self.manual_check {
                    self.status_note = Some(format!(
                        "Kamu sudah memakai versi terbaru (v{CURRENT_VERSION})."
                    ));
                }
            }
            UpdateEvent::Check(Err(err)) => {
                self.check_state = CheckState::Error(err.clone());
                if self.manual_check {
                    self.status_note = Some(format!("Gagal memeriksa pembaruan: {err}."));
                }
            }
            UpdateEvent::Progress { received, total } => {
                if let Some(UpdatePhase::Downloading {
                    info,
                    received: current,
                    total: current_total,
                }) = &mut self.phase
                {
                    if received >= *current {
                        *current = received;
                    }
                    if total.is_some() {
                        *current_total = total;
                    }
                    let _ = info;
                }
            }
            UpdateEvent::Installing => {
                if let Some(UpdatePhase::Downloading { info, .. }) = &self.phase {
                    let info = info.clone();
                    self.phase = Some(UpdatePhase::Installing { info });
                }
            }
            UpdateEvent::Finished(result) => {
                let info = self.available.clone();
                match result {
                    Ok(DownloadResult::Installed { exe_path }) => {
                        if let Some(info) = info {
                            self.relaunch_path = Some(exe_path);
                            self.phase = Some(UpdatePhase::ReadyToRelaunch { info });
                        }
                    }
                    Err(err) => {
                        let Some(info) = info else {
                            self.phase = None;
                            return;
                        };
                        match err.kind {
                            UpdateErrorKind::Cancelled => {
                                self.phase = Some(UpdatePhase::Available {
                                    info,
                                    note: Some("Pembaruan dibatalkan.".to_string()),
                                });
                            }
                            UpdateErrorKind::ReadOnly => {
                                self.fallback_to_browser(
                                    info,
                                    "Folder aplikasi ternyata tidak dapat ditulis.",
                                );
                            }
                            UpdateErrorKind::Network | UpdateErrorKind::Io => {
                                self.phase = Some(UpdatePhase::Failed {
                                    info,
                                    message: format!("Pembaruan gagal: {}.", err.message),
                                });
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Spawns the freshly installed executable with the same arguments.
pub fn relaunch(exe: &Path) -> std::io::Result<()> {
    let mut cmd = Command::new(exe);
    cmd.args(std::env::args_os().skip(1));
    cmd.spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_release_json(tag: &str) -> String {
        format!(
            r####"{{
                "tag_name": "{tag}",
                "name": "Dusk Courier {tag}",
                "body": "## Sorotan\n- **Lentera** baru\n- Perbaikan <!----> kecil\n",
                "html_url": "https://github.com/tamaaa25/dusk-courier/releases/tag/{tag}",
                "draft": false,
                "prerelease": false,
                "assets": [
                    {{"name": "dusk-courier-windows-x86_64.exe", "browser_download_url": "https://example.com/dusk-courier-windows-x86_64.exe", "size": 4200000}},
                    {{"name": "dusk-courier-linux-x86_64", "browser_download_url": "https://example.com/dusk-courier-linux-x86_64", "size": 4100000}},
                    {{"name": "dusk-courier-linux-x86_64.tar.gz", "browser_download_url": "https://example.com/dusk-courier-linux-x86_64.tar.gz", "size": 1900000}},
                    {{"name": "dusk-courier-0.2.0-1.x86_64.rpm", "browser_download_url": "https://example.com/dusk-courier-0.2.0-1.x86_64.rpm", "size": 4300000}},
                    {{"name": "dusk-courier-0.2.0-x86_64.flatpak", "browser_download_url": "https://example.com/dusk-courier-0.2.0-x86_64.flatpak", "size": 6000000}},
                    {{"name": "SHA256SUMS.txt", "browser_download_url": "https://example.com/SHA256SUMS.txt", "size": 300}}
                ]
            }}"####
        )
    }

    #[test]
    fn version_tags_and_comparison() {
        assert_eq!(parse_tag_version("v0.2.0"), Some(Version::new(0, 2, 0)));
        assert_eq!(parse_tag_version("1.4.3"), Some(Version::new(1, 4, 3)));
        assert_eq!(
            parse_tag_version("release-0.3.1"),
            Some(Version::new(0, 3, 1))
        );
        assert_eq!(parse_tag_version("nightly"), None);
        assert!(is_newer(
            &Version::new(0, 1, 0),
            &Version::new(0, 2, 0)
        ));
        assert!(!is_newer(
            &Version::new(0, 2, 0),
            &Version::new(0, 2, 0)
        ));
        assert!(!is_newer(
            &Version::new(0, 2, 0),
            &Version::new(0, 1, 9)
        ));
    }

    #[test]
    fn parses_release_and_selects_platform_asset() {
        let linux = parse_latest_release(&sample_release_json("v0.2.0"), Platform::Linux).unwrap();
        assert_eq!(linux.version, Version::new(0, 2, 0));
        assert_eq!(linux.tag, "v0.2.0");
        let asset = linux.asset.expect("linux raw binary asset");
        assert_eq!(asset.name, "dusk-courier-linux-x86_64");
        assert_eq!(asset.size, 4_100_000);
        assert!(linux.notes.contains("SOROTAN"));
        assert!(linux.notes.contains("- Lentera baru"));
        assert!(!linux.notes.contains("**"));
        assert!(!linux.notes.contains("<!--"));

        let win = parse_latest_release(&sample_release_json("v0.2.0"), Platform::Windows).unwrap();
        assert_eq!(win.asset.unwrap().name, "dusk-courier-windows-x86_64.exe");

        let other = parse_latest_release(&sample_release_json("v0.2.0"), Platform::Other).unwrap();
        assert!(other.asset.is_none());

        let broken = parse_latest_release("{not json", Platform::Linux);
        assert!(broken.is_err());
        let no_tag = parse_latest_release(r#"{"assets": []}"#, Platform::Linux);
        assert!(no_tag.is_err());
    }

    #[test]
    fn managed_install_paths_are_detected() {
        assert!(path_is_managed(Path::new("/usr/bin/dusk-courier"), Platform::Linux));
        assert!(path_is_managed(Path::new("/app/bin/dusk-courier"), Platform::Linux));
        assert!(path_is_managed(Path::new("/nix/store/abc-dusk-courier/bin"), Platform::Linux));
        assert!(!path_is_managed(
            Path::new("/home/bara/Downloads/dusk-courier"),
            Platform::Linux
        ));
        assert!(path_is_managed(
            Path::new(r"C:\Program Files\Dusk Courier\dusk-courier.exe"),
            Platform::Windows
        ));
        assert!(path_is_managed(
            Path::new(r"c:\program files (x86)\Dusk Courier\dusk-courier.exe"),
            Platform::Windows
        ));
        assert!(!path_is_managed(
            Path::new(r"C:\Users\bara\Downloads\dusk-courier.exe"),
            Platform::Windows
        ));
    }

    #[test]
    fn changelog_is_trimmed_and_capped() {
        let long = "a ".repeat(2000);
        let cleaned = clean_changelog(&long);
        assert!(cleaned.chars().count() <= 1400);
        assert!(cleaned.ends_with("..."));
        assert_eq!(clean_changelog("  \n\n hello \r\nworld "), "hello\nworld");
    }
}
