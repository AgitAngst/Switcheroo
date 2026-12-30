# Switcheroo Changelog

Every version of the program is described here in a detailed section in the commit
that bumps the version (owner's rule, 15.12.2026).

## 1.3.2 — 31.12.2026

### Opening links in Firefox on Windows

- When you choose Firefox without assigning a profile, Switcheroo now sends
  a validated HTTP or HTTPS address directly to `firefox.exe -url` as one
  argument. Firefox chooses the profile. The address keeps its path, query
  and fragment, and Switcheroo never sends it a second time automatically.
- Launch Firefox with no arguments when the picker has no address. Previously
  the Windows handler received `-osint -url` without a value and could exit
  immediately with code 127.
- Keep the picker open if the newly started Firefox process reports an error
  within 300 ms. Show the exit code with **Retry** and **Choose another**.
  A failed attempt does not update recent choices or save a site rule.
  A successful handoff to an existing Firefox window can still exit with 0.
- Ignore repeated confirmation during the check. A new link sent to the
  picker takes precedence over the pending result. Switcheroo also handles
  links received while it saves the previous successful choice.
- Limit the new command to the standard Firefox Windows handler. Keep existing
  arguments for explicit profiles, private windows, containers, local files,
  custom commands and other browsers.
- In the GPUI picker, show “Could not start the browser” if a launch fails
  with no address. Starting without an address leaves the decision journal
  and recent choices untouched.

## 1.3.1 — 27.12.2026

### Browser picker

- Fixed the private browsing mask losing its eye cutouts on the selected
  browser or profile, including the first browser when the picker opens.
  The cutouts now use the opaque color of the highlighted row in both
  light and dark themes. Private launch behavior and shortcuts are unchanged.

## 1.3.0 — 26.12.2026

### Browser picker

- Show the profile passed to the browser beside its name, even with the
  group collapsed. Show a configured container alongside its parent. Leave
  the profile name out when the browser chooses the profile itself.
- Highlight the selected row and its number key. Connect nested rows with
  guide lines and keep the number, private launch and expand controls aligned.
  Move profile identifiers to tooltips. Arrow-key scrolling now counts each
  visible choice once, including profiles and containers. Tabbing to a row
  updates both the keyboard selection and the preview.
- Add Search and a pin to the header. The pin reflects the window's
  always-on-top state. Ctrl+F, Ctrl+K, F1 and the existing launch keys still work.
- Preview the site or folder and the exact browser, profile and container
  that will be saved. A separate info button explains the scope without
  changing the switch. An empty search has no destination preview and Enter
  cannot open a previously selected, filtered-out browser.

### Settings and rules

- Show the version in the settings header. Return to the original picker
  with **Back to picker** or Esc when settings were opened from the picker.
  Restore focus on repeated visits and use saved browser order, visibility
  and profile changes without opening the link again. A refresh also picks
  up renamed profiles when the settings file itself has not changed.
- Move browser and site rule ordering to **More → Move up / Move down**.
  Disable moves beyond the list ends and keep deletion behind confirmation.
  Account for separators when mapping menu items to actions.
- Click a site rule's text to edit it. Show its action, destination and
  source condition separately. A blocked rule has no launch destination;
  a protocol rule shows the app instead of a missing browser warning.
  Pressing Tab to focus a rule keeps the list and window size stable.
  Dismiss pending tooltips when opening a row menu or the rule editor.
- Show the draft action and destination above the editor buttons, using
  the same rule data as Save. Resolve profile and container names in
  folder rules and flag missing destinations without exposing internal paths.
  Align switches and actions with the site or folder heading at each text
  size, leaving the full line below for the destination and folder scope.
  Rules set to **Default** reflect the current browser settings and keep
  following changes to the assigned profile or container.
  Preserve a missing profile or container when editing other rule fields.
  Keep an explicit Firefox profile selected even if it is the only one left.
  Selecting the same profile again keeps its selected container.
  Include destination selectors and the remaining fields in the editor's
  keyboard navigation. Arrow keys move one item at a time in open menus
  and skip unavailable actions. Esc dismisses the dropdown first.
- Fix focus and cancellation in the removal confirmation. The message now
  also covers rules that block a site or ask which browser to use.
- Fit both editors within the dialog frame and apply the executable selected
  with **Browse…** to the custom browser command field.

The changes apply to the main Windows GPUI interface in English and Russian.
The settings format, routing, launch arguments and optional egui build are unchanged.

### Verification and documentation

- Keep the window handle and position-saving code in the Windows view.
  The picker now uses the same helper for explicit and system window closes.
- Cover profile and container labels, missing destinations, menu navigation,
  returning from settings and both languages of the remember-card help in tests.
- Verify that the profile shown on the collapsed row and remember card
  matches the saved rule and the Firefox profile that receives the link.
- Update the demo screenshots and document the GPUI screenshot commands.

## 1.2.1 — 24.12.2026

### Firefox launch on Windows

- Fix a silent exit when clicking Firefox with a default profile set in
  Switcheroo, picking a profile directly or following a profile rule.
  Firefox rejected the combination of `-osint` and `--profile` before
  opening a window. Pass the profile path and URL as separate arguments.
- Pass private links directly to `-private-window`, including when a
  profile is selected. Keep the standard Windows `-osint -url` command
  for ordinary links without a profile override.
- Add regression tests for profile paths containing spaces, private windows,
  empty addresses, ordinary Firefox links and other executables.

## 1.2.0 — 21.12.2026

### Picker

- Show an external-link glyph while a site icon is unavailable and a file
  glyph for local files. Keep the address in place as the icon loads.
- Align the number, private launch and expand actions of nested profiles
  and containers with their browser. Measure status labels before fitting
  profile paths so long paths cannot cover the private launch action.
  The row tooltip retains the full profile identifier.

### Settings

- Show the browser status or executable filename under its name. Hover
  over the text to see the complete path, including when a status is shown.
- Add tooltips for site and folder rule destinations. Space browser and
  rule rows evenly on both sides of dividers.
- Separate appearance controls from dividers and remove redundant dots
  from section navigation. Selection keeps its accent bar and heavier text.

These changes apply to the GPUI interface. Existing settings, browser
launch behavior, keyboard shortcuts and the optional egui build are unchanged.

## 1.1.3 — 21.12.2026

Firefox profile discovery fix: profiles created in the new Firefox profile
manager (Profile Groups) that are missing from `profiles.ini` are now
visible in Switcheroo. No behaviour, commands, settings-file or layout
change beyond this discovery; no new dependencies.

### Fixed

- Firefox/Zen/Waterfox discovery (`discover_firefox` in `src/profiles.rs`,
  shared by the GPUI and egui builds) now also reads the Profile Groups
  SQLite database for the `StoreID` carried by a `profiles.ini` entry
  (`<Firefox root>\Profile Groups\<StoreID>.sqlite`, table
  `Profiles(path, name)`; paths relative to the Firefox root) and merges
  its rows with the `profiles.ini` list without duplicates by normalised
  profile path. A profile present only in the database appears in the
  picker and in settings; a shared profile keeps its existing identity
  (id), so saved defaults, rules, remembered choices and hidden-profile
  settings keep pointing at the same profile, its display name is taken
  from the database when non-empty, and its native-default selection,
  containers and `--profile <path>` launch arguments work as before.
- The database is read read-only through the Windows system
  `winsqlite3.dll`, loaded only from System32 (no new crates, no bundled
  SQLite, no hand-written parser): opening uses a `mode=ro` URI with a
  short busy timeout, so the file is never created and profiles/settings
  are never modified; a WAL database is read without checkpointing (with
  an `immutable=1` fallback that ignores the WAL when the plain read-only
  open fails). Database size, row count and path/name lengths are capped.
  When the DLL or the database is unavailable, busy or corrupt, discovery
  silently falls back to the previous `profiles.ini`-only list.
- `StoreID` and database paths are validated before use: only
  `[A-Za-z0-9_-]` store ids (≤ 64 chars) open a database file, and only
  relative paths that stay inside the Firefox root are merged —
  absolute, drive/UNC and `..`-escaping paths are discarded. With several
  `Install*` sections, only the databases of the profiles selected for
  the current installation are read.

### Verification

- On the PC: unit tests on invented data — `StoreID` parsing/validation,
  merge deduplication and database-name uptake, unsafe-path rejection,
  and the native-default preservation; a real SQLite database created in
  a temporary folder by the same system `winsqlite3` verifies the merged
  discovery end to end (shared profile not duplicated, database-only
  profile listed with its containers, launch resolved to
  `--profile <path>`), plus missing/corrupt-database fallbacks.
  On the PC: `checks.py all` — `fmt`, tests (368 library + 390 in each
  GPUI bin harness, 2 ignored) and `clippy -D warnings` green; the Linux
  zig clippy step fails with E0463 (no musl std installed — same as
  1.1.0–1.1.2), so non-Windows paths remain unverified on this machine.
  The egui fallback binary also compiles with the shared discovery
  (`cargo check --features egui-ui`).
- Live call on the development PC without launching a browser: the fixed
  discovery returns 3 Firefox profiles (2 from `profiles.ini` plus 1 only
  in the Profile Groups database) and every profile resolves to
  `--profile <path>` arguments (verified by an ignored live test that
  prints counts only — no profile names or paths are logged).
- Limits: on non-Windows builds discovery stays `profiles.ini`-only; a
  profile recorded only in an uncheckpointed WAL whose `-shm` is not
  readable can be missed by the `immutable` fallback (the plain
  read-only open is tried first).

## 1.1.2 — 21.12.2026

Keyboard and screen-transition fixes in the GPUI windows, from the live
3.2/3.3 verification of 21.12.2026 (demo picker crashes on the settings
gear, F1 desync, focus loss after returning from settings, and a reported
Tab crash in an isolated real profile). No behaviour, commands, settings
file or layout change beyond these fixes; no new dependencies.

### Fixed

- Demo picker → settings via the header gear no longer panics or crashes:
  activation (Tab to the gear, then Space/Enter — and the same button-click
  path for the mouse) runs inside the picker's update, and the demo branch
  of `RootView::open_settings` used to read the picker entity at that
  moment (“cannot read PickerView while it is already being updated”;
  fail-fast on Space in the release build). The language/theme/zoom
  presentation is now snapshotted in `RootView` when a picker is created
  (`presenter_of`) and `open_settings` never reads the picker. The live
  branch never read it and is unchanged.
- Returning from settings to the picker via the “Choose a browser” back
  arrow restores the picker's initial focus (the picker root in the normal
  showing): Esc and arrows work immediately after returning, with no extra
  click; repeated picker → settings → picker cycles keep working.
- `F1` pinning is synchronised with the real window style from the first
  press: the picker window is created always-on-top (intended initial
  behaviour, unchanged), `PickerState` now starts with `pinned = true` to
  match, and the F1 handler toggles from the actual `WS_EX_TOPMOST` style
  of the window where it can read it. Previously the first F1 was a no-op
  (it re-applied the already-set topmost) and unpinning took two presses.
- The reported Tab crash in the isolated real profile could not be
  reproduced: on the 1.1.1 release exe and on a debug build, full Tab
  cycles (60 presses, repeated gear passes) in the isolated profile
  completed with an empty stderr; Windows Error Reporting shows no crash
  event for that run's PID, while the BEX64 events of those minutes belong
  to other processes (the gear-activation attempts). No code change was
  made for Tab; the panic is not masked anywhere.
- The GPUI binary test harness is enabled (`test = false` removed from
  the two GPUI bin targets) so the bin's unit tests run under
  `cargo test`: regression tests cover the starting `pinned` state, the
  F1 toggle from the actual topmost value, and the presenter snapshot.

### Verification

- On the PC: `checks.py all` — `fmt`, tests (362 library + 384 in each
  GPUI bin harness, 1 ignored) and `clippy -D warnings` green; the Linux
  zig clippy step fails with E0463 (no musl std installed — same as
  1.1.0/1.1.1; with `zig` added to PATH it reaches the same missing-std
  error, so Linux paths remain unverified this machine).
- Live rerun with synthetic SendInput (own window only, foreground PID
  checked before every input, screenshots and stderr per step) on a debug
  build of this code copied to scratch (the final release binary is built
  from main after review): demo — gear via Space and via Enter opens
  settings with empty stderr, back arrow returns with picker focus, Esc
  closes; F1 three times toggles `WS_EX_TOPMOST` from the first press
  (true → false → true → false); search Ctrl+F (Latin, Ctrl+A, Cyrillic,
  clear, Esc), F2 edit with Esc-cancel and Enter-confirm, settings rule
  editor type-and-Esc-cancel (rule count unchanged). Isolated real
  profile (scratch `LOCALAPPDATA`, `check_updates=false`, loopback URL):
  Tab to the gear, Space into settings, back arrow, Esc closes; the real
  `settings.json` hash is unchanged. Remaining limit: synthetic *mouse*
  clicks on the gear did not reach the window in this session (another
  window kept stealing the foreground between the check and the click, so
  the click would have landed elsewhere; attempts were stopped rather
  than clicking foreign windows) — the button's click handler itself is
  proven by the Space/Enter and UIA paths, which drive the same handler.

## 1.1.1 — 21.12.2026

Dependency maintenance, no behaviour change: the GPUI kit pin moves from a
pre-release revision to the first published GPUI kit line. Windows behaviour,
commands, the settings file and window layout are unchanged.

### Changed

- `anvil-gpui` 0.1.1 (`rev = c5eb47f…`, 15.12.2026) → 0.2.0
  (`tag = "gpui-kit-v0.2.0"`, commit `5b856fe…`) — the first public GPUI kit
  release of Anvil (21.12.2026), pinned in the `tag` form upstream documents
  for consumers. `Cargo.lock` changes in exactly this one entry: a plain
  `cargo update -p anvil-gpui` also re-unified `windows-sys` versions across
  unrelated packages, so the lock was edited minimally instead and verified
  with `cargo tree --locked` (the crate's dependency list is unchanged:
  `gpui`/`gpui_platform` remain `=0.3.0` inside the kit).
- The library delta between the pins is small and additive: `bootstrap.rs`
  drops two `let _ =` in the window-failed-to-open path (signatures and the
  quit-instead-of-hanging behaviour are the same), and `input.rs` adds an
  opt-in password mode for `TextInput` plus IME/clipboard corrections in that
  path. No public item was removed or renamed; Switcheroo has no password
  fields and adopts none of the new API. No new dependencies and no new
  `anvil-gpui` features (`serde`/`wallpaper` stay off).
- The egui fallback pins are deliberately unchanged: `anvil-ui`, `anvil-d3d`
  and `anvil-update` stay on `db9946e…` (the published `kit/i18n-dict` tip).
  Neither `gpui-kit-v0.2.0` nor `kit-v1.1.0` carries `lang::Dict`/`plural` or
  the `*_ext` modules the egui code uses, so moving them would break the
  fallback build; upstream's own guide says egui clients may stay on their
  `kit-v*` line. The GPUI update path likewise stays on the local
  `src/updater` (WinHTTP) from 1.1.0 — the tag's optional external
  `anvil-update` is not adopted.

### Verification

- 362 tests passed (1 ignored), `fmt` and `clippy -D warnings` green on the
  PC (`checks.py all`); the Linux/zig clippy step failed with E0463 — the
  `x86_64-unknown-linux-musl` std is not installed on this machine (same as
  1.1.0; installing it would use a forbidden disk). The kit's own input tests
  on the new pin passed (25: IME repeat/commit, Ctrl+X/C/V, password paths).
- All 40 screenshots (10 scenes × light/dark × RU/EN, picker and settings)
  are byte-identical before and after the pin change, taken with the physical
  cursor parked in the corner (an earlier after-run differed only by a hover
  tooltip over the remember card). Release exe rebuilt: 8,656,896 bytes
  (+1,536 vs 1.1.0); `--version` prints `switcheroo 1.1.1`.
- Egui fallback parity restored in this version: the `egui-ui` build has been
  broken since 1.1.0 (`src/main.rs` never declared the `winhttp` module that
  `favicon.rs` uses via `crate::winhttp`). The egui binary now connects the
  existing module directly (`mod winhttp;` with a targeted
  `#[allow(dead_code)]` for the updater-only items; re-exporting
  `switcheroo::winhttp` from the library does not work because the module's
  items are `pub(crate)`). No behaviour, API, dependency or version change.
  `cargo check`/`test --features egui-ui --locked` are green (508 passed);
  `cargo fmt --check` is green. The default release binary is unaffected
  (the fix touches only the egui binary target) and still prints
  `switcheroo 1.1.1`.
- Not verified live: typing into the demo picker/settings with synthetic
  keyboard input (focus automation in this session was unreliable; the demo
  window opens and closes cleanly, its UIA tree enumerates 26 buttons with
  accessible names, but a synthetic Invoke on the header gear did not visibly
  switch to settings) and the picker → settings → picker live sequence —
  both remain the owner's live acceptance.

## 1.1.0 — 17.12.2026

Release-size optimisation: the Windows exe shrinks from 28,282,880 bytes (1.0.18) to
8,655,360 bytes (~8.25 MiB). No user-visible behaviour, commands, settings file or window
layout changes — the same GPUI picker and settings, the same update flow and asset names
(`switcheroo-<version>-windows-x64.zip` + `SHA256SUMS`).

### Changed

- `[profile.release]` in `Cargo.toml` is tuned for size: `opt-level = "z"`, fat LTO,
  `codegen-units = 1`, `panic = "abort"`, `strip = true`. This alone took the exe from
  ~27 MiB to ~10.4 MiB.
- Network access no longer bundles a TLS stack. Favicon loading and update checks/downloads
  go through the system WinHTTP/Schannel (`src/winhttp.rs`, new `Win32_Networking_WinHttp`
  feature of the existing `windows-sys` 0.61): system certificate validation and proxy
  settings, manual redirects with a cap, body/timeout limits. `ureq` (favicon) and
  `reqwest`/`rustls` (updater) are gone from the default build graph; on non-Windows the
  WinHTTP module is an error stub.
- The GPUI update path is now a local port, `src/updater/` (`mod`/`errors`/`install`/
  `releases`/`version`), replacing `anvil_update::` in the GPUI files with
  `crate::updater::`. The external `anvil-update` crate is optional (`default-features =
  false`) and remains only for the egui fallback behind the `egui-ui` feature. SHA-256
  verification and zip unpacking for installing an update are now direct dependencies
  (`sha2` 0.11, `zip` 8.6.0 deflate-only) at the same versions that were previously
  transitive — no new packages in `Cargo.lock` (808 → 797 packages; the removed ones are
  `ureq`, `ureq-proto`, `webpki-roots`, the second `resvg`/`usvg` 0.51 copy and its helpers).
- The direct `resvg` dependency is pinned to 0.49 — the same version GPUI 0.3.0 already
  uses — so favicon SVG rasterisation shares one `usvg`/`tiny-skia` copy instead of two.
- The exe imports only system DLLs plus the MSVC runtime; there are no third-party DLLs
  to ship next to it. The release asset is therefore the single `switcheroo.exe` in the
  zip root, as before.

### Verification

- 362 tests passed (1 ignored), `fmt` and `clippy -D warnings` green on the PC
  (`checks.py all`); the Linux/zig clippy step was not run — the
  `x86_64-unknown-linux-musl` target is not installed on this machine and installing it
  would put the toolchain on a forbidden disk; the non-Windows code paths are stubs/guards
  but were not compiled for Linux. CI is triggered by the release tag.
- Release exe measured at 8,655,360 bytes; `--version`, `--doctor` and `--list-browsers`
  run; the live ignored updater test against the real GitHub API passed. Installing a
  downloaded update archive live and favicon fetching on a real site were not driven live
  (covered by unit tests and the live updater test respectively).

## 1.0.18 — 16.12.2026

Following the owner's remarks on 16.12.2026: settings backups — next to the exe or with a folder picker;
in diagnostics the "other BrowserPicker handler" never goes away.

### Added

- Settings backups are stored by default in the `backups` folder next to the program exe
  (like the log; if the exe directory is unknown — next to the active `settings.json`). In "Settings →
  Data" added a "Backups folder" row with the path (mono 12.5, truncated with an ellipsis),
  a "Choose folder…" button (native `SHBrowseForFolderW`, initial — the current backups folder) and
  when a custom folder is chosen, a "Default" button (returns `backups` next to the exe). The choice
  is stored in `settings.json` as the `backups_folder` field (`None`/no field in an old file — the
  default). Export, the copy list in the select, import and "Open folder" use the same
  folder; export still shows the exact path of the created copy as a line and a toast.
- Diagnostics in "Browsers → System settings" is now re-read when focus returns to the
  settings window (`observe_window_activation`): `UserChoice`/registration, the copy list and
  running browsers. A stale "other handler" no longer lingers after changing the default browser
  in "Settings → Default apps". If http/https still point to
  another handler, a hint to change it there is shown under the diagnostics. `UserChoice`
  is still only read by the program (Windows blocks its programmatic change).

### Verification

- Live window (temporary `LOCALAPPDATA`): the default folder is `target\debug\backups` next to the
  exe; with a custom folder the path and "Default" are visible, export created
  `settings-20261216-120627.json` in the chosen folder, the select and "Saved:" show it;
  the native folder picker dialog opens (`SHBrowseForFolderW`).
- fmt, tests (343), clippy `-D warnings` on the PC — green; CI is triggered by the release tag.

## 1.0.17 — 16.12.2026

Following the owner's remark on 16.12.2026: in "Settings → Updates → About" the dialog did not fit
inside the program window.

### Fixed

- While any modal settings dialog is open (browser/rule editors,
  deletion/data confirmations, "About", the ⓘ explanation), the lower height bound of the window is 420 by
  content without the header: a short section ("Updates", "Sites", "Folders" — 300) for the duration of
  the dialog grows, the dialog fits inside the window entirely, after closing the window shrinks
  back to the section height. Opening/closing of the dialog is tracked by the `fit_dialog_open` field
  and recomputed on the next frame (`fit_window_height`).
- On "Updates", "About" used to be clipped at the bottom at height 300: the lower lines
  ("Choose a browser for Windows…", "You have the latest version", the "Close" button) went beyond
  the window edge.

### Verification

- Live window 1.0.17 (Release): "Updates" 300 → click "About" window 420, the dialog
  whole with the "Close" button → close, the window 300 again. Other sections and screenshots
  RU/EN 100/125/150% did not change.
- fmt, tests (342), clippy `-D warnings` on the PC — green; CI is triggered by the release tag.

## 1.0.16 — 16.12.2026

Following the owner's remark on 16.12.2026: there is a lot of extra space at the bottom of settings, the window is large
and empty.

### Fixed

- The settings window now fits itself to the content of the active tab/section, no more
  empty space at the bottom. Heights are measured in `on_children_prepainted`: the top part of the window (header,
  tabs, update banner, save error) and the content under the scroll; when the measurement changes,
  the next frame (`Window::on_next_frame`) gives the window the height "top + content + margins 14+14"
  within 300…720 without the client header (the header 36 is added to the window). Long content
  above 720 scrolls, as before.
- The height is recomputed on tab change, section change ("Appearance"/"Behavior"/…, "Sites"/
  "Folders"/"Test"), appearance/disappearance of the update banner or save error, and changes in
  content (profile expanded, rule added, link test text changed). Manual
  resize is not reset while the content height has not changed; saving the current height
  in `settings.json` on close is as before.
- Resize is set on a separate frame after the measurement: without this, on section change the window
  adjusted with a lag of one switch (resize from prepaint did not wake the window).

### Verification

- Screenshots RU/EN, light/dark, 100/125/150%: "Appearance" 437, "Rules/Sites" 483,
  "Folders" — minimum 300, "Test" 406, "Browsers" — 720 (scroll), ⓘ dialog; content
  whole, without clipping and extra bottom.
- Live window `--settings`: tabs and left lists switch height immediately
  ("Browsers" 664.8 → "Appearance" 436.8 → "Behavior" 649.6 → "Data" 412.8 →
  "Updates" 300 → "Sites" 300 → "Folders" 318.4 → "Test" 385.6).
- fmt, tests (342), clippy `-D warnings` on the PC — green; CI is triggered by the release tag.

## 1.0.15 — 15.12.2026

Following the owner's remark on 15.12.2026: make the "Rules" tab like "Settings" — a
section list on the left.

### Added

- The "Rules" tab: on the left a short vertical section list — "Sites", "Folders", "Test"
  (the same labels in RU and EN), on the right the content of the selected section with its own scrolling; the look and
  item behavior are the same as the left list of the "Settings" tab (112 px, active —
  `raised` background, accent bar 3×16 and dot, hover/focus/Enter/Space/a11y-Click, separate
  focus handles `rules_section_handles`, state field `rules_section`; switching resets
  the right panel's scroll to the start, the section list stays in place while scrolling).
  Opens on "Sites"; "Folders" — the folder rules card, "Test" — the link test.
- Screenshot scenes `--settings-scene rules-folders` and `rules-check` (in the help and documentation).

### Fixed

- The rule row in the narrow right column is rebuilt into two lines: on top the pattern and the
  "Up"/"Down"/"…" buttons, below the status with the goal and the "Enabled" switch (the kit's track in the
  46 px slot — without it `Switch` with `w_full` took the whole row and the goal disappeared).
- Link test in the narrow column: the address field full width, the "Open" button on a separate
  line below it on the right — a long mono address is no longer cut from the start next to the button.

### Verification

- Screenshots of all three sections RU/EN, light/dark theme, 100/125/150% — reviewed by eye;
  live window `--settings`: clicks on "Rules" → "Sites"/"Folders"/"Test" switch the section
  and keep the left list in place (the empty folder-rules state and the test fit).
- fmt, tests (342), clippy `-D warnings` on the PC — green; CI is triggered by the release tag.

## 1.0.14 — 15.12.2026

Following the owner's remark on 15.12.2026: Switcheroo was going into a background task and not opening.

### Fixed

- A stuck background `switcheroo.exe`/`switcheroo-gpui.exe` instance with no window held the mutex
  of the single instance `Local\SwitcherooSingleInstance`: new launches silently exited
  ("already running"), links went to an invisible process and did not open. Now a launch
  recovers by itself: if the mutex is taken and there is no "Switcheroo" window (a check for up to ~2 s in case
  another instance is still starting or closing), background switcheroo processes without a window are
  terminated, and the window opens; if the mutex is still not released — the program starts without
  it. Verified live: a hidden window of an existing instance is shown by a repeated launch,
  a second launch with a visible window immediately passes the link, a stuck process with a "lost" window
  is terminated and the new launch opens the window.
- A failed mutex acquisition attempt is no longer remembered forever: after the previous
  instance exits, the acquisition is retried (before, "already taken" could remain in the process).
- Raising an existing window now shows a hidden one (`SW_SHOW`) and restores a minimized one
  (`SW_RESTORE`), not just `SetForegroundWindow`.
- "Restart" after installing an update: the new exe starts with the
  `SWITCHEROO_AFTER_UPDATE` mark and waits for the old instance to exit for up to ~5 s, instead of exiting "already
  running" on a race with the old window closing.
- Anvil kit (`c5eb47f`): if the window did not open or the app has no windows left, the process
  prints the reason and exits instead of staying in the background; a 6 s safety net also catches a stuck
  window creation.

### Verification

- fmt, tests (342), clippy `-D warnings` on the PC — green; CI is triggered by the release tag.
- Live recovery scenarios (debug build): the hidden window is raised, IPC transfer to the visible window
  in 0.01 s, the stuck background instance is terminated (2.8 s to the window), the race after an update.

## 1.0.13 — 15.12.2026

Following the owner's remarks on 15.12.2026 (GPUI windows and settings).

### Added

- A custom client header for both windows instead of the native Windows caption (Anvil kit
  `ef49b97`, `anvil-gpui` revision bumped): a strip 36 (× zoom) on `surface` with a
  bottom edge `border`, on the left the window title and drag area (double
  click maximizes), on the right the "minimize"/"maximize"/"close" buttons (the
  picker window has only the cross). The cross is no longer pressed against the window edge: a margin
  of 12 px from the right edge, close hover — red `#E81123` with a white cross.
  Content sizes are preserved: the header is added to the requested window height
  at creation/resize bounds; in `settings.json` the saved settings height
  is written without it; the picker position at the cursor and the monitor ceiling count
  the full height with the header.
- The settings window, "Settings" tab: sub-tabs are replaced by a short
  vertical section list on the left (112 px; selected — `raised` background,
  accent bar 3×16 and dot, accessibility/focus/Enter-Space) and the content
  of the selected section on the right (≈290 px) with its own scrolling — the list stays
  in place while scrolling. Sections: "Appearance", "Behavior", "Data",
  "Updates". Narrow column: settings rows are vertical (label on top,
  selects 258), switch labels wrap whole, data and
  hotkey buttons are on their own lines.
- ⓘ explanations in settings open in a compact modal dialog
  (title — the parameter label, `HELP_*` paragraphs without truncation, scrolling by the dialog
  body, "Close", Esc/click outside/cross, focus returns to the ⓘ button)
  instead of expanding long text under the row; the page layout no longer changes from ⓘ.
  Demo scene `--settings-dialog help`.

### Fixed

- The address edit field in the picker: the favicon slot (16 px) and indent are removed —
  the field takes the full row width between window margins 14, exactly like the header
  content.
- The open journal in settings: the first line of an entry is restored (a full-width
  wrapper).

### Verification

- Live windows: clicking a link opens the picker; header hit-test —
  `HTCAPTION` (drag), `HTMINBUTTON`, `HTMAXBUTTON`, `HTCLOSE`;
  closing by the cross closes the window; settings window — all 4 list sections
  switch, content fits without clipping; ⓘ opens the dialog, Esc
  closes it.
- fmt, tests (342), clippy `-D warnings` on the PC — green; CI is triggered by the release
  tag.

## 1.0.12 — 15.12.2026

### Fixed

- The "×" close button in dialogs (browser and rule editors, "About", etc.)
  was pressed against the right edge of the panel: the right padding of the kit's `Dialog` is 12 px vs 20 on the left.
  The button got an 8 px margin on the right — now it is 20 px from the edge, like on the left
  (Anvil kit commit `4cb1572`, `anvil-gpui` revision bumped to it).

### Verification

- Screenshot of the `--settings-scene browser-editor` dialog: the "×" center moved from 477 to 467 px
  (panel extends to 511 px), the button's right margin is 20 logical px. fmt, tests and clippy on the PC —
  green; CI is triggered by the release tag.

## 1.0.11 — 15.12.2026

Following the owner's remarks on 15.12.2026 (GPUI, picker window and settings).

### Added

- The browser picker window also checks for updates (if "Check on startup" is on,
  in the background on open — the window does not wait to be shown) and shows the update banner first at the top,
  above the address header: the same states and buttons as in settings — "Update available" with
  "Install"/"Skip this version"/"Later", "Downloading update v… — N%",
  "Update installed — …" with "Later"/"Restart" (launching the new exe and closing
  the window; on launch failure an error line in the banner), install error with "Hide"/"Retry".
  The picker window height grows by the banner area (ceilings 720/monitor — unchanged, the list is not
  overlapped). The check/its error in the picker window produce no banner.
- The "Settings" tab is split into four sub-tabs (a second pinned row of tabs
  `EvenTabs` above the scroll): "Appearance" (theme, language, text size, density, window
  position), "Behavior" (links, behavior, hotkey), "Data" (data, open
  journal), "Updates" (updates, "About"). Switching a sub-tab resets
  the scroll to the start; the update banner stays at the top above the sub-tabs.
- Profile rows of all browsers in settings start collapsed (including single-profile ones,
  e.g. Edge); they expand by the chevron in the first slot of the rail or by clicking the icon.

### Verification

- On the PC: fmt, tests (342+), clippy `-D warnings` — green; live settings window — all
  profiles are collapsed, sub-tabs "Appearance/Behavior/Data/Updates" fit in 412 px (RU and
  EN, screenshots `--settings-scene program`), switching works; live picker window with
  the update check opens and draws the list without failures.
- Live display of the banner in the picker window was not verified: the latest release matches the build
  version; it will be verified on the next release after 1.0.11. CI is triggered by the release tag.

## 1.0.10 — 15.12.2026

### Fixed

- In settings ("Browsers" tab) the profile rows of a single-profile browser (e.g.
  Microsoft Edge) were always visible and did not collapse: they had no chevron, and
  expansion was forced on with a single profile. Now expansion is shared by all
  (`expanded_browsers`): single-profile ones start expanded and collapse by the chevron
  (now present for them too) or by clicking the browser icon, like multi-profile ones.

### Verification

- Live on real settings: the Microsoft Edge chevron collapsed the profile row "Nikolai"
  and the "Profiles in browser…" button, the chevron became a down arrow; fmt, tests and clippy on the PC —
  green.

## 1.0.9 — 15.12.2026

### Fixed

- Self-update in GPUI settings did not restart the program and left the old exe:
  the banner showed only the "update available" state, and after pressing "Install"
  it disappeared — downloading and ready states were not shown at all, there was no "Restart" button.
  Now the banner handles all states (like in the egui version): download in percents;
  "Update installed — Restart the program to move to v…" with buttons
  "Later" and "Restart" (primary) — the button launches the new exe with the same arguments
  and closes the window, the application exits; install error — "Update failed" with
  "Hide"/"Retry"; new exe launch error — the toast "Could not restart".
- The old exe (`*.old-<time>`) and the `.anvil-update` folder are removed on any ordinary launch
  of the program (including a launch straight into the picker window after restart), not only when
  opening the settings window (demo/screenshots do not touch files next to the exe).
- Added RU/EN banner strings: "Downloading update v{}…", "Update installed",
  "Restart the program to move to v{}", "Restart", "Could not
  restart", "Update failed", "Hide", "Retry".

### Verification

- fmt, tests and clippy on the PC — green. A live run of "Install → Restart" on this
  machine was not performed: the latest release matches the build version (no update is offered);
  the button path repeats the working egui banner (`updater.restart()` + window close).

## 1.0.8 — 15.12.2026

Per the owner's word on 15.12.2026: expanding profiles by chevron in settings and moving to the browser's
profile manager.

### Added

- In the settings window ("Browsers" tab), a browser with several profiles gets a chevron button
  to expand profiles in the first slot of the row's rail (`ChevronUp`/`ArrowDown`, tooltip
  "Profiles: {name}"); the slot is reserved on all rows, the browsers rail is wider by a slot
  (`RAIL_BROWSER_W`), clicking the browser icon still also expands/collapses.
- Under the profile list of a recognized browser (Chrome/Chromium/Brave/Vivaldi, Edge,
  Firefox/Waterfox/Zen) — the "Profiles in browser…" button: opens
  the browser's profile management page (`chrome://settings/manageProfile`,
  `edge://settings/profiles`, `about:profiles`); not shown for an unknown exe,
  unavailable in demo mode. Test `profile_manager_url_by_browser_family`.

### Verification

- Live on real settings: the Chrome chevron expanded the profile list ("Nikolai", "PR",
  "Work") and the "Profiles in browser…" button; fmt, tests and clippy on the PC — green.
  CI is triggered by the release tag.

## 1.0.7 — 15.12.2026

Following the owner's remarks on 15.12.2026 (picker window and settings, GPUI).

### Changed

- The update banner is moved to the top of the settings window — under the tab row, visible on all
  tabs (it used to be at the end of the "Settings" tab after the "Updates" group).
- Picker window: empty input in address editing is no longer the "Enter address" error but
  clearing the address: the edit closes, the header shows "No link selected" /
  "No link selected" (RU and EN), clicking a browser opens it empty (with no link argument).
  Non-empty invalid text still gives "Invalid address".
- Picker window: from address editing it is now obvious how to leave — on the right in the hint line
  under the field added the "Cancel" text action (cancels the edit, like
  `Esc`); `Esc` is additionally handled on the edit container itself.

### Verification

- Live on the demo picker window: `F2` → "Cancel" with the mouse returns the normal header; `F2` →
  erase the address → click a browser row launches (in demo closes the window) without
  an error; `Esc` returns the header.
- fmt, tests and clippy on the PC — green; CI is triggered by the release tag.

## 1.0.6 — 15.12.2026

### Fixed

- Launching the exe without arguments no longer inserts a link from the clipboard: the picker
  window always opens without an address ("No link selected").
  The 1.0.2 mode showed a foreign link from the clipboard in the window without asking (the owner saw
  a third-party address there). A clipboard link is still available via the separate mode
  `--clipboard` (hotkey/explicit launch).
- Documentation (`docs/README.md`, the guideline log) updated.

### Verification

- fmt, tests and clippy on the PC — green; CI is triggered by the release tag.

## 1.0.5 — 15.12.2026

Fixing the "⋯" menu in settings and a false "other exe" in registration.

### Fixed

- The "⋯" menu of browser and rule rows did not open: the kit's menu panel is drawn
  only by the trigger bounds, and the "⋯" button did not remember them — a click merely
  showed the "More" tooltip. Now the button wrapper remembers the bounds (on that
  row whose menu is open, so neighboring rows do not override the binding). "Remove" from
  the menu opens the previous confirmation.
- The registration status in settings showed "other exe" when the handler
  pointed to the sibling binary of the same build (`switcheroo-gpui.exe` next to
  `switcheroo.exe`): now it is "current exe" — the comparison accounts for both names in
  one directory (test `progid_matches_sibling_alias_binary`).

### Verification

- Live on real settings: "⋯" of the first row opens the menu with "Remove",
  the item shows the deletion confirmation; `--doctor` prints
  `registration: … matches exe: yes` for a release build.
- Profiles in settings expand by a left click on the browser icon in the row,
  in the picker window — by the chevron; verified on live windows.
- fmt, tests (340) and clippy on the PC — green; CI is triggered by the release tag.

## 1.0.4 — 15.12.2026

New protocol app presets (owner's choice 15.12.2026).

### Added

- The "Goal" list of the rule editor: to Spotify, Zoom and Telegram added
  Steam, Twitch and Discord.
  - Steam: `https://store.steampowered.com` → `steam://openurl/https://store.steampowered.com`
    (any store page opens in the client).
  - Twitch: `https://www.twitch.tv/` → `twitch://stream/` (channels; recordings `/v/`
    and clips are not covered by the preset — use a custom replacement manually for them).
  - Discord: `https://discord.com/channels/` → `discord://discord.com/channels/`
    (server and channel stay as in the link).
- The presets test is extended with these three addresses; the order of the previous
  preset items did not change.

### Verification

- Live on demo settings: each of the three presets is selected, the protocol field
  and explanation are filled in, the program is alive. A rule feeds the address to the app
  only when the scheme handler is registered (registry check, as with
  the previous presets).
- fmt, tests (339) and clippy on the PC — green; CI is triggered by the release tag.

## 1.0.3 — 15.12.2026

Fixing a rule editor crash and the same error in the picker window.

### Fixed

- Creating a rule with the goal "Spotify" / "Zoom" / "Telegram" from the "Goal" list
  crashed the program: when a preset was chosen, the editor filled the fields "Protocol",
  "Find", "Replace with" and "Replacement test" right in the event handler,
  and their `on_change` updated the same view again — GPUI forbids nested
  updates ("cannot update SettingsView while it is already being updated").
  Now the fields are filled deferred (`Window::defer`), after the current
  update. The same technique — for the "Browse…" button in the "Source application"
  of a rule.
- The same error in the picker window: address editing (`F2`) with cancellation by `Esc` after
  changing the text, and clearing search by `Esc`, crashed the program (nested
  view update from the field's `on_change`). The field text is set deferred.
- Rule editor: the label "Open in a separate application window"
  wrapped one letter per line (a row without its own width in the dialog
  column) — the row width is now set like the dialog fields.

### Verification

- Live on demo settings: selecting Spotify, Zoom, Telegram and "Custom protocol…"
  in "Goal" — the program is alive, the protocol field is filled in, the explanation is shown;
  `F2` → edit → `Esc` and clearing search by `Esc` — no crash.
- fmt, tests (339) and clippy on the PC — green; CI is triggered by the release tag.

## 1.0.2 — 15.12.2026

Per the owner's decisions 15.12.2026.

### Changed

- The open journal is stored in the `Logs` folder next to the program exe (`Logs\journal.jsonl`,
  the rotated copy — `Logs\journal.1.jsonl`); no longer depends on the portable settings path;
  the folder is created on the first write. Updated the path in the "Open
  journal" group (both UI versions), the ⓘ explanation text and `docs/`.
- Launching the exe without arguments opens the browser picker window, not settings: if the clipboard
  holds an http/https link — the picker window for it (forced, a rule only
  preselects the goal); otherwise the picker window without an address — the header shows "No link selected" /
  "No link selected" (RU and EN), a click launches the browser with no link argument (start page;
  `launch_args` drops the placeholder on an empty address). Settings window — the
  `--settings` flag and the gear in the picker window header. Tests for `launch_args("")` and the journal
  directory next to the exe.

### Verification

- fmt, tests (337) and clippy on the PC — green; live: launching the exe without arguments shows
  the picker window with the "No link selected" caption. CI is triggered by the release tag.

## 1.0.1 — 15.12.2026

Fixing three bugs of the settings screen (GPUI).

### Fixed

- Settings dropdowns could not be selected with the mouse: a click on an item passed
  through the panel to the element under it (the backdrop closed the list on mousedown,
  and mouseup reached the field below). The kit's menu panel now occludes
  the mouse in the interactive phase (`occlude`, kit commit `765765a`), the
  `anvil-gpui` revision in dependencies is bumped to it; the `Select` wrapper no longer
  clips the panel (`overflow_hidden` removed).
- In English, the hover tooltip on the "i" icon showed
  a Russian label: the button name is composed with the localized section label
  ("Details: …"). Added the missing English translations of the "Program"
  tab ("Appearance", "Updates", "About", "Backup", "Check on
  startup", "Offer pre-releases", "Update available", "Install", "Later",
  "Skip this version", "Saved").
- The bottom of the settings screen did not fit in the window and did not scroll: the inner
  column had no bounded height. Now it takes the remaining window space
  (`flex_1` + `min_h(0)`) and the content scrolls to the end.

### Verification

- fmt, tests (336) and clippy on the PC — green; the clippy step under Linux via
  cargo-zigbuild does not pass in this environment (no std for the target
  platform in the local toolchain) — unrelated to the code. CI was not run.
- Live on demo settings (EN): a click on the "Light" item selects the theme,
  a click outside closes the list, the wheel scrolls to the bottom of the tab,
  the tooltip of the "i" icon is "Details: Remove tracking parameters".

## 1.0.0 — 15.12.2026

The first GPUI version: the main binary `switcheroo` is now built on the
`anvil-gpui` kit (GPUI 0.3.0), not on egui. Version 0.9.3 had no separate build:
its changes (moving strings to a shared dictionary) went into 1.0.0.

### Interface and binaries

- The main binary `switcheroo` is the GPUI version; `switcheroo-gpui` is an alias of the
  same file. The old egui path is kept behind the `egui-ui` feature (binary
  `switcheroo-egui`, built only with `--features egui-ui`) for test parity
  and rollback; not built by default.
- The picker window and the settings screen with dialogs are redrawn on
  `anvil-gpui` components: the same layouts, themes (light/dark/high contrast),
  RU/EN languages and the same kinds of numbers as the egui version.
- The core is moved into a library (`src/lib.rs`): core tests run by default,
  without the egui feature; the former egui test scope is available with `--features egui-ui`.

### What was carried over

- Picker: the browser and profile list, MRU, search, the remembered rule
  (the write-error block with retry), window position in Last mode (also written
  on closing by the cross, Alt+F4 and via IPC), the "All keys" help,
  tracking-parameter cleaning and link-wrapper unwrapping, address editing.
- Settings: "Browsers", "Rules", "Program" tabs, browser and rule
  editors, the "About" dialog, hotkey, open journal.
- OS integration: registration/unregistration as the handler (`--register`,
  `--unregister`), diagnostics (`--doctor`), clipboard (`--clipboard`),
  settings from the command line (`--settings`), the application window
  (`--app` intent; private launch refusal is explained once).
- Updates: checking via `anvil-update` — the banner in "Program" and the status
  in "About", cleaning stale downloads when settings open.
- IPC and routing: one copy of the program, polling incoming links
  in an open picker and settings; the choice journal writes the actual origin
  (`cli`/`ipc`/`settings`/`clipboard`) and the target's source exe, the protocol journal —
  only the proto address without the target.
- Local files: refusal at CLI entry shows a localized dialog,
  a relative path is made absolute from the sender's working directory before IPC.

### Visible changes and fixes

- ⓘ tooltips at the hotkey are restored.
- The container label in the monospace font is clipped to the window rail.
- Settings screenshot at 1.25 scale is no longer cut by the window height.
- The "Open" button is disabled in demo mode.
- Application strings are moved to the shared `Dict` dictionary and plural forms
  `plural` of the anvil-ui kit (checked by dictionary tests).
- Fixed findings from the migration stage review: the application window flag for a remembered
  rule, the choice journal (origin and target exe), the app intent only for
  supported browsers without a container, Last position on any close,
  cleaning of update downloads, the window icon from embedded bytes,
  re-routing from settings to an empty picker with a fresh list.

### Known limitations

- Manual keyboard verification (a full Tab walk through all actions) was not
  performed with live input — the session was locked, synthetic input was rejected;
  focus and shortcuts are covered by automated tests and an accessibility tree check.
- Live IME composition was not verified with input (covered by unit tests and a probe).
- The accessibility tree is absent with UIA off (a GPUI 0.3 limitation);
  no run with a real screen reader was done.
- Linux was not verified: the repository has no CI for Linux, verification is local
  (zig clippy in the general checks run).
