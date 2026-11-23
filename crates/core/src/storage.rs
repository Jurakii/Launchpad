//! Where the data folder is (Settings → Backup & updates → Data folder). The
//! choice lives in a small pointer file outside the data folder itself:
//! beside the exe for the portable build, in %APPDATA%\launchpad for the
//! installed one. No pointer and no data yet = first run, so the app asks.
use crate::safe_file::write_file_atomic;
use serde_json::{json, Value};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The pointer file's name.
pub const POINTER: &str = "storage.json";
/// "Next to the EXE": this folder beside the program.
pub const BESIDE_EXE: &str = "Launchpad Data";

#[derive(Clone, Debug, PartialEq)]
pub enum Location {
    /// %APPDATA%\launchpad, as in 1.2.
    Default,
    /// `BESIDE_EXE` beside the program.
    BesideExe,
    /// Any folder the user picked, network and cloud drives included.
    Custom(PathBuf),
}

impl Location {
    /// The index in Settings' list (and the first-run window's).
    pub fn index(&self) -> i32 {
        match self {
            Location::Default => 0,
            Location::BesideExe => 1,
            Location::Custom(_) => 2,
        }
    }

    /// The data folder this points at.
    pub fn dir(&self, default_dir: &Path, exe_dir: &Path) -> PathBuf {
        match self {
            Location::Default => default_dir.to_path_buf(),
            Location::BesideExe => exe_dir.join(BESIDE_EXE),
            Location::Custom(p) => p.clone(),
        }
    }
}

/// None if there's no pointer (or it can't be read: treated as first run
/// only when there's no data either, see `has_data`).
pub fn read(pointer: &Path) -> Option<Location> {
    let v: Value = serde_json::from_str(&fs::read_to_string(pointer).ok()?).ok()?;
    match v.get("location")?.as_str()? {
        "default" => Some(Location::Default),
        "exe" => Some(Location::BesideExe),
        "custom" => v.get("path")?.as_str().filter(|p| !p.trim().is_empty()).map(|p| Location::Custom(PathBuf::from(p))),
        _ => None,
    }
}

pub fn write(pointer: &Path, loc: &Location) -> io::Result<()> {
    let v = match loc {
        Location::Default => json!({ "location": "default" }),
        Location::BesideExe => json!({ "location": "exe" }),
        Location::Custom(p) => json!({ "location": "custom", "path": p }),
    };
    if let Some(parent) = pointer.parent() {
        fs::create_dir_all(parent)?;
    }
    write_file_atomic(pointer, serde_json::to_string_pretty(&v).unwrap_or_default())
}

/// Whether `dir` already holds a Launchpad setup.
pub fn has_data(dir: &Path) -> bool {
    ["apps.json", "settings.json", "ui.json"].iter().any(|f| dir.join(f).is_file())
}

// 1.2's Electron caches: rebuilt on demand, and can be large.
const SKIP: [&str; 6] = ["Cache", "Code Cache", "GPUCache", "DawnCache", "DawnGraphiteCache", "Crashpad"];

/// Copies the data in `from` into `to` (created if missing), all but the
/// pointer and Electron's caches. Follows plain files and folders only, so a
/// symlink or junction can't loop; cloud placeholders count as files and are
/// read (downloaded) like any other.
pub fn copy_data(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == POINTER || SKIP.iter().any(|s| name == *s) {
            continue;
        }
        copy_entry(&entry, &to.join(&name))?;
    }
    Ok(())
}

fn copy_entry(entry: &fs::DirEntry, to: &Path) -> io::Result<()> {
    let t = entry.file_type()?;
    if t.is_dir() {
        fs::create_dir_all(to)?;
        for e in fs::read_dir(entry.path())? {
            let e = e?;
            copy_entry(&e, &to.join(e.file_name()))?;
        }
    } else if t.is_file() {
        fs::copy(entry.path(), to)?;
    }
    Ok(())
}

/// Same folder, ignoring case and slashes (Windows paths).
pub fn same_dir(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    n(a) == n(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::temp_dir;

    #[test]
    fn pointer_round_trips() {
        let d = temp_dir();
        let p = d.path().join("sub").join(POINTER);
        assert_eq!(read(&p), None);
        for loc in [Location::Default, Location::BesideExe, Location::Custom(PathBuf::from("\\\\nas\\share\\lp"))] {
            write(&p, &loc).unwrap();
            assert_eq!(read(&p), Some(loc));
        }
        fs::write(&p, r#"{"location":"custom","path":" "}"#).unwrap();
        assert_eq!(read(&p), None);
    }

    #[test]
    fn dir_for_each_location() {
        let (def, exe) = (Path::new("C:\\a\\launchpad"), Path::new("D:\\apps"));
        assert_eq!(Location::Default.dir(def, exe), def);
        assert_eq!(Location::BesideExe.dir(def, exe), exe.join(BESIDE_EXE));
        assert_eq!(Location::Custom("E:\\x".into()).dir(def, exe), Path::new("E:\\x"));
    }

    #[test]
    fn copies_data_but_not_pointer_or_caches() {
        let (a, b) = (temp_dir(), temp_dir());
        fs::write(a.path().join("apps.json"), "[]").unwrap();
        fs::write(a.path().join(POINTER), "{}").unwrap();
        fs::create_dir_all(a.path().join("files").join("id")).unwrap();
        fs::write(a.path().join("files").join("id").join("n.txt"), "hi").unwrap();
        fs::create_dir_all(a.path().join("GPUCache")).unwrap();
        let to = b.path().join("new");
        assert!(!has_data(&to));
        copy_data(a.path(), &to).unwrap();
        assert!(has_data(&to));
        assert_eq!(fs::read_to_string(to.join("files").join("id").join("n.txt")).unwrap(), "hi");
        assert!(!to.join(POINTER).exists() && !to.join("GPUCache").exists());
    }

    #[test]
    fn same_dir_ignores_case_and_slashes() {
        assert!(same_dir(Path::new("C:\\A\\b\\"), Path::new("c:/a/B")));
        assert!(!same_dir(Path::new("C:\\a"), Path::new("C:\\b")));
    }
}
