//! Newer releases: a once-a-day notice and `push4 update`.
//!
//! Releases live at `<root>/latest` (a redirect to `<root>/tag/vX.Y.Z`) and
//! `<root>/download/vX.Y.Z/<asset>`, the layout GitHub uses and the installers
//! read. `PUSH4_RELEASES_URL` points both at a mirror or a test server.
//!
//! `push4 update` installs the archive for this platform only after its SHA-256
//! matches the release's `SHA256SUMS`, and replaces `push4` and the `p4-lsp`
//! next to it. It never touches the board: engine firmware is a separate,
//! explicit `push4 flash-firmware`, because that writes the chip's flash.

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DEFAULT_RELEASES: &str = "https://github.com/armand1m/macropad/releases";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// How often the notice may ask the network.
pub const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// Archives are a few MB; anything far larger is not ours.
const MAX_DOWNLOAD: u64 = 64 << 20;

pub fn releases_url() -> String {
    std::env::var("PUSH4_RELEASES_URL").unwrap_or_else(|_| DEFAULT_RELEASES.into()).trim_end_matches('/').into()
}

/// `MAJOR.MINOR.PATCH` with an optional `-prerelease`, which sorts before the release.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    core: (u64, u64, u64),
    /// `Some` for a release, `None` for a prerelease: `None < Some`, so a release
    /// is newer than its own rc.
    release: Option<()>,
    pre: String,
}

impl Version {
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim().strip_prefix('v').unwrap_or(s.trim());
        let (core, pre) = s.split_once('-').unwrap_or((s, ""));
        let mut n = core.split('.').map(|p| p.parse::<u64>().ok());
        let core = (n.next()??, n.next()??, n.next()??);
        if n.next().is_some() {
            return None;
        }
        Some(Self { core, release: pre.is_empty().then_some(()), pre: pre.into() })
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (a, b, c) = self.core;
        write!(f, "{a}.{b}.{c}")?;
        if !self.pre.is_empty() {
            write!(f, "-{}", self.pre)?;
        }
        Ok(())
    }
}

pub fn current() -> Version {
    Version::parse(CURRENT).expect("the crate version is semver")
}

/// The release archive built for this machine, as the release workflow names it.
pub fn asset_name() -> Option<&'static str> {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("push4-aarch64-apple-darwin.tar.gz")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("push4-x86_64-apple-darwin.tar.gz")
    } else if cfg!(all(target_os = "linux", target_env = "gnu", target_arch = "x86_64")) {
        Some("push4-x86_64-unknown-linux-gnu.tar.gz")
    } else if cfg!(all(target_os = "linux", target_env = "gnu", target_arch = "aarch64")) {
        Some("push4-aarch64-unknown-linux-gnu.tar.gz")
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("push4-x86_64-pc-windows-msvc.zip")
    } else {
        None
    }
}

fn agent(timeout: Duration, follow_redirects: bool) -> ureq::Agent {
    // rustls with ring: 1.4 MB smaller than the default aws-lc-rs, and no CMake or
    // NASM to build on any release runner. rustls deprecates ring's provider only
    // for lacking post-quantum key exchange; what it downloads is public, and the
    // archive is checked against SHA256SUMS before anything is installed.
    #[allow(deprecated)]
    let tls = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(std::sync::Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(timeout))
        .max_redirects(if follow_redirects { 10 } else { 0 })
        .user_agent(concat!("push4/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// The newest non-prerelease version: where `<root>/latest` redirects.
pub fn latest(root: &str, timeout: Duration) -> Result<Version> {
    let url = format!("{root}/latest");
    let resp = agent(timeout, false).get(&url).call().with_context(|| format!("asking {url}"))?;
    let location = resp
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .with_context(|| format!("{url} did not redirect to a release (HTTP {})", resp.status().as_u16()))?;
    let tag = location.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
    Version::parse(tag).with_context(|| format!("{url} redirected to {location}, which names no version"))
}

fn download(root: &str, tag: &str, asset: &str) -> Result<Vec<u8>> {
    let url = format!("{root}/download/{tag}/{asset}");
    let mut resp =
        agent(Duration::from_secs(300), true).get(&url).call().with_context(|| format!("downloading {url}"))?;
    resp.body_mut().with_config().limit(MAX_DOWNLOAD).read_to_vec().with_context(|| format!("downloading {url}"))
}

/// The hex digest `SHA256SUMS` lists for `asset` (`sha256sum` format).
pub fn expected_sha256(sums: &str, asset: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (digest, name) = line.split_once(char::is_whitespace)?;
        (name.trim().trim_start_matches('*') == asset).then(|| digest.to_ascii_lowercase())
    })
}

pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// `push4` and `p4-lsp` from a release archive, as (file name, bytes).
fn unpack(asset: &str, archive: &[u8]) -> Result<Vec<(String, Vec<u8>)>> {
    let wanted = |name: &str| {
        let base = name.rsplit(['/', '\\']).next().unwrap_or(name).to_string();
        let stem = base.strip_suffix(".exe").unwrap_or(&base);
        (stem == "push4" || stem == "p4-lsp").then_some(base)
    };
    let mut out = Vec::new();
    if asset.ends_with(".zip") {
        #[cfg(windows)]
        {
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(archive)).context("reading the zip")?;
            for i in 0..zip.len() {
                let mut file = zip.by_index(i)?;
                if let Some(base) = wanted(file.name()) {
                    let mut data = Vec::new();
                    file.read_to_end(&mut data)?;
                    out.push((base, data));
                }
            }
        }
        #[cfg(not(windows))]
        bail!("zip archives are only unpacked on Windows");
    } else {
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(archive));
        for entry in tar.entries().context("reading the archive")? {
            let mut entry = entry?;
            let path = entry.path()?.to_string_lossy().into_owned();
            if let Some(base) = wanted(&path) {
                let mut data = Vec::new();
                entry.read_to_end(&mut data)?;
                out.push((base, data));
            }
        }
    }
    if !out.iter().any(|(n, _)| n.trim_end_matches(".exe") == "push4") {
        bail!("{asset} has no push4 in it");
    }
    Ok(out)
}

/// What `fetch` got: the verified binaries of one release.
pub struct Fetched {
    pub files: Vec<(String, Vec<u8>)>,
}

/// Download this platform's archive of `version` and check it against `SHA256SUMS`.
pub fn fetch(root: &str, version: &Version, asset: &str) -> Result<Fetched> {
    let tag = format!("v{version}");
    let sums = download(root, &tag, "SHA256SUMS")?;
    let sums = String::from_utf8(sums).context("SHA256SUMS is not text")?;
    let want = expected_sha256(&sums, asset).with_context(|| format!("SHA256SUMS of {tag} has no line for {asset}"))?;
    let archive = download(root, &tag, asset)?;
    let got = sha256_hex(&archive);
    if got != want {
        bail!("checksum mismatch for {asset}: expected {want}, got {got}. Nothing was installed.");
    }
    Ok(Fetched { files: unpack(asset, &archive)? })
}

/// Put the fetched binaries in `dir`; `push4` replaces `exe`, the running program.
/// Each file is written beside its target first, so a failure leaves the old one.
pub fn install(fetched: &Fetched, dir: &Path, exe: &Path) -> Result<()> {
    for (name, data) in &fetched.files {
        let staged = dir.join(format!(".{name}.new"));
        std::fs::write(&staged, data).with_context(|| format!("writing {}", staged.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))?;
        }
        let target = dir.join(name);
        let result = if name.trim_end_matches(".exe") == "push4" && same_file(&target, exe) {
            self_replace::self_replace(&staged).map_err(anyhow::Error::from)
        } else {
            replace(&staged, &target)
        };
        let _ = std::fs::remove_file(&staged);
        result.with_context(|| format!("replacing {}", target.display()))?;
    }
    Ok(())
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Move `staged` over `target`. Windows can't overwrite a running program (an
/// editor may be running p4-lsp), but it can rename one aside.
fn replace(staged: &Path, target: &Path) -> Result<()> {
    if cfg!(windows) && target.exists() {
        let old = target.with_extension("old.exe");
        let _ = std::fs::remove_file(&old);
        std::fs::rename(target, &old)?;
    }
    std::fs::rename(staged, target)?;
    Ok(())
}

/// The update notice, if `latest` is newer than `current`.
pub fn notice(current: &Version, latest: &Version) -> Option<String> {
    (latest > current).then(|| {
        format!(
            "push4 {latest} is available (you have {current}). Run `push4 update` to install it.\n\
             What's new: {DEFAULT_RELEASES}/tag/v{latest}"
        )
    })
}

// ---- the once-a-day check --------------------------------------------------------------

/// Where the time of the last check is kept.
fn stamp_path() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Caches"))
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
    };
    Some(base?.join("push4").join("last-update-check"))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Whether to ask the network now, given the last check's time (if any).
pub fn due(last: Option<u64>, now: u64) -> bool {
    last.is_none_or(|t| now.saturating_sub(t) >= CHECK_EVERY.as_secs() || t > now)
}

/// Whether this run may check at all: a person at a terminal, not CI or a script,
/// and not turned off with `PUSH4_NO_UPDATE_CHECK`.
pub fn allowed(env: impl Fn(&str) -> Option<String>, stderr_is_terminal: bool) -> bool {
    stderr_is_terminal
        && env("CI").is_none_or(|v| v.is_empty() || v == "false")
        && env("PUSH4_NO_UPDATE_CHECK").is_none()
}

/// A check started in the background, so the command itself never waits on it.
pub struct Background(Option<std::thread::JoinHandle<Option<Version>>>);

/// Start the daily check if one is due. The time is recorded before asking, so
/// being offline costs one quick failure a day, not one per command.
pub fn start_check() -> Background {
    use std::io::IsTerminal;
    if !allowed(|k| std::env::var(k).ok(), std::io::stderr().is_terminal()) {
        return Background(None);
    }
    let Some(stamp) = stamp_path() else { return Background(None) };
    let last = std::fs::read_to_string(&stamp).ok().and_then(|s| s.trim().parse().ok());
    if !due(last, now()) {
        return Background(None);
    }
    if let Some(dir) = stamp.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::write(&stamp, now().to_string()).is_err() {
        return Background(None);
    }
    let root = releases_url();
    Background(Some(std::thread::spawn(move || latest(&root, Duration::from_secs(3)).ok())))
}

impl Background {
    pub fn none() -> Self {
        Self(None)
    }

    /// Print the notice if the check found a newer release. Waits at most a moment.
    pub fn finish(self) {
        let Some(handle) = self.0 else { return };
        let deadline = std::time::Instant::now() + Duration::from_millis(1500);
        while !handle.is_finished() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        if !handle.is_finished() {
            return;
        }
        if let Ok(Some(latest)) = handle.join() {
            if let Some(text) = notice(&current(), &latest) {
                eprintln!("\n{text}");
            }
        }
    }
}

// ---- push4 update ----------------------------------------------------------------------

pub fn run(check_only: bool) -> Result<()> {
    let root = releases_url();
    let current = current();
    let latest = latest(&root, Duration::from_secs(15))?;
    if latest <= current {
        println!("push4 {current} is the latest release");
        return Ok(());
    }
    if check_only {
        println!("{}", notice(&current, &latest).unwrap_or_default());
        return Ok(());
    }
    let Some(asset) = asset_name() else {
        bail!(
            "there is no prebuilt push4 for this platform. Build {latest} from source: \
             cargo install --locked --git https://github.com/armand1m/macropad --tag v{latest} p4-cli"
        );
    };
    let exe = std::env::current_exe().context("finding the running push4")?;
    let exe = exe.canonicalize().unwrap_or(exe);
    let dir = exe.parent().context("push4 has no folder")?.to_path_buf();
    println!("downloading push4 {latest} ({asset})");
    let fetched = fetch(&root, &latest, asset)?;
    install(&fetched, &dir, &exe).map_err(|e| {
        e.context(format!(
            "could not install into {}. Run the installer instead: {DEFAULT_RELEASES}/latest",
            dir.display()
        ))
    })?;
    let names: Vec<&str> = fetched.files.iter().map(|(n, _)| n.as_str()).collect();
    println!("installed push4 {latest} in {} ({}), checksum verified", dir.display(), names.join(", "));
    println!("what's new: {DEFAULT_RELEASES}/tag/v{latest}");
    println!(
        "the board's firmware is unchanged. If the release notes mention firmware, check it with \
         `push4 info` and update it with `push4 flash-firmware` (a flash write)."
    );
    Ok(())
}

#[cfg(test)]
mod tests;
