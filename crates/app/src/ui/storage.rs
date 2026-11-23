//! The data folder (launchpad_core::storage): picking it on first run, a
//! custom folder that can't be reached at launch (ui/storage.slint), and
//! Settings → Backup & updates → Data folder.
use super::modals::{alert, confirm};
use super::{hwnd_of, App, StorageWindow};
use crate::win::{dialogs, instance};
use launchpad_core::storage::{self, Location};
use launchpad_core::{Error, Result};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The data folder to start with; None if the user chose Quit.
pub fn startup_dir() -> Result<Option<PathBuf>> {
    let (def, exe, pointer) = (instance::default_dir(), instance::exe_dir(), instance::storage_pointer());
    let saved = storage::read(&pointer);
    let mut loc = match &saved {
        Some(l) => l.clone(),
        // 1.3.3 and before: the data is already in the default folder.
        None if storage::has_data(&def) => Location::Default,
        None => match first_run(&def, &exe)? {
            Some(l) => l,
            None => return Ok(None),
        },
    };
    loop {
        let dir = loc.dir(&def, &exe);
        if usable(&loc, &dir) {
            if saved.as_ref() != Some(&loc) {
                if let Err(e) = storage::write(&pointer, &loc) {
                    eprintln!("Saving {}: {e}", pointer.display());
                }
            }
            return Ok(Some(dir));
        }
        loc = match ask(|w| {
            w.set_mode("unreachable".into());
            w.set_missing_path(dir.to_string_lossy().as_ref().into());
        })?
        .as_str()
        {
            "retry" => loc,
            "default" => Location::Default,
            "pick" => match dialogs::open_folder(None, None)? {
                Some(p) => Location::Custom(p),
                None => loc,
            },
            _ => return Ok(None),
        };
    }
}

/// Whether Launchpad can keep its data in `dir`. A custom folder must already
/// be there: one on a drive that isn't connected is never made empty.
fn usable(loc: &Location, dir: &Path) -> bool {
    let there = match loc {
        Location::Custom(_) => dir.is_dir(),
        _ => fs::create_dir_all(dir).is_ok(),
    };
    let probe = dir.join(".launchpad-write-test");
    there && fs::write(&probe, b"").is_ok() && fs::remove_file(&probe).is_ok()
}

fn first_run(def: &Path, exe: &Path) -> Result<Option<Location>> {
    let custom = Rc::new(RefCell::new(None::<PathBuf>));
    let c = custom.clone();
    let answer = ask(|w| {
        w.set_mode("setup".into());
        w.set_selected(if instance::portable() { 1 } else { 0 });
        w.set_default_path(def.to_string_lossy().as_ref().into());
        w.set_exe_path(exe.join(storage::BESIDE_EXE).to_string_lossy().as_ref().into());
        let weak = w.as_weak();
        w.on_choose_folder(move || {
            let Some(w) = weak.upgrade() else { return };
            match dialogs::open_folder(hwnd_of(w.window()), None) {
                Ok(Some(p)) => {
                    w.set_custom_path(p.to_string_lossy().as_ref().into());
                    w.set_selected(2);
                    *c.borrow_mut() = Some(p);
                }
                Ok(None) => {}
                Err(e) => eprintln!("Folder picker: {e}"),
            }
        });
    })?;
    Ok(match answer.as_str() {
        "continue:0" => Some(Location::Default),
        "continue:1" => Some(Location::BesideExe),
        "continue:2" => custom.borrow().clone().map(Location::Custom),
        _ => None,
    })
}

/// Shows the window as `setup` makes it and runs until a button (or the
/// close box: "quit"). "continue" comes back as "continue:<selected>".
fn ask(setup: impl FnOnce(&StorageWindow)) -> Result<String> {
    let w = StorageWindow::new().map_err(|e| Error::msg(format!("Starting the UI: {e}")))?;
    setup(&w);
    let answer = Rc::new(RefCell::new("quit".to_string()));
    let (a, weak) = (answer.clone(), w.as_weak());
    w.on_done(move |what| {
        let Some(w) = weak.upgrade() else { return };
        *a.borrow_mut() = if what == "continue" { format!("continue:{}", w.get_selected()) } else { what.to_string() };
        let _ = w.hide();
    });
    w.run().map_err(|e| Error::msg(format!("The event loop failed: {e}")))?;
    let answer = answer.borrow().clone();
    Ok(answer)
}

/// Settings' list: 0 default, 1 next to the exe, 2 custom. None when
/// `--user-data-dir` chose the folder (a test copy): the setting is off.
pub fn current(app: &App) -> Option<i32> {
    if instance::user_data_dir(&std::env::args().collect::<Vec<_>>()).is_some() {
        return None;
    }
    let (def, exe) = (instance::default_dir(), instance::exe_dir());
    Some(storage::read(&instance::storage_pointer()).filter(|l| storage::same_dir(&l.dir(&def, &exe), &app.data_dir)).unwrap_or(Location::Default).index())
}

/// Settings → Data folder changed to `i` (2 = pick a folder): copies the data
/// there, or switches to what's already there, then restarts.
pub fn change(app: &Rc<App>, i: i32) {
    let (def, exe) = (instance::default_dir(), instance::exe_dir());
    let loc = match i {
        0 => Location::Default,
        1 => Location::BesideExe,
        _ => match dialogs::open_folder(app.hwnd(), None) {
            Ok(Some(p)) => Location::Custom(p),
            Ok(None) => return app.refresh(),
            Err(e) => return alert(app, &e.to_string()),
        },
    };
    let (to, from) = (loc.dir(&def, &exe), app.data_dir.clone());
    if storage::same_dir(&to, &from) {
        return app.refresh();
    }
    if !usable(&loc, &to) {
        app.refresh();
        return alert(app, &format!("Launchpad can't save to {}. Choose a folder you can write to.", to.display()));
    }
    let (t, f) = (to.display().to_string(), from.display().to_string());
    // The list shows the new choice until one of these is answered.
    app.refresh();
    if storage::has_data(&to) {
        let msg = format!("{t} already has Launchpad data. Switch to it?\n\nLaunchpad restarts with the apps and settings saved there. Your current data stays in {f}.");
        confirm(app, &msg, "Switch and Restart", false, move |app| commit(app, &loc));
    } else {
        let msg = format!("Copy your apps, settings and stored files to {t} and use that folder from now on?\n\nLaunchpad restarts when it's done. The copy in {f} is kept as it is.");
        confirm(app, &msg, "Copy and Restart", false, move |app| {
            // shortcut: copies on the UI thread (the window waits); a thread if large stored files make it slow.
            if let Err(e) = storage::copy_data(&from, &to) {
                return alert(app, &format!("Couldn't copy your data to {}:\n{e}\n\nLaunchpad keeps using {}.", to.display(), from.display()));
            }
            commit(app, &loc);
        });
    }
}

fn commit(app: &Rc<App>, loc: &Location) {
    match storage::write(&instance::storage_pointer(), loc) {
        Ok(()) => app.relaunch(),
        Err(e) => alert(app, &format!("Couldn't save the new data folder:\n{e}")),
    }
}
