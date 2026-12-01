//! App sets (1.3.4): apps from the grid that launch together with one
//! click, each into a zone of one layout. Kept in layouts.json under
//! `appSets`, a key 1.2.2 doesn't know (it keeps it, as it keeps any), and
//! only written once there's a set, so other files save as 1.2.2 wrote them.
//!
//! Launching (`plan`, `assign`) is pure here; the app does the windows.
use super::layouts::{self, Data};
use super::scenes::{clean_name, exe_key};
use super::OpenWindow;
use crate::{Error, Result};
use serde_json::{json, Map, Value};
use std::path::Path;

pub const KEY: &str = "appSets";
const MAX_SETS: usize = 100;
const MAX_SLOTS: usize = 32;

/// One app of a set: an item of apps.json (`item`), or a program added
/// from the apps open at the time (`path`, shown as `name`), and the zone
/// of the set's layout it goes in.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Slot {
    pub item: String,
    pub zone: Option<String>,
    pub path: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct AppSet {
    pub id: String,
    pub name: String,
    /// A layout id (built-in or the user's); None: launch without placing.
    pub layout: Option<String>,
    pub slots: Vec<Slot>,
    /// A global hotkey that launches the set (an Electron accelerator).
    pub hotkey: Option<String>,
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}

impl AppSet {
    pub fn from_value(v: &Value) -> Option<AppSet> {
        let slots = v.get("apps").and_then(Value::as_array).into_iter().flatten();
        Some(AppSet {
            id: text(v, "id")?,
            name: clean_name(&text(v, "name").unwrap_or_default()),
            layout: text(v, "layout"),
            slots: slots
                .map(|s| Slot { item: text(s, "item").unwrap_or_default(), zone: text(s, "zone"), path: text(s, "path"), name: text(s, "name") })
                .filter(|s| !s.item.is_empty() || s.path.is_some())
                .take(MAX_SLOTS)
                .collect(),
            hotkey: text(v, "hotkey"),
        })
    }

    pub fn to_value(&self) -> Value {
        let apps: Vec<Value> = self
            .slots
            .iter()
            .map(|s| match &s.path {
                Some(p) => json!({ "path": p, "name": s.name, "zone": s.zone }),
                None => json!({ "item": s.item, "zone": s.zone }),
            })
            .collect();
        let mut v = json!({ "id": self.id, "name": self.name, "layout": self.layout, "apps": apps });
        if let Some(h) = &self.hotkey {
            v["hotkey"] = h.as_str().into();
        }
        v
    }
}

/// The sets in layouts.json, skipping any without an id.
pub fn read(data: &Data) -> Vec<AppSet> {
    let list = data.raw.get(KEY).and_then(Value::as_array).into_iter().flatten();
    list.filter_map(AppSet::from_value).take(MAX_SETS).collect()
}

pub fn load(dir: &Path) -> Vec<AppSet> {
    read(&layouts::load(dir))
}

fn write(dir: &Path, change: impl FnOnce(&mut Vec<AppSet>) -> Result<()>) -> Result<Vec<AppSet>> {
    let mut data = layouts::load_for_update(dir)?;
    let mut sets = read(&data);
    change(&mut sets)?;
    if sets.is_empty() {
        data.raw.remove(KEY);
    } else {
        data.raw.insert(KEY.into(), sets.iter().map(AppSet::to_value).collect());
    }
    layouts::save(dir, &data)?;
    Ok(sets)
}

/// Adds the set, or replaces the one with its id.
pub fn save(dir: &Path, set: &AppSet) -> Result<Vec<AppSet>> {
    let name = clean_name(&set.name);
    if name.is_empty() {
        return Err(Error::msg("An app set needs a name."));
    }
    let clean = AppSet { name, slots: set.slots.iter().take(MAX_SLOTS).cloned().collect(), ..set.clone() };
    write(dir, |sets| {
        match sets.iter().position(|s| s.id == clean.id) {
            Some(i) => sets[i] = clean,
            None if sets.len() >= MAX_SETS => return Err(Error::msg("That's as many app sets as Launchpad keeps. Delete one first.")),
            None => sets.push(clean),
        }
        Ok(())
    })
}

pub fn remove(dir: &Path, id: &str) -> Result<Vec<AppSet>> {
    write(dir, |sets| {
        sets.retain(|s| s.id != id);
        Ok(())
    })
}

/// Moves set `id` one place earlier (`delta` -1) or later (1); the panel's menu lists them in this order.
pub fn move_set(dir: &Path, id: &str, delta: i32) -> Result<Vec<AppSet>> {
    write(dir, |sets| {
        if let Some(i) = sets.iter().position(|s| s.id == id) {
            let j = i as i64 + delta as i64;
            if (0..sets.len() as i64).contains(&j) {
                sets.swap(i, j as usize);
            }
        }
        Ok(())
    })
}

/// A name for an open app, from its window title ("notes.txt - Notepad" →
/// "Notepad"), else its program's file name.
pub fn app_name(exe: &str, title: &str) -> String {
    let title = title.trim();
    // The part after the last separator, of either kind.
    let last = [" - ", " — "].iter().filter_map(|sep| title.rsplit_once(sep)).map(|(_, t)| t.trim()).min_by_key(|t| t.len());
    let name = last.or(Some(title)).filter(|t| !t.is_empty() && t.chars().count() <= 40);
    let stem = Path::new(exe).file_stem().and_then(|s| s.to_str()).unwrap_or(exe);
    clean_name(name.unwrap_or(stem))
}

/// The first of `zones` no slot uses yet (for an app just added), else the first.
pub fn free_zone(set: &AppSet, zones: &[String]) -> Option<String> {
    zones.iter().find(|z| !set.slots.iter().any(|s| s.zone.as_ref() == Some(*z))).or(zones.first()).cloned()
}

/// What launching does before any window is placed.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Windows to close first (relaunch).
    pub close: Vec<i64>,
    /// Slot indexes to launch.
    pub launch: Vec<usize>,
}

/// `exes`: each slot's program (None for a website, script or command: it's
/// always launched, never placed). Reuse launches only programs with no
/// window open; relaunch closes their windows and launches every slot.
pub fn plan(exes: &[Option<&str>], open: &[OpenWindow], reuse: bool) -> Plan {
    let running = |exe: &str| open.iter().any(|w| exe_key(&w.exe) == exe_key(exe));
    let mut p = Plan::default();
    for (i, exe) in exes.iter().enumerate() {
        match exe {
            Some(e) if reuse && running(e) => {}
            Some(e) if !reuse => {
                for w in open.iter().filter(|w| exe_key(&w.exe) == exe_key(e)) {
                    if !p.close.contains(&w.hwnd) {
                        p.close.push(w.hwnd);
                    }
                }
                p.launch.push(i);
            }
            _ => p.launch.push(i),
        }
    }
    p
}

/// Which open window each slot gets: one per slot, matched by program, the
/// first in `open` (Windows lists the most recent first) not taken yet.
/// Slots without a program get none.
pub fn assign(exes: &[Option<&str>], open: &[OpenWindow]) -> Vec<Option<i64>> {
    let mut taken: Vec<i64> = Vec::new();
    exes.iter()
        .map(|exe| {
            let e = exe_key((*exe)?);
            let w = open.iter().find(|w| exe_key(&w.exe) == e && !taken.contains(&w.hwnd))?;
            taken.push(w.hwnd);
            Some(w.hwnd)
        })
        .collect()
}

/// settings.json's `appSetLaunch`: "reuse" uses windows already open;
/// anything else (the default) closes and reopens them.
pub fn launch_mode_reuse(settings: &Map<String, Value>) -> bool {
    settings.get("appSetLaunch").and_then(Value::as_str) == Some("reuse")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::temp_dir;

    fn win(hwnd: i64, exe: &str) -> OpenWindow {
        OpenWindow { hwnd, exe: exe.into(), title: "t".into(), minimized: false }
    }
    const CODE: &str = "C:\\Code\\Code.exe";
    const FX: &str = "C:\\Firefox\\firefox.exe";

    #[test]
    fn reuse_launches_only_what_isnt_open() {
        let open = [win(1, "c:\\code\\code.exe")];
        let p = plan(&[Some(CODE), Some(FX), None], &open, true);
        assert_eq!(p, Plan { close: vec![], launch: vec![1, 2] });
    }

    #[test]
    fn relaunch_closes_every_window_of_the_sets_programs_and_launches_all() {
        let open = [win(1, CODE), win(2, CODE), win(3, FX), win(4, "C:\\other.exe")];
        let p = plan(&[Some(CODE), Some(CODE), Some(FX), None], &open, false);
        assert_eq!(p, Plan { close: vec![1, 2, 3], launch: vec![0, 1, 2, 3] });
    }

    #[test]
    fn assign_gives_each_slot_its_own_window() {
        let open = [win(5, FX), win(1, CODE), win(2, CODE)];
        assert_eq!(assign(&[Some(CODE), Some(CODE), Some(CODE), None, Some(FX)], &open), vec![Some(1), Some(2), None, None, Some(5)]);
    }

    #[test]
    fn sets_round_trip_and_leave_no_key_once_all_are_gone() {
        let dir = temp_dir();
        let set = AppSet {
            id: "s1".into(),
            name: "  Work  ".into(),
            layout: Some("thirds".into()),
            slots: vec![
                Slot { item: "a".into(), zone: Some("left".into()), ..Default::default() },
                Slot { item: "b".into(), ..Default::default() },
                Slot { path: Some(CODE.into()), name: Some("Code".into()), ..Default::default() },
            ],
            hotkey: None,
        };
        assert_eq!(save(dir.path(), &set).unwrap()[0].name, "Work");
        assert_eq!(load(dir.path()), vec![AppSet { name: "Work".into(), ..set.clone() }]);
        // Scenes and layouts are untouched by a set's save.
        assert!(layouts::load(dir.path()).scenes.is_empty());
        remove(dir.path(), "s1").unwrap();
        let raw: Value = serde_json::from_str(&std::fs::read_to_string(dir.path().join("layouts.json")).unwrap()).unwrap();
        assert!(raw.get(KEY).is_none());
        assert!(save(dir.path(), &AppSet { id: "x".into(), ..Default::default() }).is_err());
    }

    #[test]
    fn sets_move_and_keep_their_hotkey() {
        let dir = temp_dir();
        for id in ["a", "b", "c"] {
            save(dir.path(), &AppSet { id: id.into(), name: id.into(), hotkey: (id == "b").then(|| "Alt+F5".into()), ..Default::default() }).unwrap();
        }
        let ids = |v: Vec<AppSet>| v.into_iter().map(|s| s.id).collect::<Vec<_>>();
        assert_eq!(ids(move_set(dir.path(), "b", -1).unwrap()), ["b", "a", "c"]);
        // Already first: stays.
        assert_eq!(ids(move_set(dir.path(), "b", -1).unwrap()), ["b", "a", "c"]);
        assert_eq!(ids(move_set(dir.path(), "a", 1).unwrap()), ["b", "c", "a"]);
        let sets = load(dir.path());
        assert_eq!(sets[0].hotkey.as_deref(), Some("Alt+F5"));
        assert!(sets[1].to_value().get("hotkey").is_none());
    }

    #[test]
    fn open_apps_are_named_from_their_title() {
        assert_eq!(app_name(r"C:\w\notepad.exe", "notes.txt - Notepad"), "Notepad");
        assert_eq!(app_name(FX, "Docs — Mozilla Firefox"), "Mozilla Firefox");
        assert_eq!(app_name(CODE, "a - b - Visual Studio Code"), "Visual Studio Code");
        assert_eq!(app_name(r"C:\x\calc.exe", "Calculator"), "Calculator");
        assert_eq!(app_name(FX, ""), "firefox");
    }

    #[test]
    fn free_zone_skips_used_ones() {
        let zones: Vec<String> = ["l", "c", "r"].map(String::from).to_vec();
        let set = AppSet { slots: vec![Slot { item: "a".into(), zone: Some("l".into()), ..Default::default() }], ..Default::default() };
        assert_eq!(free_zone(&set, &zones).as_deref(), Some("c"));
    }
}
