//! Updates: looks for a newer release on GitHub and replaces the executable with
//! it.
//!
//! Only published releases count: the address asked for
//! (`releases/latest`) leaves out drafts and pre-releases. Everything goes in a
//! thread; the main loop asks with [`Updater::poll`]. The download is checked
//! against the `SHA256SUMS.txt` of the release, and the new executable must run and say
//! its version before it takes the place of the old one, which stays as `*.old`
//! until the next start (Windows does not delete a running program).

use anyhow::{anyhow, bail, ensure, Context, Result};
use mslug_core::lang::tr;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

/// `MSLUG_UPDATE_URL`, given on building, is for testing with a server of one's
/// own.
const URL: &str = match option_env!("MSLUG_UPDATE_URL") {
    Some(u) => u,
    None => "https://api.github.com/repos/Santitub/mslug-port/releases/latest",
};

/// Package of this system in the releases (tools/ci/package.sh).
const ASSET: &str = if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
    "metal-slug-windows-x86_64.zip"
} else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
    "metal-slug-windows-arm64.zip"
} else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
    "metal-slug-macos-x86_64.tar.gz"
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    "metal-slug-macos-arm64.tar.gz"
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    "metal-slug-linux-x86_64.tar.gz"
} else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
    "metal-slug-linux-arm64.tar.gz"
} else {
    ""
};

const EXE: &str = if cfg!(windows) { "mslug-sdl.exe" } else { "mslug-sdl" };

/// SHA-256 of each file of the release, in the format of `sha256sum`.
const SUMS: &str = "SHA256SUMS.txt";

/// Limit of a package (they take about 10 MB).
const MAX_SIZE: u64 = 200 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    url: String,
    sha256: String,
}

/// What the thread tells the main loop.
#[derive(Debug)]
pub enum Event {
    Offline,
    /// Nothing newer.
    Current,
    /// There is a newer one, but its package for this system is not there (macOS
    /// is added later than the others).
    NotYet(String),
    Found(Release),
    /// Percentage downloaded.
    Progress(u8),
    /// Installed: this executable must be started again.
    Installed(PathBuf),
    Failed(String),
}

#[derive(Default)]
pub struct Updater {
    rx: Option<Receiver<Event>>,
    /// Newer release found.
    pub found: Option<Release>,
}

impl Updater {
    /// Something is being looked for or downloaded.
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }

    pub fn check(&mut self) {
        self.run(|_| look());
    }

    /// Downloads and installs [`Updater::found`].
    pub fn install(&mut self) {
        if let Some(r) = self.found.clone() {
            self.run(move |tx| install(&r, tx).map(Event::Installed));
        }
    }

    fn run(&mut self, f: impl FnOnce(&Sender<Event>) -> Result<Event> + Send + 'static) {
        if self.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let ev = f(&tx).unwrap_or_else(|e| if offline(&e) { Event::Offline } else { Event::Failed(format!("{e:#}")) });
            let _ = tx.send(ev);
        });
    }

    pub fn poll(&mut self) -> Option<Event> {
        let ev = match self.rx.as_ref()?.try_recv() {
            Ok(ev) => ev,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Event::Failed("the thread stopped".into()),
        };
        if !matches!(ev, Event::Progress(_)) {
            self.rx = None;
        }
        if let Event::Found(r) = &ev {
            self.found = Some(r.clone());
        }
        Some(ev)
    }
}

/// This build has a version to compare (not the ones built at home).
pub fn available() -> bool {
    !ASSET.is_empty() && parse(crate::VERSION).is_some()
}

/// Numbers of a version and whether it is final (`1.1` comes after `1.1-beta1`).
fn parse(v: &str) -> Option<(Vec<u32>, bool)> {
    let v = v.strip_prefix('v').unwrap_or(v);
    let (nums, last) = match v.split_once('-') {
        Some((n, _)) => (n, false),
        None => (v, true),
    };
    let mut n = nums.split('.').map(|x| x.parse().ok()).collect::<Option<Vec<u32>>>()?;
    while n.len() > 1 && n.last() == Some(&0) {
        n.pop();
    }
    Some((n, last))
}

fn newer(theirs: &str, ours: &str) -> bool {
    matches!((parse(theirs), parse(ours)), (Some(t), Some(o)) if t.1 && t > o)
}

/// The error comes from having no connection.
fn offline(e: &anyhow::Error) -> bool {
    e.chain().any(|c| {
        matches!(c.downcast_ref::<ureq::Error>(), Some(ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Timeout(_) | ureq::Error::Io(_)))
    })
}

fn agent(limit: Duration) -> ureq::Agent {
    use ureq::tls::TlsConfig;
    #[cfg(any(windows, target_os = "macos"))]
    let tls = TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    #[cfg(not(any(windows, target_os = "macos")))]
    let tls = TlsConfig::default();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(URL.starts_with("https:"))
        .user_agent("mslug-port")
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(limit))
        .build()
        .new_agent()
}

fn look() -> Result<Event> {
    let web = agent(Duration::from_secs(20));
    let mut r = match web.get(URL).header("Accept", "application/vnd.github+json").call() {
        Ok(r) => r,
        // No release published.
        Err(ureq::Error::StatusCode(404)) => return Ok(Event::Current),
        Err(e) => return Err(e.into()),
    };
    match read(&r.body_mut().read_to_string()?, crate::VERSION)? {
        Answer::Current => Ok(Event::Current),
        Answer::NotYet(v) => Ok(Event::NotYet(v)),
        Answer::Newer { version, url, sums } => {
            let list = web.get(&sums).call()?.body_mut().read_to_string()?;
            Ok(match sum_of(&list, ASSET) {
                Some(sha256) => Event::Found(Release { version, url, sha256 }),
                None => Event::NotYet(version),
            })
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Answer {
    Current,
    NotYet(String),
    Newer { version: String, url: String, sums: String },
}

/// SHA-256 of file `name` in the list.
fn sum_of(list: &str, name: &str) -> Option<String> {
    list.lines().find_map(|l| {
        let (sum, file) = l.trim_end().split_once(' ')?;
        (file.trim_start_matches([' ', '*']) == name && sum.len() == 64).then(|| sum.to_lowercase())
    })
}

/// What GitHub's answer means for version `ours`.
fn read(json: &str, ours: &str) -> Result<Answer> {
    let v: serde_json::Value = serde_json::from_str(json)?;
    let tag = v["tag_name"].as_str().context("answer without a version")?;
    let version = tag.strip_prefix('v').unwrap_or(tag).to_string();
    if v["prerelease"] == true || v["draft"] == true || !newer(&version, ours) {
        return Ok(Answer::Current);
    }
    let file = |name: &str| {
        let a = v["assets"].as_array()?.iter().find(|a| a["name"] == name)?;
        Some(a["browser_download_url"].as_str()?.to_string())
    };
    Ok(match (file(ASSET), file(SUMS)) {
        (Some(url), Some(sums)) => Answer::Newer { version, url, sums },
        _ => Answer::NotYet(version),
    })
}

fn install(r: &Release, tx: &Sender<Event>) -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let new = with(&exe, ".new");
    // Before downloading anything: can it be written there?
    std::fs::File::create(&new).map_err(|e| {
        eprintln!("{}: {e}", new.display());
        anyhow!(tr("no se puede escribir en la carpeta del programa. Descarga la versión nueva de GitHub.", "cannot write in the program's folder. Download the new version from GitHub."))
    })?;
    let done = download(r, tx).and_then(|pack| {
        std::fs::write(&new, unpack(&pack)?)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))?;
        }
        try_out(&new, &r.version)?;
        replace(&exe, &new)
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done.map(|()| exe)
}

fn download(r: &Release, tx: &Sender<Event>) -> Result<Vec<u8>> {
    let mut res = agent(Duration::from_secs(15 * 60)).get(&r.url).call()?;
    let total = res.body().content_length().unwrap_or(0);
    let mut from = res.body_mut().with_config().limit(MAX_SIZE).reader();
    let (mut pack, mut part, mut shown) = (Vec::new(), vec![0; 64 << 10], 0);
    loop {
        let n = from.read(&mut part)?;
        if n == 0 {
            break;
        }
        pack.extend_from_slice(&part[..n]);
        let pct = (pack.len() as u64 * 100).checked_div(total).unwrap_or(0).min(100) as u8;
        if pct != shown {
            shown = pct;
            // The program has been closed.
            if tx.send(Event::Progress(pct)).is_err() {
                bail!("cancelled");
            }
        }
    }
    let sum: String = Sha256::digest(&pack).iter().map(|b| format!("{b:02x}")).collect();
    ensure!(sum == r.sha256, "{}", tr("la descarga está dañada (su SHA-256 no coincide)", "the download is damaged (its SHA-256 does not match)"));
    Ok(pack)
}

/// The executable in a package.
#[cfg(not(windows))]
fn unpack(pack: &[u8]) -> Result<Vec<u8>> {
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(pack));
    for e in tar.entries()? {
        let mut e = e?;
        if e.path()?.file_name().is_some_and(|n| n == EXE) {
            let mut out = Vec::new();
            e.read_to_end(&mut out)?;
            return Ok(out);
        }
    }
    bail!("the package has no {EXE}")
}

/// The executable in a package.
#[cfg(windows)]
fn unpack(pack: &[u8]) -> Result<Vec<u8>> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(pack))?;
    for i in 0..zip.len() {
        let mut e = zip.by_index(i)?;
        if e.name().rsplit(['/', '\\']).next() == Some(EXE) {
            let mut out = Vec::new();
            e.read_to_end(&mut out)?;
            return Ok(out);
        }
    }
    bail!("the package has no {EXE}")
}

/// Checks that the new executable works here and is the version it should be.
fn try_out(new: &Path, version: &str) -> Result<()> {
    let broken = || tr("la versión nueva no arranca en este sistema", "the new version does not start on this system");
    let out = std::process::Command::new(new).arg("--version").output().with_context(broken)?;
    let said = String::from_utf8_lossy(&out.stdout);
    ensure!(out.status.success() && said.split_whitespace().last() == Some(version), "{}", broken());
    Ok(())
}

fn replace(exe: &Path, new: &Path) -> Result<()> {
    let old = with(exe, ".old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old)?;
    if let Err(e) = std::fs::rename(new, exe) {
        std::fs::rename(&old, exe)?;
        return Err(e.into());
    }
    Ok(())
}

/// `path` with `end` added to its name.
fn with(path: &Path, end: &str) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(end);
    p.into()
}

/// Deletes what [`install`] leaves: the previous version or a download cut short.
pub fn clean() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(with(&exe, ".new"));
        let _ = std::fs::remove_file(with(&exe, ".old"));
    }
}

/// Starts the program again, already updated, with the same options.
pub fn restart(exe: &Path) {
    if let Err(e) = std::process::Command::new(exe).args(std::env::args_os().skip(1)).spawn() {
        eprintln!("could not start {}: {e}", exe.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_in_order() {
        for (a, b) in [("1.1", "1.0"), ("v1.0.1", "1.0"), ("1.10", "1.9"), ("2", "1.9.9"), ("1.1", "1.1-beta1")] {
            assert!(newer(a, b) && !newer(b, a), "{a} {b}");
        }
        assert!(!newer("1.0.0", "1.0") && !newer("1.1-beta1", "1.0") && !newer("1.1", "dev") && !newer("nightly", "1.0"));
    }

    fn answer(tag: &str, pre: bool, files: [&str; 2]) -> String {
        let l = files.map(|n| format!(r#"{{"name":"{n}","browser_download_url":"https://x/{n}"}}"#)).join(",");
        format!(r#"{{"tag_name":"{tag}","draft":false,"prerelease":{pre},"assets":[{l}]}}"#)
    }

    #[test]
    fn answers() {
        let all = [ASSET, SUMS];
        let new = Answer::Newer { version: "1.1".into(), url: format!("https://x/{ASSET}"), sums: format!("https://x/{SUMS}") };
        assert_eq!(read(&answer("v1.1", false, all), "1.0").unwrap(), new);
        assert_eq!(read(&answer("v1.0", false, all), "1.0").unwrap(), Answer::Current);
        assert_eq!(read(&answer("v1.1", true, all), "1.0").unwrap(), Answer::Current);
        assert_eq!(read(&answer("v1.1", false, ["other", SUMS]), "1.0").unwrap(), Answer::NotYet("1.1".into()));
        assert_eq!(read(&answer("v1.1", false, [ASSET, "other"]), "1.0").unwrap(), Answer::NotYet("1.1".into()));
        assert!(read("{}", "1.0").is_err());
    }

    #[test]
    fn sums() {
        let (a, b) = ("A".repeat(64), "b".repeat(64));
        let list = format!("{a}  one.zip\n{b} *two.zip\nshort  three.zip\n");
        assert_eq!(sum_of(&list, "one.zip"), Some("a".repeat(64)));
        assert_eq!(sum_of(&list, "two.zip"), Some(b));
        assert_eq!(sum_of(&list, "three.zip"), None);
        assert_eq!(sum_of(&list, "zip"), None);
    }
}
