//! Settings → Window organizer → App sets…: the dialog that makes and
//! edits app sets (organizer-dialogs.slint's AppSetsModal). Every change is
//! saved as it's made, as in the Layouts dialog.
use super::app_sets as runner;
use crate::ui::settings::{accel_from_key, format_accel};
use crate::ui::{modals, App, LayoutCell, LayoutRow, MainWindow, OrganizerState, SetAppRow};
use crate::win::hotkey;
use launchpad_core::ids::new_uuid;
use launchpad_core::organizer::app_sets::{self, AppSet, Slot};
use launchpad_core::organizer::layouts as core_layouts;
use launchpad_core::organizer::scenes as core_scenes;
use launchpad_core::store::Entry;
use launchpad_core::time;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct State {
    open: bool,
    /// The set shown.
    current: Option<String>,
    // What each list's index stands for, as last pushed.
    set_ids: Vec<String>,
    layout_ids: Vec<Option<String>>,
    zone_ids: Vec<String>,
    addable: Vec<String>,
    /// The open apps offered, as (program, name).
    open_apps: Vec<(String, String)>,
    /// Waiting for the keys of the set's hotkey.
    capturing: bool,
}

thread_local! {
    static S: RefCell<State> = RefCell::default();
}

fn st<R>(f: impl FnOnce(&mut State) -> R) -> R {
    S.with_borrow_mut(f)
}

fn strings(v: Vec<String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(v.into_iter().map(SharedString::from).collect::<Vec<_>>()))
}

pub fn open(app: &Rc<App>) {
    st(|s| {
        s.open = true;
        if s.current.is_none() {
            s.current = app_sets::load(&app.data_dir).first().map(|x| x.id.clone());
        }
    });
    app.show(true);
    push(app);
}

/// Everything the dialog shows, from layouts.json and the grid.
pub fn push(app: &App) {
    let Some(w) = app.window.borrow().as_ref().map(MainWindow::clone_strong) else { return };
    let g = w.global::<OrganizerState>();
    let open = st(|s| s.open);
    g.set_as_open(open);
    if !open {
        return;
    }
    let data = core_layouts::load(&app.data_dir);
    let sets = app_sets::read(&data);
    let current = st(|s| s.current.clone()).and_then(|id| sets.iter().find(|x| x.id == id).cloned()).or_else(|| sets.first().cloned());
    let layouts = core_layouts::visible(&data);
    let layout = current.as_ref().and_then(|c| layouts.iter().find(|l| Some(&l.id) == c.layout.as_ref()));
    let zones: Vec<(String, String)> = layout.map_or(vec![], |l| l.zones.iter().enumerate().map(|(i, z)| (z.id.clone(), if z.name.is_empty() { format!("Zone {}", i + 1) } else { z.name.clone() })).collect());
    let apps = app.apps.borrow();
    let name_of = |s: &Slot| match &s.path {
        Some(p) => s.name.clone().unwrap_or_else(|| p.clone()),
        None => apps.iter().find(|e| e.str("id") == Some(s.item.as_str())).and_then(|e| e.str("name")).unwrap_or("(removed from the grid)").to_owned(),
    };
    let addable: Vec<(String, String)> = apps.iter().filter(|e| e.str("kind") == Some("app")).map(|e| (e.str("id").unwrap_or("").to_owned(), e.str("name").unwrap_or("").to_owned())).collect();

    g.set_as_names(strings(sets.iter().map(|x| x.name.clone()).collect()));
    g.set_as_current(current.as_ref().and_then(|c| sets.iter().position(|x| x.id == c.id)).map_or(-1, |i| i as i32));
    g.set_as_name(current.as_ref().map_or(String::new(), |c| c.name.clone()).into());
    g.set_as_layouts(strings(std::iter::once("No layout (just open them)".to_owned()).chain(layouts.iter().map(|l| l.name.clone())).collect()));
    g.set_as_layout(layout.and_then(|l| layouts.iter().position(|x| x.id == l.id)).map_or(0, |i| i as i32 + 1));
    g.set_as_zones(strings(zones.iter().map(|z| z.1.clone()).collect()));
    let rows: Vec<SetAppRow> = current
        .as_ref()
        .map_or(vec![], |c| c.slots.iter().map(|s| SetAppRow { name: name_of(s).into(), zone: s.zone.as_ref().and_then(|z| zones.iter().position(|x| &x.0 == z)).map_or(-1, |i| i as i32) }).collect());
    g.set_as_rows(ModelRc::new(VecModel::from(rows)));
    let names_in = |zone: &str| current.as_ref().map_or(vec![], |c| c.slots.iter().filter(|s| s.zone.as_deref() == Some(zone)).map(name_of).collect::<Vec<_>>());
    let cells: Vec<LayoutCell> = layout.map_or(vec![], |l| {
        l.zones
            .iter()
            .zip(&zones)
            .map(|(z, (id, label))| {
                let apps = names_in(id);
                LayoutCell { id: id.into(), name: if apps.is_empty() { label.into() } else { apps.join(", ").into() }, x: z.x, y: z.y, w: z.w, h: z.h, selected: !apps.is_empty() }
            })
            .collect()
    });
    g.set_as_preview(LayoutRow { cols: layout.map_or(1, |l| l.cols), rows: layout.map_or(1, |l| l.rows), zones: ModelRc::new(VecModel::from(cells)), ..Default::default() });
    g.set_as_hotkey(current.as_ref().and_then(|c| c.hotkey.as_deref()).map(format_accel).unwrap_or_default().into());
    g.set_as_capturing(st(|s| s.capturing));
    g.set_as_addable(strings(std::iter::once("From your grid…".to_owned()).chain(addable.iter().map(|a| a.1.clone())).collect()));
    let open_apps = open_apps();
    g.set_as_open_apps(strings(std::iter::once("Open right now…".to_owned()).chain(open_apps.iter().map(|a| a.1.clone())).collect()));
    let on_desktop = current.as_ref().is_some_and(|c| apps.iter().any(|e| runner::tile_set(e).as_deref() == Some(c.id.as_str())));
    g.set_as_on_desktop(on_desktop);
    st(|s| {
        s.current = current.map(|c| c.id);
        s.set_ids = sets.into_iter().map(|x| x.id).collect();
        s.layout_ids = std::iter::once(None).chain(layouts.iter().map(|l| Some(l.id.clone()))).collect();
        s.zone_ids = zones.into_iter().map(|z| z.0).collect();
        s.addable = addable.into_iter().map(|a| a.0).collect();
        s.open_apps = open_apps;
    });
}

/// The apps with a window open now, one per program, Launchpad left out.
fn open_apps() -> Vec<(String, String)> {
    let own = std::env::current_exe().ok().map(|p| core_scenes::exe_key(&p.to_string_lossy()));
    let mut out: Vec<(String, String)> = Vec::new();
    for w in crate::win::windowmgr::windows() {
        let Some(exe) = w.exe.filter(|e| !e.is_empty()) else { continue };
        let key = core_scenes::exe_key(&exe);
        // Store apps all run in this host, which can't be started on its own.
        if Some(&key) == own.as_ref() || key.ends_with(r"\applicationframehost.exe") || out.iter().any(|(e, _)| core_scenes::exe_key(e) == key) {
            continue;
        }
        let name = app_sets::app_name(&exe, &w.title);
        out.push((exe, name));
    }
    out.sort_by_key(|a| a.1.to_lowercase());
    out
}

/// Puts a tile that launches the set on the desktop (the top level of the grid).
fn add_to_desktop(app: &Rc<App>) {
    let Some(id) = st(|s| s.current.clone()) else { return };
    let Some(set) = app_sets::load(&app.data_dir).into_iter().find(|x| x.id == id) else { return push(app) };
    let r = app.mutate(|apps| {
        let mut entry = Entry::from_value(serde_json::json!({
            "id": new_uuid(), "kind": "app", "name": set.name, "type": runner::TILE_TYPE, "target": set.id,
            "parentId": null, "pinned": false, "createdAt": time::now_ms(), "lastLaunched": null, "launchCount": 0,
            "color": null, "iconPath": null, "iconIsCustom": false,
        }))
        .expect("an object");
        launchpad_core::layout::place_free(apps, &mut entry, None);
        apps.push(entry);
        Ok(())
    });
    match r {
        Ok(()) => app.notify("App set", &format!("\"{}\" is on your desktop. Click it to launch the set.", set.name)),
        Err(e) => modals::alert(app, &e.to_string()),
    }
    push(app);
}

/// The set's desktop tiles follow its name, and go with it.
fn sync_tiles(app: &Rc<App>, id: &str, name: Option<&str>) {
    let has = app.apps.borrow().iter().any(|e| runner::tile_set(e).as_deref() == Some(id));
    if !has {
        return;
    }
    let r = app.mutate(|apps| {
        match name {
            Some(n) => apps.iter_mut().filter(|e| runner::tile_set(e).as_deref() == Some(id)).for_each(|e| e.set("name", n)),
            None => apps.retain(|e| runner::tile_set(e).as_deref() != Some(id)),
        }
        Ok(())
    });
    if let Err(e) = r {
        modals::alert(app, &e.to_string());
    }
}

/// Changes the set shown and saves it.
fn edit(app: &Rc<App>, f: impl FnOnce(&mut AppSet, &State)) {
    let Some(id) = st(|s| s.current.clone()) else { return };
    let Some(mut set) = app_sets::load(&app.data_dir).into_iter().find(|x| x.id == id) else { return push(app) };
    st(|s| f(&mut set, s));
    if let Err(e) = app_sets::save(&app.data_dir, &set) {
        modals::alert(app, &e.to_string());
    }
    push(app);
}

fn new_set(app: &Rc<App>) {
    let n = app_sets::load(&app.data_dir).len() + 1;
    let set = AppSet { id: new_uuid(), name: format!("App set {n}"), ..Default::default() };
    match app_sets::save(&app.data_dir, &set) {
        Ok(_) => st(|s| s.current = Some(set.id)),
        Err(e) => modals::alert(app, &e.to_string()),
    }
    push(app);
}

fn delete(app: &Rc<App>) {
    let Some(id) = st(|s| s.current.clone()) else { return };
    let Some(name) = app_sets::load(&app.data_dir).into_iter().find(|x| x.id == id).map(|x| x.name) else { return };
    modals::confirm(app, &format!("Delete the app set \"{name}\"? Its apps stay on your grid; its desktop tile goes."), "Delete", true, move |app| {
        match app_sets::remove(&app.data_dir, &id) {
            Ok(_) => sync_tiles(app, &id, None),
            Err(e) => modals::alert(app, &e.to_string()),
        }
        st(|s| s.current = None);
        // Hotkey ids follow the order.
        super::register_set_hotkeys(app);
        push(app);
    });
}

/// A new layout: zones the apps had that it also has stay, the rest get its free zones in order.
fn set_layout(set: &mut AppSet, layout: Option<String>, zones: &[String]) {
    set.layout = layout;
    for i in 0..set.slots.len() {
        if !set.slots[i].zone.as_ref().is_some_and(|z| zones.contains(z)) {
            set.slots[i].zone = None;
            set.slots[i].zone = app_sets::free_zone(set, zones);
        }
    }
}

/// Keys pressed while capturing the set's hotkey: Esc alone cancels.
fn hotkey_key(app: &Rc<App>, text: &str, ctrl: bool, alt: bool, shift: bool, meta: bool) {
    if !st(|s| s.capturing) {
        return;
    }
    if text == char::from(slint::platform::Key::Escape).to_string() && !ctrl && !alt && !shift && !meta {
        st(|s| s.capturing = false);
        return push(app);
    }
    let Some(accel) = accel_from_key(text, ctrl, alt, shift, meta) else { return };
    st(|s| s.capturing = false);
    if let Err(msg) = set_hotkey(app, Some(accel)) {
        modals::alert(app, &msg);
    }
    push(app);
}

/// Saves the set's hotkey and registers it; refused (the old one kept) when it's Launchpad's or another app's.
fn set_hotkey(app: &Rc<App>, accel: Option<String>) -> Result<(), String> {
    let Some(id) = st(|s| s.current.clone()) else { return Ok(()) };
    let sets = app_sets::load(&app.data_dir);
    let Some(set) = sets.iter().find(|x| x.id == id) else { return Ok(()) };
    if let Some(a) = &accel {
        if hotkey::parse(a).is_none() {
            return Err("Couldn't set that hotkey.".into());
        }
        if app.hotkey.borrow().accel().is_some_and(|m| hotkey::same(a, m)) {
            return Err("That's already Launchpad's show/hide hotkey.".into());
        }
        if super::grid_hotkey().is_some_and(|g| hotkey::same(a, &g)) {
            return Err("That's already the grid placer's hotkey.".into());
        }
        if let Some(other) = sets.iter().find(|x| x.id != id && x.hotkey.as_deref().is_some_and(|h| hotkey::same(a, h))) {
            return Err(format!("That's already the hotkey of the app set \"{}\".", other.name));
        }
    }
    let old = set.hotkey.clone();
    let save = |hotkey: Option<String>| app_sets::save(&app.data_dir, &AppSet { hotkey, ..set.clone() }).map_err(|e| e.to_string());
    save(accel.clone())?;
    super::register_set_hotkeys(app);
    if let Some(a) = accel {
        if !super::set_hotkey_registered(&id) {
            save(old)?;
            super::register_set_hotkeys(app);
            return Err(format!("\"{}\" is already in use by another app.", format_accel(&a)));
        }
    }
    Ok(())
}

fn move_set(app: &Rc<App>, delta: i32) {
    let Some(id) = st(|s| s.current.clone()) else { return };
    if let Err(e) = app_sets::move_set(&app.data_dir, &id, delta) {
        modals::alert(app, &e.to_string());
    }
    // Hotkey ids follow the order.
    super::register_set_hotkeys(app);
    push(app);
}

fn launch(app: &Rc<App>) {
    let Some(id) = st(|s| s.current.clone()) else { return };
    // Out of the way of the windows being placed; the result comes as a notification.
    app.hide();
    runner::launch(app, &id, |app, msg| app.notify("App set", &msg));
}

pub fn bind(w: &MainWindow) {
    let g = w.global::<OrganizerState>();
    g.on_as_pick(|i| {
        crate::ui::later(move |app| {
            st(|s| {
                s.current = s.set_ids.get(i as usize).cloned();
                s.capturing = false;
            });
            push(app);
        })
    });
    g.on_as_new(|| crate::ui::later(new_set));
    g.on_as_delete(|| crate::ui::later(delete));
    g.on_as_rename(|t| {
        let t = t.to_string();
        crate::ui::later(move |app| {
            edit(app, |set, _| set.name = t);
            // The name as saved (trimmed), or unchanged if refused.
            if let Some(set) = st(|s| s.current.clone()).and_then(|id| app_sets::load(&app.data_dir).into_iter().find(|x| x.id == id)) {
                sync_tiles(app, &set.id, Some(&set.name));
            }
        });
    });
    g.on_as_layout_picked(|i| {
        crate::ui::later(move |app| {
            let layout = st(|s| s.layout_ids.get(i as usize).cloned().flatten());
            let data = core_layouts::load(&app.data_dir);
            let zones: Vec<String> = layout.as_ref().and_then(|id| data.layouts.iter().find(|l| &l.id == id)).map_or(vec![], |l| l.zones.iter().map(|z| z.id.clone()).collect());
            edit(app, |set, _| set_layout(set, layout, &zones));
        })
    });
    g.on_as_zone(|row, zi| {
        crate::ui::later(move |app| {
            edit(app, |set, s| {
                if let (Some(slot), Some(z)) = (set.slots.get_mut(row as usize), s.zone_ids.get(zi as usize)) {
                    slot.zone = Some(z.clone());
                }
            })
        })
    });
    g.on_as_remove(|row| {
        crate::ui::later(move |app| {
            edit(app, |set, _| {
                if (row as usize) < set.slots.len() {
                    set.slots.remove(row as usize);
                }
            })
        })
    });
    g.on_as_add(|i| {
        crate::ui::later(move |app| {
            edit(app, |set, s| {
                // The list starts with its "Add an app…" prompt.
                if let Some(item) = s.addable.get((i as usize).wrapping_sub(1)) {
                    let zone = app_sets::free_zone(set, &s.zone_ids);
                    set.slots.push(Slot { item: item.clone(), zone, ..Default::default() });
                }
            })
        })
    });
    g.on_as_add_open(|i| {
        crate::ui::later(move |app| {
            edit(app, |set, s| {
                // The list starts with its "Open right now…" prompt.
                if let Some((exe, name)) = s.open_apps.get((i as usize).wrapping_sub(1)) {
                    let zone = app_sets::free_zone(set, &s.zone_ids);
                    set.slots.push(Slot { zone, path: Some(exe.clone()), name: Some(name.clone()), ..Default::default() });
                }
            })
        })
    });
    g.on_as_add_desktop(|| crate::ui::later(add_to_desktop));
    g.on_as_launch(|| crate::ui::later(launch));
    g.on_as_move(|d| crate::ui::later(move |app| move_set(app, d)));
    g.on_as_hotkey_capture(|| {
        crate::ui::later(|app| {
            st(|s| s.capturing = true);
            push(app);
        })
    });
    g.on_as_hotkey_clear(|| {
        crate::ui::later(|app| {
            if let Err(msg) = set_hotkey(app, None) {
                modals::alert(app, &msg);
            }
            push(app);
        })
    });
    g.on_as_hotkey_key(|t, c, a, s, m| {
        let t = t.to_string();
        crate::ui::later(move |app| hotkey_key(app, &t, c, a, s, m));
    });
    g.on_as_close(|| {
        crate::ui::later(|app| {
            st(|s| {
                s.open = false;
                s.capturing = false;
            });
            push(app);
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_layout_keeps_zones_it_has_and_fills_the_rest_in_order() {
        let mut set = AppSet {
            slots: vec![
                Slot { item: "a".into(), zone: Some("right".into()), ..Default::default() },
                Slot { item: "b".into(), zone: Some("gone".into()), ..Default::default() },
                Slot { item: "c".into(), ..Default::default() },
            ],
            ..Default::default()
        };
        let zones: Vec<String> = ["left", "center", "right"].map(String::from).to_vec();
        set_layout(&mut set, Some("thirds".into()), &zones);
        let got: Vec<Option<&str>> = set.slots.iter().map(|s| s.zone.as_deref()).collect();
        assert_eq!(got, [Some("right"), Some("left"), Some("center")]);
    }
}
