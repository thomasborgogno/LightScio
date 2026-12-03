//! The local library: fixtures imported by the user in Open Fixture Library
//! format, kept in a folder of the program next to the downloaded library.

use super::convert::{convert, s};
use super::*;

/// Fixtures imported by the user, in OFL format, laid out like the library:
/// `<app data>/local-fixtures/<manufacturer>/<fixture>.json` + `manufacturers.json`.
pub fn local_dir() -> Option<PathBuf> {
    eframe::storage_dir(crate::APP_NAME).map(|d| d.join("local-fixtures"))
}

pub fn is_local(path: &Path) -> bool {
    local_dir().map(|d| path.starts_with(d)).unwrap_or(false)
}

/// One fixture found in a file picked for import.
pub struct ImportItem {
    /// File it comes from.
    pub source: String,
    pub fixture: Value,
    pub name: String,
    /// File name in the library (without .json).
    pub key: String,
    pub manufacturer: String,
    /// Number of DMX modes, or why it cannot be used.
    pub check: Result<usize, String>,
    pub import: bool,
    /// The local library already has a fixture with this key (it will be replaced).
    pub replaces: bool,
}

/// "Clay Paky" -> "clay-paky"
fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.trim().to_lowercase().chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

fn import_item(source: &str, fixture: Value, key: &str, manufacturer: &str) -> ImportItem {
    let name = s(&fixture, "name").to_string();
    let check = if name.is_empty() {
        Err("manca il nome del faro (\"name\")".to_string())
    } else {
        match convert(&fixture, "local", manufacturer, key, "").0.len() {
            0 => Err("nessun modo DMX valido".to_string()),
            n => Ok(n),
        }
    };
    let key = if key.trim().is_empty() { slug(&name) } else { slug(key) };
    let import = check.is_ok();
    ImportItem { source: source.to_string(), fixture, name, key, manufacturer: manufacturer.to_string(), check, import, replaces: false }
}

/// Read a file to import: one OFL fixture, or an OFL export holding
/// "fixtures" (keyed "manufacturer/fixture") and "manufacturers".
pub fn read_import(path: &Path) -> Vec<ImportItem> {
    let source = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let bad = |e: String| ImportItem { source: source.clone(), fixture: Value::Null, name: stem.clone(), key: String::new(), manufacturer: String::new(), check: Err(e), import: false, replaces: false };
    let v: Value = match std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| format!("JSON non valido: {e}"))) {
        Ok(v) => v,
        Err(e) => return vec![bad(e)],
    };
    if let Some(Value::Object(fixtures)) = v.get("fixtures") {
        return fixtures
            .iter()
            .map(|(k, fx)| {
                let (mk, fk) = k.split_once('/').unwrap_or(("", k.as_str()));
                let man = v.pointer(&format!("/manufacturers/{mk}/name")).and_then(|x| x.as_str()).unwrap_or(mk);
                import_item(&source, fx.clone(), fk, man)
            })
            .collect();
    }
    if v.get("modes").is_none() {
        return vec![bad("non sembra una fixture in formato Open Fixture Library (mancano i \"modes\")".into())];
    }
    // manufacturer: from the OFL folders (<fixtures>/<manufacturer>/<fixture>.json),
    // from the file, or typed by the user
    let man_dir = path.parent();
    let mk = man_dir.and_then(|d| d.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let man = man_dir
        .and_then(|d| d.parent())
        .map(manufacturer_names)
        .and_then(|m| m.get(&mk).cloned())
        .or_else(|| ["manufacturer", "manufacturerKey"].iter().find_map(|k| v.get(*k).and_then(|x| x.as_str()).map(|x| x.to_string())))
        .unwrap_or_default();
    vec![import_item(&source, v, &stem, &man)]
}

/// A name that is a valid file name everywhere (not empty, not a Windows device name).
fn safe_name(s: String, fallback: &str) -> String {
    let reserved = ["con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9"];
    if s.is_empty() {
        fallback.to_string()
    } else if reserved.contains(&s.as_str()) {
        format!("{s}-fx")
    } else {
        s
    }
}

/// Manufacturer name and key, and fixture key, an import goes to.
fn local_keys(it: &ImportItem) -> (String, String, String) {
    let man = if it.manufacturer.trim().is_empty() { "Altro".to_string() } else { it.manufacturer.trim().to_string() };
    let mk = safe_name(slug(&man), "altro");
    let fk = safe_name(if it.key.is_empty() { slug(&it.name) } else { it.key.clone() }, "fixture");
    (man, mk, fk)
}

/// After picking the files: fixtures that would land on the same file get
/// different keys, and the ones replacing an earlier import are marked.
pub fn prepare_import(items: &mut [ImportItem]) {
    let mut seen = std::collections::HashSet::new();
    for it in items.iter_mut() {
        let (_, mk, fk) = local_keys(it);
        let mut key = fk.clone();
        let mut n = 2;
        while !seen.insert((mk.clone(), key.clone())) {
            key = format!("{fk}-{n}");
            n += 1;
        }
        it.key = key;
        it.replaces = local_file(it).map(|p| p.is_file()).unwrap_or(false);
    }
}

/// File of the local library an import would write (it may already exist).
pub fn local_file(it: &ImportItem) -> Option<PathBuf> {
    let (_, mk, fk) = local_keys(it);
    local_dir().map(|d| d.join(mk).join(format!("{fk}.json")))
}

/// Copy a fixture into the local library (replacing an older copy). Returns its file.
pub fn import_local(it: &ImportItem) -> Result<PathBuf, String> {
    let dir = local_dir().ok_or("cartella dei dati dell'app non disponibile")?;
    let (man, mk, fk) = local_keys(it);
    let mdir = dir.join(&mk);
    std::fs::create_dir_all(&mdir).map_err(|e| e.to_string())?;
    let mut names = match std::fs::read_to_string(dir.join("manufacturers.json")) {
        Ok(text) => serde_json::from_str::<Value>(&text).ok().filter(|v| v.is_object()).ok_or("manufacturers.json della libreria locale è rovinato: sistemalo o cancellalo")?,
        Err(_) => serde_json::json!({}),
    };
    names[mk.as_str()] = serde_json::json!({ "name": man });
    std::fs::write(dir.join("manufacturers.json"), serde_json::to_string_pretty(&names).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let path = mdir.join(format!("{fk}.json"));
    std::fs::write(&path, serde_json::to_string_pretty(&it.fixture).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Delete a fixture of the local library.
pub fn remove_local(path: &Path) -> Result<(), String> {
    if !is_local(path) {
        return Err("non è nella libreria locale".into());
    }
    std::fs::remove_file(path).map_err(|e| e.to_string())?;
    // drop the manufacturer folder once empty
    if let Some(d) = path.parent() {
        let _ = std::fs::remove_dir(d);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_files_to_import() {
        let dir = std::env::temp_dir().join(format!("lightscio-import-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let one = dir.join("my-spot.json");
        std::fs::write(&one, r#"{"name": "My Spot", "categories": ["Moving Head"], "availableChannels": {"Dimmer": {"capability": {"type": "Intensity"}}}, "modes": [{"name": "1ch", "channels": ["Dimmer"]}]}"#).unwrap();
        let items = read_import(&one);
        assert_eq!(items.len(), 1);
        assert_eq!((items[0].name.as_str(), items[0].key.as_str(), items[0].check.clone()), ("My Spot", "my-spot", Ok(1)));
        // an OFL export with several fixtures and their manufacturers
        let many = dir.join("export.json");
        std::fs::write(&many, r#"{"manufacturers": {"acme": {"name": "Acme Lights"}}, "fixtures": {"acme/bar": {"name": "Bar", "availableChannels": {}, "modes": []}}}"#).unwrap();
        let items = read_import(&many);
        assert_eq!((items[0].manufacturer.as_str(), items[0].key.as_str()), ("Acme Lights", "bar"));
        assert!(items[0].check.is_err() && !items[0].import);
        let bad = dir.join("bad.json");
        std::fs::write(&bad, "{}").unwrap();
        assert!(read_import(&bad)[0].check.is_err());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(slug(" Clay  Paky! "), "clay-paky");
    }

    #[test]
    fn local_names_are_safe_and_unique() {
        assert_eq!(safe_name(String::new(), "fixture"), "fixture");
        assert_eq!(safe_name("nul".into(), "fixture"), "nul-fx");
        assert_eq!(safe_name("my-spot".into(), "fixture"), "my-spot");
        let fx = serde_json::json!({"name": "Spot", "modes": [{"name": "1ch", "channels": ["Dimmer"]}], "availableChannels": {"Dimmer": {"capability": {"type": "Intensity"}}}});
        let mut items = vec![import_item("a.json", fx.clone(), "spot", "Acme"), import_item("b.json", fx, "spot", "Acme")];
        prepare_import(&mut items);
        assert_eq!(items[0].key, "spot");
        assert_eq!(items[1].key, "spot-2");
    }
}
