# Launchpad 1.3: what's left

Written 2026-11-18, at the 1.3.0 release. Plan and history: `RUST_PORT_PLAN.md`.
The flow from here: you test 1.3.0 → bugs go under "Bugs found in 1.3.0" → we fix them and the rest of this list → release 1.3.1, which is also the test of the in-app updater.

## 1. Your tests on 1.3.0

Back up `%APPDATA%\launchpad` first (copy the folder somewhere). Each item is a row of `.claude/skills/test-launchpad/features.md`; these are the ones a test can't drive without your real keyboard, mouse, controller or install.

- [ ] **Install over 1.2.2.** Run `Launchpad-Setup-1.3.0.exe` (UAC prompt). It should close 1.2.2, replace it in `C:\Program Files\Launchpad`, and start 1.3. Then check:
  - [ ] your apps, islands, layouts, scenes, Media library and settings are all there
  - [ ] the look carried over (theme, accent, wallpaper, bar layout, tray order)
  - [ ] "Start with Windows" is still on if it was (Settings → General), and Launchpad starts after a sign-out/in
  - [ ] the hotkey works
  - [ ] Apps & Features shows one Launchpad, version 1.3.0
- [ ] **X2** the hotkey shows the window from another app and hides it when it has the focus
- [ ] **X5** left-clicking the tray icon toggles the window; the tray menu works
- [ ] **X10** hiding Launchpad gives the keyboard back to the app you were in
- [ ] **F1–F5** drag files, folders, shortcuts and programs in from Explorer (Alt while dropping adds a link)
- [ ] **Organizer:** hover a panel zone (O7); auto-hide reveal at the top edge (O8); a real fullscreen game or video hides the panel (O9); drag a window to the top and drop it on a zone (O10); the grid hotkey and rebinding it (O12, O13); the scenes menu closes on an outside click (S7); rearrange or unplug a display (O19, O20); an elevated (admin) window (O21); restarting Explorer (O22)
- [ ] **Media:** the hotkey toggles Media (M1); art from a dropped file, a real web address and a too-large image (M9); with a controller: move, A, B, LB/RB, and remap a button in Settings → Controller (M11, M12). Controller maps reset to defaults once (1.2's were keyed by Chrome's pad ids); the dead zone carries over.
- [ ] **Uninstall** (only if you want to try it; reinstall afterwards): leaves `%APPDATA%\launchpad` and nothing else
- [ ] Anything else you use day to day that looks or behaves differently from 1.2.2

## 2. Bugs found in 1.3.0

(Add them here, or tell me and I will.)

- [x] **Top bar visual bugs:** the window flashed white each time it was shown (now kept hidden until its first frame is drawn, `win/cloak.rs`), and showing it again after hiding could hang (a deadlock reading our own window's title, fixed in `windowmgr`).

## 3. Before or with 1.3.1

- [x] Fix the bugs above.
- [x] **Exe icon:** embedded as resource 1 (`crates/app/launchpad.rc`); the tray, notifications, shortcuts and Apps & Features read it from the exe. The installer no longer ships `build\icon.ico` and removes 1.3.0's copy.
- [x] **Icons in every window:** every Launchpad window gets the big and small icon when it's first shown.
- [x] **Icon search for apps without one:** Edit App → Search Icons… searches for the app's name (or your own words) and shows pictures to pick from. Sources: Wikimedia Commons (logos, no key) and SteamGridDB (game icons, with a free API key in Settings → Icons & privacy). Not Google: it has no free image-search API, and scraping its results pages breaks and is against its terms.
- [x] **Steam in Media mode:** Add → Steam library imports installed games with Steam's own art, launching each game's exe directly (or `steam://rungameid` when no exe is found). Already-imported games are skipped.
- [x] **Quiver Launcher in Media mode:** Add → Quiver Launcher, the same way.
- [x] **Portable release:** `Launchpad-<version>-portable.exe` is attached to the release. Its updater opens the release page instead of installing.
- [x] **Release 1.3.1 and test the updater** (installer confirmed working): 1.3.0 → Settings → Backup & updates finds 1.3.1 → Download & Install → UAC prompt → Launchpad comes back as 1.3.1. Also the startup notification with "Notify me when an update is available" on.
- [ ] Check that 1.2.2 doesn't offer 1.3 (its Check for updates shows an error, which its Settings note explains). Only testable on a PC still on 1.2.2.
- [x] Add island and app right-click menus are longer than needed: they're Launchpad's own compact menu now (keyboard works too).
- [x] Overall font is kind of small: Settings → Appearance → Interface size (100–175%). Media also scales with the screen's height.
- [x] **ScreenScraper support for Media (1.3.2):** Customize art → Find Art Online and the Steam/Quiver imports ask ScreenScraper first (console games by their ROM file, PC games by name), then SteamGridDB. Settings → Icons & privacy has the user's account and a developer login.
  - [ ] **Needs a developer id to work:** ask for one on ScreenScraper's forum, then either add repo secrets `SCREENSCRAPER_DEVID` and `SCREENSCRAPER_DEVPASSWORD` (the release build bakes them in) or type it into Settings.
  - [x] A wrong login or a used-up daily quota shows as "Nothing found online"; say which it was. (1.3.3)
  - [ ] Finding art for a whole library at once (now one game at a time).
- [x] Other database support: SteamGridDB (covers, banners, logos, icons; free key). Customize art → Find Art Online, and imports use it for games without art.
- [x] Media mode looks better: a bigger home hero (logo or large title over the art with fades), a 2×2 Add menu.
- [x] Image quality in Media: small art is now upscaled with a smooth filter instead of stretched.

## 3b. Fixed in 1.3.2

- [x] Auto-detect icon: an exe with only small icons (PokeMMO) came back as a small picture in a big empty square; it's cut out and scaled up now.
- [x] Media: the title area has a fixed height, so moving between games (logo, text title or a logo still loading) no longer moves the rows below.

## 3c. In 1.3.3

- [x] Media: the hero shows no title while a game's logo is still loading (instead of the text, then the logo); the logos of the games either side are decoded ahead; full-screen backdrops leave the art cache first, so logos and tiles stay.
- [x] Media: Add → Epic Games (starts through Epic, which signs games in) and Add → GOG (GOG Galaxy and GOG installers, from the registry and each game's goggame-<id>.info).
- [x] Grid: the hover edit button (top-right circle) works: it stayed blank (the ✎ glyph isn't in the UI font) and vanished as the pointer reached it. Now a drawn pencil that opens Edit.
- [x] Settings → Icons & privacy → Test login: signs in to ScreenScraper and says whose account and how much of today's limit is used, or why not (a missing developer id included). An account with no developer id is tried now instead of Media saying to sign in.
- [x] Organizer panel: turned white with only its title ("Launchpad organizer panel") and lost its icons, mostly on the second display. Windows painted its old-style title bar over it on activation changes (the panel's clip region turns off the themed frame); the panel now skips frame painting and redraws whenever it's shown.
- [ ] Test on a PC with Epic and GOG games installed.
- [ ] Your own ScreenScraper account with Test login: if it says a developer id is needed, ask for one on ScreenScraper's forum and add the repo secrets (section 3).

## 3d. In 1.3.4 (plan: `docs/v1.3.4-outline.md`)

- [x] Settings → Backup & updates → Data folder: the default folder, next to the exe (portable), or any folder (network and cloud drives too). First run asks; changing it offers to copy the data over; a folder that can't be reached at start asks for another instead of starting empty.
- [x] Settings → Appearance: turn off the edit button that shows when hovering over an app.
- [x] Organizer panel: clicking a layout opens a bigger picker; click a zone to put the window there.
- [x] Media: no more getting stuck after scrolling Customize to the bottom and going back; the + button is centred.
- [x] Settings wording pass.
- [x] Media: Find Art Online fills icons (SteamGridDB) and screenshots (ScreenScraper) too.
- [x] Media: folders. A game's Customize puts it in one or more folders; each folder is a row on Home. Settings → Library → Folder order sets the rows' order.
- [x] Media: Settings → Library shows Home as a list with icons.
- [x] App sets: apps from the grid that open together, each in a zone of a layout on the main display. Settings → Window organizer → Edit App Sets… makes them (with a preview of the layout, a hotkey each, and their order); the organizer panel's scenes button and the hotkey launch them. A setting picks what happens to apps already open: close and reopen them (default), or use their windows.
- [ ] Your tests: Find Art Online for icons and screenshots with your SteamGridDB and ScreenScraper keys; moving your real data folder (back it up first) to a custom folder and a network or cloud drive.
- Not done: dragging to reorder folders and sets (Move up / Move down buttons instead: Media is driven by a controller, and the set list is a dropdown).

## 4. Phase 7: cut-over (after 1.3.1 is settled)

- [ ] Full parity pass: every row of `features.md` on 1.2.2 and 1.3 side by side; fix or write down each difference.
- [ ] Budgets in `RUST_PORT_PLAN.md` §2 not measured yet: cold start to window (≤ 150 ms), hotkey to visible (≤ 50 ms), tray widget actions (≤ 20 ms), main window with 200 items and a wallpaper, Media open with art (≤ 80 MB).
- [ ] 24-hour soak with the organizer on: memory stays flat; no panel space left behind after quit, kill or crash.
- [ ] Delete the Electron tree (`main.js`, `lib/`, `renderer/`, preloads, `scripts/`, `package*.json`, `test/`) and the npm job in `.github/workflows/test.yml`.
- [ ] Rewrite `CODEBASE_SUMMARY.md` and the README's build section for the Rust build.

## 5. Decisions still open

- [ ] **Licence:** Slint's royalty-free licence (the "Made with Slint" line in Settings → About is what it asks for, and it is there), or make the repo GPLv3.
- [ ] **Install scope:** the installer is per-machine only (Program Files, UAC on every install and update), matching how 1.2.2 is installed here. Keep that, or offer per-user too?

## 6. Known limits, kept on purpose (each has a `shortcut:` note in the code)

Upgrade one only if it shows up in use.

- Dates in the grid are always US format (`grid_logic.rs`); 1.2 followed the system locale.
- Name sorting uses simple lower-cased order in a few places instead of full locale collation (`store.rs`, `modals.rs`, `scan.rs`).
- Wi-Fi uses the first adapter only (`wifi.rs`).
- Unavailable-network-path checks run on the UI thread at refresh (`grid.rs`), as in 1.2; a dead network share can stall it.
- Backup import copies stored files on the UI thread (`settings.rs`).
- The exe is 13.46 MiB (1.3.4) against an original 12 MiB goal; the gate is 14 MiB, the installer's 6 MiB (raised for 1.3.4). Getting under 12 would mean patching Slint's text stack (see `RUST_PORT_PLAN.md`, Phase 6).
