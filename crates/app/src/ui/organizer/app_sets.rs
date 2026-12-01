//! Launching an app set (launchpad_core::organizer::app_sets): its apps
//! start (or, with "Use windows already open", are found), then each window
//! goes into its zone of the set's layout on the main display. Off the UI
//! thread, like opening an island as a scene (scenes.rs), whose timings it
//! shares.
use super::scenes::Busy;
use super::{find_zone, zone_rect};
use crate::ui::{post, App};
use crate::win::display;
use crate::win::{launch, windowmgr};
use launchpad_core::items;
use launchpad_core::organizer::app_sets::{self, AppSet, Slot};
use launchpad_core::organizer::layouts as core_layouts;
use launchpad_core::organizer::scenes::{self as core_scenes, SceneApp};
use launchpad_core::organizer::OpenWindow;
use launchpad_core::store::Entry;
use launchpad_core::time;
use std::rc::Rc;
use std::time::{Duration, Instant};

const CLOSE_TIMEOUT: Duration = Duration::from_secs(8);
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(500);
const SETTLE: Duration = Duration::from_millis(1000);
const SECOND_PASS: Duration = Duration::from_millis(1500);

const GONE: &str = "That app set no longer exists.";
const EMPTY: &str = "This app set has no apps yet. Add some under Settings → Window organizer → Edit App Sets.";

fn open_windows() -> Vec<OpenWindow> {
    windowmgr::windows().iter().map(|w| w.open_window()).collect()
}

/// The program a grid item runs as, if Launchpad can find its windows.
fn exe_of(e: &Entry) -> Option<String> {
    let s = |k| e.str(k).unwrap_or("");
    core_scenes::app_exe(&SceneApp { kind: s("kind"), type_: s("type"), target: s("target"), name: s("name") }).map(full_path)
}

/// A bare program name ("mspaint.exe") as the full path its windows report, found as Windows finds it.
/// shortcut: App Paths names (chrome.exe typed alone) aren't found, so aren't placed; look them up in the registry if that comes up.
fn full_path(exe: &str) -> String {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::SearchPathW;
    if exe.contains(['\\', '/']) {
        return exe.to_owned();
    }
    let mut buf = [0u16; 1024];
    let n = unsafe { SearchPathW(None, &HSTRING::from(exe), None, Some(&mut buf), None) } as usize;
    if n == 0 || n > buf.len() {
        return exe.to_owned();
    }
    String::from_utf16_lossy(&buf[..n])
}

fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// What a slot launches, as a grid item.
fn slot_entry(apps: &[Entry], s: &Slot) -> Option<Entry> {
    if let Some(path) = &s.path {
        return Entry::from_value(serde_json::json!({ "kind": "app", "type": "path", "target": path, "name": s.name.as_deref().unwrap_or(path) }));
    }
    apps.iter().find(|e| e.str("id") == Some(s.item.as_str())).cloned()
}

/// A grid tile that launches a set: `type` "appset", `target` the set's id.
pub const TILE_TYPE: &str = "appset";

/// The set a grid tile launches, if it's a set's tile.
pub fn tile_set(e: &Entry) -> Option<String> {
    e.str("target").filter(|_| e.str("type") == Some(TILE_TYPE)).map(str::to_owned)
}

/// Launches set `id` from its grid tile, out of the way of the windows being placed.
pub fn launch_tile(app: &Rc<App>, id: &str) {
    app.hide();
    launch(app, id, |app, msg| app.notify("App set", &msg));
}

/// Launches set `id`; `done` gets what happened, for the panel or an alert.
pub fn launch(app: &Rc<App>, id: &str, done: impl FnOnce(&Rc<App>, String) + Send + 'static) {
    let busy = match Busy::take() {
        Ok(b) => b,
        Err(e) => return done(app, e),
    };
    let data = core_layouts::load(&app.data_dir);
    let Some(set) = app_sets::read(&data).into_iter().find(|s| s.id == id) else { return done(app, GONE.into()) };
    // Each slot's grid item (ones deleted from the grid since are skipped),
    // or the program of an app added while it was open.
    let items: Vec<(usize, Entry)> = {
        let apps = app.apps.borrow();
        set.slots.iter().enumerate().filter_map(|(i, s)| Some((i, slot_entry(&apps, s)?))).collect()
    };
    if items.is_empty() {
        return done(app, EMPTY.into());
    }
    let reuse = app_sets::launch_mode_reuse(&app.settings());
    // Where each slot goes, on the main display.
    let monitor = display::monitors().into_iter().find(|m| m.primary);
    let targets: Vec<Option<windows::Win32::Foundation::RECT>> = items
        .iter()
        .map(|(i, _)| {
            let (l, z) = find_zone(&data.layouts, set.layout.as_deref()?, set.slots[*i].zone.as_deref()?)?;
            Some(zone_rect(l, z, monitor.as_ref()?, data.gap))
        })
        .collect();
    let set_name = set.name.clone();
    std::thread::spawn(move || {
        let _busy = busy;
        let _com = crate::win::Com::init();
        let exes: Vec<Option<String>> = items.iter().map(|(_, e)| exe_of(e)).collect();
        let exe_refs: Vec<Option<&str>> = exes.iter().map(Option::as_deref).collect();
        let plan = app_sets::plan(&exe_refs, &open_windows(), reuse);

        // Relaunch: close first, and wait. A window still open after that
        // (the app asked to save, say) is used as it is, not started again.
        for h in &plan.close {
            windowmgr::close(*h);
        }
        let deadline = Instant::now() + CLOSE_TIMEOUT;
        while plan.close.iter().any(|h| windowmgr::exists(*h)) && Instant::now() < deadline {
            std::thread::sleep(POLL);
        }
        let still_open = open_windows();
        let mut kept_open: Vec<String> = Vec::new();
        let mut launched = 0;
        let mut not_started: Vec<String> = Vec::new();
        let mut recorded: Vec<String> = Vec::new();
        for &i in &plan.launch {
            let (_, entry) = &items[i];
            let name = entry.str("name").unwrap_or("").to_owned();
            let stuck = exes[i].as_deref().is_some_and(|e| plan.close.iter().any(|h| still_open.iter().any(|w| w.hwnd == *h && core_scenes::exe_key(&w.exe) == core_scenes::exe_key(e))));
            if stuck {
                kept_open.push(name);
                continue;
            }
            match launch::launch_item(&entry.0) {
                Ok(()) => {
                    launched += 1;
                    if let Some(id) = entry.str("id") {
                        recorded.push(id.to_owned());
                    }
                }
                Err(_) => not_started.push(name),
            }
        }
        if !recorded.is_empty() {
            post(move |app| {
                let now = time::now_ms();
                let _ = app.mutate(|list| {
                    for id in &recorded {
                        items::record_launch(list, id, now);
                    }
                    Ok(())
                });
            });
        }

        // Wait for a window per placed slot, then place, and once more after
        // the apps have settled (they often move themselves just after showing).
        let wanted = |open: &[OpenWindow]| app_sets::assign(&exe_refs, open).iter().zip(&targets).filter(|(w, t)| t.is_some() && w.is_none()).count();
        if launched > 0 {
            let deadline = Instant::now() + LAUNCH_TIMEOUT;
            while wanted(&open_windows()) > 0 && Instant::now() < deadline {
                std::thread::sleep(POLL);
            }
            std::thread::sleep(SETTLE);
        }
        let place = || {
            let open = open_windows();
            let mut placed = 0;
            for (w, t) in app_sets::assign(&exe_refs, &open).iter().zip(&targets) {
                if let (Some(w), Some(t)) = (w, t) {
                    if windowmgr::place(*w, *t, false).is_ok() {
                        placed += 1;
                    }
                }
            }
            (placed, wanted(&open))
        };
        let mut result = place();
        if launched > 0 {
            std::thread::sleep(SECOND_PASS);
            result = place();
        }
        let (placed, missing) = result;
        let mut parts = vec![format!("{set_name}:")];
        if launched > 0 {
            parts.push(format!("Opened {}.", plural(launched, "app")));
        }
        parts.push(format!("Placed {}.", plural(placed, "window")));
        if missing > 0 {
            parts.push(format!("{} didn't show a window in time.", plural(missing, "app")));
        }
        if !kept_open.is_empty() {
            parts.push(format!("Still open, so not restarted: {}.", kept_open.join(", ")));
        }
        if !not_started.is_empty() {
            parts.push(format!("Couldn't open: {}.", not_started.join(", ")));
        }
        let msg = parts.join(" ");
        post(move |app| done(app, msg));
    });
}

/// The sets, for the panel's menu.
pub fn list(app: &App) -> Vec<AppSet> {
    app_sets::load(&app.data_dir)
}
