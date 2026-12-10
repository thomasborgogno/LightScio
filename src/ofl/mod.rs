//! Fixture library from the Open Fixture Library (open-fixture-library.org).
//!
//! The fixture files are downloaded from the OFL GitHub repository into the app
//! data folder, pinned to one commit: `version.json` keeps that commit, so the
//! app can check (at most once a day) whether the library changed and update it.
//! `load` turns one OFL fixture into our `FixtureDef`, one per DMX mode.

use crate::model::ChannelKind as K;
use crate::model::*;
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};

const REPO: &str = "OpenLightingProject/open-fixture-library";
pub const SITE: &str = "https://open-fixture-library.org";
/// Automatic check: at most once every 24 hours.
const CHECK_EVERY: u64 = 24 * 3600;
/// Below this many fixtures the downloaded archive is considered broken.
const MIN_FIXTURES: usize = 100;

#[derive(Clone, Debug)]
pub struct OflEntry {
    pub manufacturer: String,
    pub model: String,
    pub kind: String,
    pub path: PathBuf,
    /// lowercase "manufacturer model categories" for searching
    pub key: String,
}

/// The installed library version.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct LibInfo {
    /// Commit of the OFL repository the fixtures come from.
    pub sha: String,
    /// Date of that commit (ISO 8601).
    pub date: String,
    /// Last time we asked GitHub for a newer version (unix seconds).
    pub checked: u64,
    #[serde(default)]
    pub count: usize,
}

impl LibInfo {
    pub fn short(&self) -> &str {
        &self.sha[..self.sha.len().min(7)]
    }
    pub fn day(&self) -> &str {
        &self.date[..self.date.len().min(10)]
    }
}

/// The data folder of the program. `LUCI_DATA_DIR` (a development aid, e.g. for
/// screenshots or a portable copy) replaces the usual per-user folder.
pub fn data_dir() -> Option<PathBuf> {
    match std::env::var_os("LUCI_DATA_DIR").filter(|d| !d.is_empty()) {
        Some(d) => Some(PathBuf::from(d)),
        None => eframe::storage_dir(crate::APP_NAME),
    }
}

/// Folder of the downloaded library (inside the app data folder).
pub fn lib_dir() -> Option<PathBuf> {
    data_dir().map(|d| d.join("ofl"))
}

pub fn fixtures_dir(lib: &Path) -> PathBuf {
    lib.join("fixtures")
}

pub fn read_info(lib: &Path) -> Option<LibInfo> {
    if !fixtures_dir(lib).is_dir() {
        return None;
    }
    let text = std::fs::read_to_string(lib.join("version.json")).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_info(lib: &Path, info: &LibInfo) -> Result<(), String> {
    let text = serde_json::to_string_pretty(info).map_err(|e| e.to_string())?;
    std::fs::write(lib.join("version.json"), text).map_err(|e| e.to_string())
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// ------------------------------------------------------------ index

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn manufacturer_names(fixtures: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Some(Value::Object(m)) = read_json(&fixtures.join("manufacturers.json")) {
        for (k, v) in m {
            if let Some(n) = v.get("name").and_then(|x| x.as_str()) {
                out.insert(k, n.to_string());
            }
        }
    }
    out
}

/// Index of all fixtures of the library (name, manufacturer, categories).
pub fn scan(fixtures: &Path) -> Vec<OflEntry> {
    let names = manufacturer_names(fixtures);
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir(fixtures) else { return out };
    for man in rd.flatten() {
        let mdir = man.path();
        if !mdir.is_dir() {
            continue;
        }
        let mkey = man.file_name().to_string_lossy().to_string();
        let manufacturer = names.get(&mkey).cloned().unwrap_or_else(|| mkey.clone());
        let Ok(files) = std::fs::read_dir(&mdir) else { continue };
        for f in files.flatten() {
            let p = f.path();
            if !p.extension().map(|x| x.eq_ignore_ascii_case("json")).unwrap_or(false) {
                continue;
            }
            let Some(v) = read_json(&p) else { continue };
            if v.get("redirectTo").is_some() {
                continue;
            }
            let Some(model) = v.get("name").and_then(|x| x.as_str()).map(|s| s.to_string()) else { continue };
            let kind = v
                .get("categories")
                .and_then(|c| c.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", "))
                .unwrap_or_default();
            let key = format!("{manufacturer} {model} {kind}").to_lowercase();
            out.push(OflEntry { manufacturer: manufacturer.clone(), model, kind, path: p, key });
        }
    }
    out.sort_by_key(|a| (a.manufacturer.to_lowercase(), a.model.to_lowercase()));
    out
}

// ------------------------------------------------------------ download / update

/// Latest commit of the OFL repository that changed the fixtures: (sha, date).
pub fn latest() -> Result<(String, String), String> {
    let url = format!("https://api.github.com/repos/{REPO}/commits?path=fixtures&per_page=1");
    let v = crate::update::get_json(&url)?;
    let c = v.get(0).ok_or("risposta di GitHub vuota")?;
    let sha = c.get("sha").and_then(|x| x.as_str()).filter(|s| s.len() >= 7 && s.chars().all(|c| c.is_ascii_hexdigit())).ok_or("risposta di GitHub non valida")?;
    let date = c.pointer("/commit/committer/date").and_then(|x| x.as_str()).unwrap_or("");
    Ok((sha.to_string(), date.to_string()))
}

/// Names of the library are plain (a:b would be a drive on Windows).
fn plain_name(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
}

/// Unpack the repository archive into `root`: `fixtures/**.json` and the gobo
/// images and descriptions of `resources/gobos/`. Returns the number of fixtures
/// (redirect files are skipped).
fn extract(zip_path: &Path, root: &Path) -> Result<usize, String> {
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(file).map_err(|e| format!("archivio non valido: {e}"))?;
    let mut n = 0;
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|e| format!("archivio non valido: {e}"))?;
        if !e.is_file() || e.size() > 5_000_000 {
            continue;
        }
        let Some(p) = e.enclosed_name() else { continue };
        let parts: Vec<String> = p.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
        let last = parts.last().map(|s| s.as_str()).unwrap_or("");
        // "<root>/fixtures/manufacturers.json" or "<root>/fixtures/<manufacturer>/<fixture>.json"
        let is_fixture = parts.len() == 4 && parts[1] == "fixtures" && last.ends_with(".json");
        let is_manufacturers = parts.len() == 3 && parts[1] == "fixtures" && last.ends_with(".json");
        // "<root>/resources/gobos/<gobo>.(svg|png|json)"
        let is_gobo = parts.len() == 4 && parts[1] == "resources" && parts[2] == "gobos" && [".svg", ".png", ".json"].iter().any(|x| last.ends_with(x));
        if !(is_fixture || is_manufacturers || is_gobo) || !parts[1..].iter().all(|c| plain_name(c)) {
            continue;
        }
        let mut bytes = Vec::new();
        e.read_to_end(&mut bytes).map_err(|e| format!("archivio non valido: {e}"))?;
        if is_fixture && String::from_utf8_lossy(&bytes).contains("\"redirectTo\"") {
            continue;
        }
        let dest = parts[1..].iter().fold(root.to_path_buf(), |p, c| p.join(c));
        if let Some(d) = dest.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        std::fs::write(&dest, bytes).map_err(|e| e.to_string())?;
        if is_fixture {
            n += 1;
        }
    }
    Ok(n)
}

/// The library file a model id comes from: "ofl:<manufacturer>/<fixture>|<mode>" (downloaded
/// library) or "local:…" (local library). None for models made by hand.
pub fn path_of_id(id: &str) -> Option<PathBuf> {
    let (base, rest) = if let Some(r) = id.strip_prefix("ofl:") {
        (fixtures_dir(&lib_dir()?), r)
    } else {
        let r = id.strip_prefix("local:")?;
        (local_dir()?, r)
    };
    let (man, fix) = rest.split('|').next()?.split_once('/')?;
    (plain_name(man) && plain_name(fix)).then(|| base.join(man).join(format!("{fix}.json")))
}

/// Folder of the gobo images of the installed library.
pub fn gobos_dir(lib: &Path) -> PathBuf {
    lib.join("resources").join("gobos")
}

/// The image file of a gobo resource ("gobos/circular-drops"), if the library has it.
pub fn gobo_file(resource: &str) -> Option<PathBuf> {
    let key = resource.strip_prefix("gobos/")?;
    if !plain_name(key) {
        return None;
    }
    let dir = gobos_dir(&lib_dir()?);
    ["svg", "png"].iter().map(|x| dir.join(format!("{key}.{x}"))).find(|p| p.is_file())
}

/// Download the fixtures at commit `sha` and replace the installed library.
fn install(sha: &str, date: &str, progress: &Arc<Mutex<f32>>) -> Result<LibInfo, String> {
    let lib = lib_dir().ok_or("cartella dati dell'app non disponibile")?;
    let parent = lib.parent().ok_or("cartella dati dell'app non disponibile")?.to_path_buf();
    std::fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
    // own names: another instance may be installing at the same time
    let tag = std::process::id();
    let zip_path = std::env::temp_dir().join(format!("LightScio-ofl-{tag}.zip"));
    let url = format!("https://codeload.github.com/{REPO}/zip/{sha}");
    if let Err(e) = crate::update::download_file(&url, &zip_path, 4_500_000, progress) {
        let _ = std::fs::remove_file(&zip_path);
        return Err(e);
    }
    let tmp = parent.join(format!("ofl.new-{tag}"));
    let _ = std::fs::remove_dir_all(&tmp);
    let res = extract(&zip_path, &tmp);
    let _ = std::fs::remove_file(&zip_path);
    let n = match res {
        Ok(n) if n >= MIN_FIXTURES => n,
        Ok(n) => {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(format!("archivio incompleto ({n} fixture)"));
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(e);
        }
    };
    let info = LibInfo { sha: sha.to_string(), date: date.to_string(), checked: now(), count: n };
    write_info(&tmp, &info)?;
    // swap: the old library stays usable until the new one is complete
    let old = parent.join(format!("ofl.old-{tag}"));
    let _ = std::fs::remove_dir_all(&old);
    if lib.exists() {
        std::fs::rename(&lib, &old).map_err(|e| format!("impossibile sostituire la libreria: {e}"))?;
    }
    if let Err(e) = std::fs::rename(&tmp, &lib) {
        let _ = std::fs::rename(&old, &lib);
        return Err(format!("impossibile sostituire la libreria: {e}"));
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(info)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Update {
    /// Only read the installed library.
    Never,
    /// Check for a newer version if the last check is older than a day (or nothing is installed).
    IfDue,
    /// Check now.
    Now,
}

pub enum Msg {
    /// What the background job is doing (Italian source text, translated by the UI).
    Busy(&'static str),
    /// Installed library read from disk.
    Loaded(Vec<OflEntry>, LibInfo),
    /// A newer library was downloaded and installed.
    Updated(Vec<OflEntry>, LibInfo),
    /// Checked: already the latest version.
    UpToDate(LibInfo),
    Failed(String),
    Done,
}

/// Read the installed library and, depending on `mode`, check / download a newer one.
pub fn spawn(mode: Update, progress: Arc<Mutex<f32>>) -> mpsc::Receiver<Msg> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        run(mode, &progress, &tx);
        let _ = tx.send(Msg::Done);
    });
    rx
}

fn run(mode: Update, progress: &Arc<Mutex<f32>>, tx: &mpsc::Sender<Msg>) {
    let Some(lib) = lib_dir() else {
        let _ = tx.send(Msg::Failed("cartella dati dell'app non disponibile".into()));
        return;
    };
    let info = read_info(&lib);
    if let Some(i) = &info {
        let _ = tx.send(Msg::Busy("Leggo la libreria delle fixture…"));
        let _ = tx.send(Msg::Loaded(scan(&fixtures_dir(&lib)), i.clone()));
    }
    let due = match mode {
        Update::Never => false,
        Update::Now => true,
        Update::IfDue => info.as_ref().map(|i| now().saturating_sub(i.checked) > CHECK_EVERY || !gobos_dir(&lib).is_dir()).unwrap_or(true),
    };
    if !due {
        return;
    }
    let _ = tx.send(Msg::Busy("Controllo se la libreria è aggiornata…"));
    let (sha, date) = match latest() {
        Ok(x) => x,
        Err(e) => {
            let _ = tx.send(Msg::Failed(e));
            return;
        }
    };
    // a library installed before gobo images were kept is refreshed once, even with the same version
    if let Some(mut i) = info.filter(|i| i.sha == sha && gobos_dir(&lib).is_dir()) {
        i.checked = now();
        let _ = write_info(&lib, &i);
        let _ = tx.send(Msg::UpToDate(i));
        return;
    }
    if let Ok(mut p) = progress.lock() {
        *p = 0.0;
    }
    let _ = tx.send(Msg::Busy("Scarico la libreria delle fixture…"));
    match install(&sha, &date, progress) {
        Ok(i) => {
            let _ = tx.send(Msg::Updated(scan(&fixtures_dir(&lib)), i));
        }
        Err(e) => {
            let _ = tx.send(Msg::Failed(e));
        }
    }
}

mod convert;
mod local;

pub use convert::{load, load_report, mode_channels, resolution};

/// Number of DMX modes LightSciò can use in a fixture in OFL format (0 = not usable).
pub fn usable_modes(fx: &Value) -> usize {
    convert::convert(fx, "check", "", "check", "").0.len()
}

/// The gobo images of the installed library: (resource, name), by name.
pub fn gobo_list() -> Vec<(String, String)> {
    let Some(dir) = lib_dir().map(|l| gobos_dir(&l)) else { return vec![] };
    let mut out: Vec<(String, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension()? != "json" {
                return None;
            }
            let key = p.file_stem()?.to_string_lossy().to_string();
            let name = read_json(&p).and_then(|v| v.get("name").and_then(|x| x.as_str()).map(str::to_string)).unwrap_or_else(|| key.clone());
            Some((format!("gobos/{key}"), name))
        })
        .collect();
    out.sort_by_key(|g| g.1.to_lowercase());
    out
}
pub use local::*;
