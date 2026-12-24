# Switcheroo — documentation

Program version: 1.2.1

[Русская версия](README.ru.md)

In the GPUI picker, an external-link symbol holds the place of a missing site
icon. Local files have a file symbol. Hover over a profile for its full identifier.
In **Browsers**, the second line shows the status or executable filename.
Hover over the browser text for its full path, or over a rule target for details.

The main `switcheroo` binary is GPUI (branch `gpui/port`, stage 3 of the egui migration):
the picker window and the settings screen are built on the `anvil-gpui` kit (GPUI 0.3.0,
pinned Anvil revision), with single-instance/IPC, handler registration, journal,
MRU/rules/window position, and update checks via the local updater (`src/updater`) over the
system WinHTTP (`src/winhttp.rs`, Schannel — system certificate checks and proxy) — as before in
the egui version, but without `reqwest`/`rustls`/`ureq` in the default build; the external
`anvil-update` crate remains only for the egui fallback behind `egui-ui`. The `switcheroo-gpui` alias is the same GPUI binary. The old egui path survives
behind the `egui-ui` feature (binary `switcheroo-egui`, `cargo build --features egui-ui`) for
test parity and rollback; it is not built by default. Demo/screenshots (`--demo`,
`--screenshot`, `--settings-scene`) write nothing.

This documents what exists now. The plan and stages are in [SPEC.md](../SPEC.md); the state
for the next session is in [HANDOFF.md](../HANDOFF.md).

## What it is and what already works

Switcheroo is a browser-picker for Windows in Rust: when it is appointed the link handler,
any app that opens a link (http/https) ends up showing the Switcheroo window with the list of
installed browsers; the chosen browser opens the link.

Currently (change `browser-intercept`):

- Browsers are found in the Windows registry (`Clients\StartMenuInternet` in HKCU and HKLM,
  including WOW6432Node); duplicates are merged, the default browser comes first. Switcheroo
  itself and known third-party choosers (`BrowserChooser`, `BrowserPicker` — by exe name) are
  excluded from the list.
- Picker window: at the top, the site icon (favicon, loaded in the background from the link's
  origin and cached for the run; if it does not load, the slot is simply empty), the link host
  and path, then the list; the caption is “Choose a browser” — with a known entry source,
  “Choose a browser — from the {file name} app” (the full path is the tooltip; the source is
  determined from the Windows foreground window at entry, before Switcheroo takes focus; it
  is an estimate — see “Rules”). In a browser row: the name on top, statuses and profile count
  below (“Path not found” / “Default” / “Running”), the order digit on the right, the private
  launch button and the profiles chevron (the exe path lives only in settings). In the header,
  right after the address-edit pencil at the far right edge, is a compact gear button
  (tooltip and accessible name “Settings”): it opens settings in the same process, and after
  they close the current request goes through the normal route again — usually back to the
  picker with a fresh browser list; the click itself launches no browser and rewrites no
  settings. Activating the gear from the keyboard (Tab to it, then Space/Enter) opens
  settings the same way; returning via the “Choose a browser” back arrow restores focus
  to the picker, so Esc right after returning cancels the showing. The button is available with an empty browser list, on a launch error, and for a
  local file (there the pencil is dimmed, not the gear); after a successful launch in this
  showing (the rule-save refusal block) it is dimmed like the pencil, so the link cannot be
  opened a second time. Settings from the empty state use the same transition.
  Clicking a row or pressing Enter opens the link in the chosen browser; arrows move the
  selection, Tab leads to row buttons and “All keys”; Esc and closing the window cancel —
  nothing opens.
  The address can be fixed without closing the window: the pencil by the address in the header
  or `F2` opens a full-address field instead of the title (while editing, the favicon is hidden
  and its space is not reserved — the field spans the whole header row between the same side
  margins as the rest of the header content; the field takes focus; digits and arrows in it
  type and edit text instead of launching or moving the selection). `Enter` only confirms the
  edit — no browser opens; `Esc` and the visible “Cancel” text action on the right of the hint
  row under the field cancel only the edit (window and search stay). Confirmation is strict,
  as at the program entry over IPC: an explicit `http`/`https` scheme and a non-empty host, no
  spaces inside (a bare host without a scheme is not accepted); an empty input (2026-12-15) is
  not an error but clearing the address: the edit closes, the header shows “No link selected”,
  and clicking a browser opens it empty (no link argument); invalid non-empty text reads
  “Invalid address”, the edit stays open, the previous address is untouched; editing the draft
  clears a stale error immediately. The draft starts from the address currently chosen for
  launch (cleaned or original, per the “Original” switch); while editing, the cleaning
  indicator row is hidden and the footer shows “Enter Confirm · Esc Cancel” instead of the usual
  choice hints. Cancelling the edit changes nothing — neither the address nor the switch mode;
  confirming resets the cleaned state (indicator and switch disappear, the pre-edit address does
  not come back). After confirmation the header host/path, favicon, `Ctrl+C` (copies the
  confirmed address; inside the input field `Ctrl+C` behaves as in a normal field), the recent
  choice by the new host (MRU), the rule preview and the launch itself read only the new
  address — the old one does not survive at launch. Clicking a row while editing first confirms
  a valid draft and launches it; an invalid draft launches nothing. The edit itself never
  changes the rules file: a rule is still written only on an explicit launch with “Remember
  for this site” ticked. An address received over the channel by an already open window cancels
  an unfinished edit (the last address wins, as everywhere), replaces the cleaned state and the
  entry context (source and the sender's Shift) entirely: the accepted address is cleaned and
  resolved by the single resolver of the full address and source, exactly like an entry by
  command argument; the sender's held Shift only preselects the matched rule's target and
  launches nothing itself. Confirming an edit does not launch a browser even when the new
  address exactly matches a direct-open rule, and the remember preview after editing is computed
  by the new address with the previous entry source. Digits `1`–`9` immediately open the Nth
  visible choice (the digit is shown on the row with an accessible label; browsers, profiles
  and containers as shown; with an active search — the Nth filtered one), `Alt`+digit opens the
  same choice privately (Chrome/Brave/Vivaldi — `--incognito`, Edge — `-inprivate`,
  Firefox/Zen — `-private-window`, Opera — `--private`; for a browser without a reliably known
  flag — an unknown stem or a custom entry — nothing opens privately: the window shows
  “Private launch unavailable: no known private-launch flag for this browser; the link was not
  opened. Open the link by choosing the row normally.” and launches nothing — neither the link,
  nor the recent choice (MRU), nor a rule; a repeated private attempt by the same path shows
  the refusal again, and an explicit ordinary row choice (click, Enter, digit without Alt)
  opens in an ordinary session; a choice with a container never launches privately — see
  “Profiles and containers” below); the mask button on a browser row and on profile sub-rows
  (“Open privately in <row name>”, the current Alt+digit) opens privately exactly that choice —
  the same path as Alt+digit for that row, the profile is not substituted — and does not select
  the row; on a row of a browser without a known flag, and on a profile of such a browser, the
  mask is dimmed with the tooltip “Does not open privately: no known private-launch flag” — a
  click goes by the same path and shows the refusal above, launching nothing; `Ctrl+C` silently
  copies the link; `F1` toggles pinning the window on top: the picker window is
  created on top of other windows, the first `F1` unpins it, the next one pins again.
  Held `Shift` at the moment a link is opened (a click on the link in the source app, a snapshot
  in the starting handler process) shows the picker once over automatic rules: a matched
  “Open immediately” rule does not launch past the window, “Do not open” does not cancel the
  window, and the rule's target is preselected in the window — as with the “Show picker”
  action; the rule itself is unchanged, and the next open without Shift follows the normal
  route. With no matched rule the window shows anyway — and `Shift` outranks the fallback
  direct launch of the “If there is no rule” setting: the window opens preselecting the
  fallback browser or the only running one instead of launching it immediately. The same
  gesture applies to a link arriving at an already running instance over the channel: the
  `force_picker` flag is taken by the sending process at open time and carried into the open
  picker (there the rule only preselects, never launches directly) or into the settings window
  (after they close, the address goes by the route with that flag and entry source). Inside an
  already open picker `Shift` does nothing and is not intercepted: `Shift+Tab` and typing in
  search work as before. At the “Open” test button in the “Rules” tab, `Shift` at click time is
  the same gesture.
  If rules with different targets tie at the top URL+source specificity and the “Ask on rule
  tie” setting is on (Settings tab, “Links” group; on by default, an old file without the field
  reads as on), neither of them launches directly — even if the first rule says “Open
  immediately” and another “Do not open”: the window shows only the tied choices (the same
  browser with the same profile/container is not duplicated), a line under the caption explains
  briefly (“Showing only the matched rules · Show all”; the full reason “Several rules matched
  equally precisely — only their choices are shown” is in the row tooltip), and the “Show all”
  action expands the full list and back to “Only matched”. Search intersects with the choice
  filter; address editing (`F2`) and a new address over the channel (IPC) recompute the choices
  by the new address instead of keeping the old address's filter. A rule target that is not in
  the window's list (hidden, or its profile not found) does not appear as a separate choice:
  its parent browser is visible if the browser is in the list. With the setting off — the old
  behaviour: the first rule in order wins. A running browser is marked “Running” (one process
  snapshot at showing, by exe name). Ctrl+F or Ctrl+K shows a search field under the link: a
  typed query filters visible rows by browser name, exe path, profile name and folder, and
  container name (case-insensitive), arrows and Enter work on the filtered list; while the field
  has focus, digits and letters go into the query text instead of launching; if the “All keys”
  panel is closed, the first Esc clears the search, the second cancels the window. An empty
  result reads “Nothing found”. The field adds 13 px to the window height while visible. Texts
  are Russian and English, theme light or dark: from the program settings, system ones only until
  a choice is saved (Settings tab). The picker picks its height by content and never stretches
  past the edge. Up to six rows are visible, then the list scrolls. Width 440, on large density
  560. Host and path occupy separate lines. The top height is limited by the monitor work area
  including the native frame and zoom: a grown window fits it entirely (on a small screen at
  150% the limit is below 720), and if the window grows at the bottom edge (e.g. an error zone),
  it rises up without taking its bottom past the taskbar; the list scrolls meanwhile, footer
  actions and error zones stay in place. The start place is computed by the same rule: the window
  is created fully visible at any DPI, zoom and cursor position, centre, or last place (including
  a second monitor). Both windows (picker and settings) have their own window header instead of
  the native Windows caption: a 36-point (× zoom) strip over the content with the “Switcheroo”
  window name, which drags the window (a double-click on the settings header maximises and
  restores the window), and window controls on the right; the close button is not pressed to the
  right edge (12-point inset) and is centred on the strip height. The picker has one button —
  close; settings have minimise, maximise/restore and close. The picker still sizes by the
  formula above; the settings window fits itself to the open tab/section content since
  16.12.2026 (300…720 without the header, plus the 14+14 margins): no empty space at the bottom,
  long content scrolls, the window re-fits on tab/section change, banner and save error; while a
  modal dialog is open the lower bound is 420 (a short section grows so the dialog fits whole, e.g.
  “About” in “Updates”, and shrinks back on close); a manual
  resize is kept while the content height has not changed. The 36 header is added on top at
  window creation and resize; the settings file still stores the height without the header.
  Screenshots (`--screenshot`, `--settings-scene`) include the window header.
- Tracking-parameter stripping is optional and off by default (the “Remove tracking
  parameters” switch in the Settings tab, “Links” group). When on, before routing it removes
  `utm_*`, `fbclid`, `gclid` and other known tracking parameters from the query (see the list
  in `src/url_clean.rs`); other parameters, their encoding, repetitions and the fragment are
  unchanged. Links with a recognised signature (recognised by known parameter names:
  `signature`/`sig`, the `X-Amz-*` family, `AWSAccessKeyId`, `GoogleAccessId`, `hmac`) are not
  touched at all; a signature not recognised by these names is indistinguishable from an
  ordinary link and is cleaned by the general rules. In the picker after cleaning, under the
  header, an indicator row reads “Cleaned parameters: …” with an “Original” action: it launches
  and copies the original link whole (back — “Cleaned”); the full original link is also in the
  header tooltip. A direct launch by an “Open immediately” rule goes immediately with the
  cleaned address, with no window and no indicator. Cleaning applies at every entry: command
  argument, the settings test button, and addresses over the internal channel (IPC) — both to an
  open picker and to the settings window.
- The “Remember for this site” card (visible when the link host has two or more labels; not for
  `localhost`): a ticked link, after a successful open, saves a “host → chosen browser” rule —
  next time the site opens immediately, without the picker. Esc and a failed launch save
  nothing. A ticked card shows a preview line “Will create a rule: {host} → {browser}” inside
  itself. If an already enabled rule for this link, at its source, really is stronger than the
  remembered one (e.g. an exact host `=…`, a pattern with this link's port/path, or a matched
  source condition; disabled rules do not compete), under the preview there is a warning
  “Will not apply — rule {pattern} → {browser}”: the remembered rule is created, but the previous
  one, unmoved and undeleted, still works. If the browser opened but writing the rule to disk
  failed, the window does not close: under the card a block “Browser opened, but the rule was not
  saved” with the error text and the “Retry saving” (write only — the browser does not open a
  second time) and “Close” buttons; Esc and the cross in this state also launch nothing again.
  A refusal to write the recent choice (MRU) does not affect this: it is optional, shows no
  error and does not block saving the rule. At the bottom, one footer line “Enter Open ·
  Esc Close” and an “All keys” button: it opens the panel with the full action list (including
  Alt+digits, Ctrl+F/K, Ctrl+C, F2, F1, Tab); at a low window only the list scrolls, the header
  and the cross stay in place; Tab/arrows move focus across items. Esc closes the panel and
  returns focus to the button without cancelling the picker, and the keyboard inside the panel
  launches no browser.
- Known redirect wrappers are recognised locally, with no requests: Outlook Safe Links
  (`safelinks.protection.outlook.com` and its regional subdomains) and Facebook
  (`l.facebook.com/l.php`, `lm.facebook.com/l.php`). In the picker header — the real address
  (the full text, with the original wrapper and launch mode, in the header-row tooltip); rules,
  the recent choice (MRU), remembering and the favicon are computed by the real address. Launch:
  a corporate link opens through the original Safe Links by default; directly — with the
  “Will open through Safe Links” switch to the right of the “Choose a browser” caption (or
  `Ctrl+O`) in this showing, or with the “Safe Links directly” setting. Facebook opens straight
  to the real address; the original wrapper there is also toggled by the same switch. `Ctrl+C`
  copies the shown real address. The “Unwrap redirects” setting (Settings tab → “Links” group,
  on by default) disables recognition entirely. Only https wrappers with exactly one target
  parameter (`url` for Outlook, `u` for Facebook) are recognised, the target address http/https
  only, nesting up to three layers; lookalike domains, double encoding and other schemes are
  not unwrapped. Ordinary links' parameters are not cleaned thereby.
- If a browser did not launch, the error is visible in the window: the heading “Could not open
  the link”, the error text, and the “Retry” and “Pick another” buttons.
- The picker's empty states differ by cause. No installed browsers — “No browsers found” and
  advice to install a browser. Browsers installed but all hidden or removed in settings —
  “All browsers are hidden or removed” and advice to show a browser in settings or refresh the
  list there. In both cases, under the text, an “Open settings” button: settings open in the
  same process (an already running instance does not block the transition and forwards the link
  nowhere), and after they close the original link goes through the normal route again — with a
  fresh browser list; the transition itself launches nothing. In the header of the same empty
  window is the same gear button (see above), the transition the same. Separately from them —
  an empty search result with live browsers: “Nothing found”.
- With no arguments (owner decision 15.12.2026) the picker window opens, not settings: a picker
  with no address — the header reads “No link selected”, the browser list opens, a click launches
  the browser with no link argument (its start page); the clipboard is not read thereby (a link
  from it is `--clipboard` mode only); rules, MRU and “Remember” do not act for an empty address.
  The settings window (width 440, height by the open tab/section content within 300…720) opens by
  the `--settings` flag and by the gear in the picker header: tabs “Browsers”, “Rules”,
  “Settings”; there you configure browser order and visibility, custom entries, “site → browser”
  rules, theme and language. Closing the window exits 0.
- A matched rule opens the link immediately in the chosen browser, with no picker; if the rule's
  browser exe is not on disk — the picker again. There is no remembered choice per site without
  rules.
- A link from the clipboard — `--clipboard` mode: the program reads the clipboard (text) once,
  trims edge spaces and accepts exactly one valid http/https link whole (the same strict check
  as the program entry: an explicit scheme, a non-empty host, no spaces or control characters
  inside; longer than 8000 characters — refusal). Text next to a link, a second link, a non-http
  address, an empty clipboard and a missing text format are a refusal with exit code 1 and an
  English `switcheroo: clipboard: …` line in the journal; no window opens and a link is never
  silently cut out of text. An accepted link goes by the general route with a forced picker and
  no entry source: rules launch and cancel nothing themselves (“Open immediately” and “Do not
  open” do not fire) — a matched general rule only preselects its target in the window, like the
  “Show picker” action. To an already open picker or settings window the link is forwarded over
  the same named channel (IPC) and replaces the address whole; after an empty picker and
  settings a repeated route does not lose the clipboard link. A positional address next to the
  flag is ignored. There is no constant clipboard reading: it is read only at launch with
  `--clipboard` (the hotkey press or a manual run). Non-Windows — refusal with the same journal
  line.
- The optional decision journal — off by default (the “Keep a decision journal” switch in the
  “Openings journal” group of the Settings tab, after “Data”; an old `settings.json` without the
  `journal_enabled` field reads as off, and the off value is not written to the file). When on,
  the journal writes locally to the `Logs` folder next to the exe (`Logs\journal.jsonl`; owner
  decision 15.12.2026, independent of the settings path any more; the directory is created at the
  first write), one JSON record per event: time (UTC), source (`cli` — command argument, `ipc` —
  an address accepted by an already open window over the internal channel, `clipboard` — first
  instance `--clipboard` mode, `settings` — the “Open” test button in settings; an address
  forwarded from the clipboard to a running instance is seen by the receiving window as `ipc`),
  the address before and after preparation (unwrapping of known wrappers and tracking-parameter
  cleaning), the decision (`rule` — a matched rule, its pattern in the `rule` field; `rule-tie` —
  a rule tie; `fallback` — the “if no match” setting mode; `only-running` — the only running
  browser; `picker` — an ordinary picker showing; `user` — an explicit row choice in the picker),
  the target (`target` — only the browser exe file name, no path) and the outcome
  (`launched`/`failed`/`suppressed`/`picker`). A window showing and a subsequent user-choice
  launch are two records in a row: first the route decision, then `user`; cancelling the choice
  (Esc/close) gets no separate record — the showing record (`picker`) stays last. Privacy is
  hard: addresses enter only as scheme and host (`scheme://host`) — path, query, fragment,
  credentials and port are cut off when the record is built; private launches (`--incognito`,
  `-inprivate`, `-private-window`, `--private`) and app-window launches (`--app=`) are not
  recorded at all — neither the record nor the flags; launch error texts are not stored (only
  the outcome as one label); the target profile and container do not enter the journal. Limit —
  1 MiB per file: on overflow the current file shifts to `journal.1.jsonl` (the previous copy is
  replaced), no more than ~2 MiB in total. A journal write error is silently skipped and never
  hinders a launch. The “Openings journal” group is in the “Data” section of the Settings tab
  (after the “Data” group): the switch, a mono path of the file and counters (“N records,
  M bytes”), a case-insensitive substring search over all record fields (time, source, hosts,
  decision, rule, target, outcome), the last 200 records (newest on top) inside the same group
  card in their own 200px scroll area (list scrolling and page scrolling do not conflict — the
  wheel over the list spins the list; the page scrolls whole outside it) as a line “time (without
  T and seconds) · source · reason · target · outcome” with a monospace address line under it
  (long values are cut to the card width, whole in the tooltip) and “Clear journal” with
  confirmation (deletes both files). `--doctor` prints only counters: `journal: on|off`,
  `journal-entries: N`, `journal-bytes: M` — record contents do not enter diagnostics.
- `--version` and `-V` print `switcheroo <version>`.

## Windows and kit components (code state)

- Windows: both windows — picker and settings — and the `--screenshot` windows are created by
  the `anvil-d3d` shell (Direct3D) through the thin `src/d3d.rs` adapter
  (`crate::d3d`: `Options`, `run_with_options`); there is no own Win32 and no manual HWND life
  in the program. Outside Windows the former eframe path is preserved separately
  (`#[cfg(not(windows))]`): the frame bodies of both apps (`logic`/`ui`) are shared between the
  paths, saving on exit in the D3D path goes through `Drop`, in the eframe path through
  `on_exit`. Sizes, bounds, positions and the icon pass to the shell with the same values that
  used to go into the eframe window constructor (base points × zoom, cursor or centre placement
  — `cursor_placement`, `accent::builder_size`).
- The D3D window clear colour of both windows is `chrome::clear_color_of(ctx)`
  (`Content::clear`): the current palette background, including a substituted high-contrast
  palette; in the eframe path the former `clear_color(visuals, MAGENTA)`.
- Elements of both windows are assembled from the `anvil-ui` kit extensions: picker rows with
  the rail (digit, private-launch mask, chevron) and header buttons — `rows_ext`; the picker
  footer, the “All keys” panel and error blocks — `hints_ext`; group cards, frames, dividers and
  settings status rows — `surfaces_ext`; settings tabs, text actions and fields, status rows —
  `controls_ext`; settings dialogs (browser and rule editors, data-reset confirmation, “About”) —
  `dialogs_ext`; the picker search field with its clear cross — `fields_ext`; the remember card —
  `switcheroo_ui::remember_card`. Ours is the content (texts, tiles, previews) and outward actions.
- Keyboard: `Enter`/`Space` with focus on a cross (search clear, “All keys” panel close) or on
  the remember card activates that widget: the global `Enter` launches no browser, the card
  switches once, the search clears by the cross once (the value is emptied by `fields_ext`, the
  picker only returns focus to the field). In the search field `Enter` launches the filtered
  choice, as before; in address editing `Enter` only confirms the edit.
- Kit dependencies in the manifest are in git form pinned to the published revision
  `2786f82a60bfc12c9d753f68b27c6d4e6565b538` (branch `kit/integration`):
  `anvil-ui`, `anvil-d3d` (egui path); the direct `eframe` 0.36.2 dependency remains.
  `anvil-update` is optional and only pulled in by the `egui-ui` fallback. The GPUI path uses
  the local `src/updater`; network access (update checks/downloads and favicon loading) goes
  through the system WinHTTP (`src/winhttp.rs`) — no bundled TLS stack and no third-party DLLs
  beyond the MSVC runtime. SHA-256 and zip for installing an update are direct `sha2`/`zip`
  (deflate only) dependencies. `Cargo.lock` is pinned to the same revision, there are no local
  patches/paths.

## How to register in Windows and become the default browser

Registration is written, needs no administrator rights, current user only (HKCU):

```bash
switcheroo.exe --register
```

The exe that will open links is launched: its path is written to the registry. If the exe later
moves — run `--register` again from the new place.

After that, **the user** appoints Switcheroo the default browser — Windows does not let a
program appoint itself:

1. Settings → Apps → Default apps.
2. Expand the “Web browser” section (in Windows 11 — one of the link types at the top of the list).
3. Choose **Switcheroo** in the list.

Links from other programs now open the Switcheroo window. Unregistering:

```bash
switcheroo.exe --unregister
```

If Switcheroo was the default browser, after unregistering choose another browser in the same
Settings.

Only http and https schemes are registered. The program never registers itself as a handler of
files (.html/.htm) and automatically writes nothing: a local file opens by browser choice only
on an explicit invocation with the file (a command argument — including dragging a file onto
the exe or a shortcut and a manually specified exe in “Open with”) and only with the “Open HTML
files” setting on (see “Local files” below); by default an invocation with a file does not
become a route. Windows `UserChoice` values the program does not write or change, for links or
files.

## Settings and rules

Settings live in one JSON file: `settings.json` next to the exe if such a file exists (portable
mode), otherwise `%LOCALAPPDATA%\Switcheroo\settings.json`; if `%LOCALAPPDATA%` is unset — next
to the exe (writing is atomic: a temp file and a replace). There is no automatic migration
between paths: portable mode turns on by a ready file next to the exe. No file or a damaged one
— the program works with defaults: system theme and language, discovery order, nothing hidden,
no custom entries and no rules. A write refusal in the settings window is visible as a line
under the tabs — “Could not save settings: <error text>” — with a “Retry saving” action (retry
writes to disk only; the change is already applied in memory and creates no duplicates); a
successful write removes the line. In the file: theme and language, browser order, hidden and
removed browsers, the settings window height, custom entries (name, command, arguments), rules
(pattern, target browser, enabled state, action on match, the separate-app-window option — an old
file without the field reads as off, an optional source-app condition), picker window position
and its last position, tracking-parameter cleaning (off by default; an old file without the field
reads as off), the chosen clipboard-shortcut combination (`clipboard_hotkey`, no field — Ctrl+Alt+B
is suggested, but the shortcut itself is not created), ask-on-rule-tie (on by default; an old file
without the field reads as on; off — the first rule in order), the optional decision journal
(`journal_enabled`, off by default; an old file without the field reads as off, the off value is
not written to the file), recognition of local `.html`/`.htm` files and `file://` (off by default;
an old file without the field reads as off) and folder rules for local files (folder, target
browser, enabled state, optional profile), unwrapping of known redirect wrappers and direct
Safe Links passage (an old file without the unwrapping field reads with recognition on) and updates
(checking on, pre-releases, skipped version; an old file without these fields reads with the same
defaults), and the “if no match” setting with the fallback browser and profile (by default — the
picker; an old file without the fields reads the same, the picker value is not written to the file).
In the Settings tab press ⓘ next to a parameter — a compact explanation dialog opens: the heading
is the parameter name, the body is the explanation text whole in ordinary font (long text scrolls
inside the dialog, uncut), closing — the “Close” button, the cross, Esc or a click outside. The page
layout does not change when ⓘ is pressed, and the parameter value does not change. If the journal
is off and empty, its search and list are hidden.

The settings window stretches only vertically (content 300…720 plus its own 36-point window header
on top, width always 440) and fits itself to the active tab/section content: on tab, section,
update-banner or save-error changes the height is recomputed so no empty space remains at the
bottom; above 720 the body scrolls. While a modal dialog is open the window is at least 420 high
by content — dialogs (“About”, editors, confirmations, ⓘ) fit whole; after closing, a short
section shrinks back. A manual resize stays while the content height has not changed;
the chosen content height is remembered at window close. In the “Data” section of the Settings tab:
“Export settings” writes a bytewise copy of the active file into the backup folder
(`settings-YYYYMMDD-HHMMSS.json`) and shows under the buttons the exact path of the created copy
(“Saved:” and a mono path; a long path is cut to the card width, whole in the tooltip/toast).
By default the backup folder is `backups` next to the program exe (owner decision 16.12.2026, like
the journal; if the exe folder is unknown — next to the active `settings.json`). Below the backup
select the card shows “Backup folder” with the path (mono 12.5, ellipsis), a “Choose folder…”
button (native `SHBrowseForFolderW`, starts at the current backup folder) and, once a custom folder
is set, a “Default” button returning to `backups` next to the exe; the choice is stored in
`settings.json` (`backups_folder`; old files without the field use the default). “Open folder”
opens the actual backup folder (created if absent) — only on press, Explorer does not open by
itself on export; the copy select, export, import and “Open folder” all use the same folder.
“Import” first strictly validates the chosen copy and only after confirmation
replaces the active file with it; “Reset settings” returns defaults. Import copies are chosen only
from the backup folder (a select next to the button, no file dialog at import); errors of these
actions are visible as a line in the same section (“Error: …” and detail), long error texts are cut
to the card width with the same full text in the tooltip.

The “Browsers” tab: row order by “Up”/“Down” buttons (newly discovered entries join at the end),
the switch on a row can hide a browser from the picker; “Add browser…” opens the custom-entry editor
(Name, Command — a path as text with a “Browse…” button right of the label: on Windows it opens the
native exe-choice dialog, cancelling the dialog changes no editor field; Arguments — a template with
`%1`; without `%1` the link is appended as the last argument, as for discovered ones). In the command,
quotes around a spaced path, a spaced path without quotes and `%VAR%` variables are understood
(expanded at launch and check), as well as a whole pasted command with the exe in quotes — trailing
arguments of such a string move to the start of “Arguments”. Editor errors are under the field: an
empty command (“Specify a command”) and an exe already in the list (“Such an entry already exists”)
block saving; a file missing on disk is only a non-blocking warning-tone “Path not found” (saving is
allowed: the path may appear later, and in the list such a browser is marked the same). “Refresh
list” re-reads the registry, keeping order and hidden state by exe. In the “…” menu of every row
(custom and discovered) there is “Remove” with confirmation (a custom entry also has “Edit…” there):
hiding by switch and removing differ: a hidden browser is visible in settings but not in the picker;
a removed discovered one goes to a tombstone and is visible in neither, and “Refresh list” restores
it from the registry (visible, at the end of the order), never duplicating an entry with the same exe
and a repeated refresh changes nothing. A custom entry on removal is simply gone. “Default
browser…” opens “Settings → Default apps” — the user appoints Switcheroo the default browser. Beside
it the “Register…” text action registers Switcheroo as the http/https handler (the same path as
`--register`) and shows the result as a line under the actions: “Link handler registered” or the error
text. Under the actions — the same diagnostics as `--doctor`, next to each action: registration
separately (“current exe” / “another exe” with its mono path / “not registered” / “unknown”) and for
each scheme separately the default choice (“Switcheroo” / another ProgId in mono / “not assigned” /
“unknown”). After registration and on return of focus from Windows Settings (window activation
observer re-reads the diagnostics, backup list and running browsers) the diagnostics update
immediately, so a stale “another handler” no longer sticks after changing the default browser in
Windows. When http/https still point to another handler, a hint below the diagnostics says to
change it in Settings → Default apps (`UserChoice` values the program only reads — never writes,
Windows blocks changing them programmatically).

The “Rules” tab: the pattern is `[=]host[:port][/path]`. Normalisation: the host is lowercased, a
trailing host dot is dropped; the path is as entered (case-sensitive); the host is taken from an
http/https link the same way (the port — explicit or by scheme, the path — without query and
fragment). What the pattern host part means:

- `youtube.com` and `*.youtube.com` — this domain and all subdomains;
- `ru.youtube.com` — this host and its subdomains (a bare pattern of three or more labels);
- `=ru.youtube.com` — only this host, no subdomains (`=` allowed only as a single leading prefix;
  the editor hint is “Only this host”);
- `*.com` — zone: any host ending in `.com`;
- `*.co.uk` — domain suffix: `co.uk` and all subdomains;
- a host mask with `*` and `?` outside a leading `*.` — comparison with the host whole, inside a
  label: `*` — any characters except a dot, `?` — one character except a dot (for example,
  `exam?le.com`, `*.*.example.org` — exactly two labels before the domain; the hint is
  “Host mask”); the mask does not cross a label boundary.

Optional refinements after the host (without them the pattern is the old one — any port and path):

- port `:3000` — only this port of the link (http/https without an explicit port — the scheme port:
  `example.com:443` matches `https://example.com/`, but not http); `*`/`?` are also possible in the
  port (`:30*0`), and `:*` is any port;
- path `/docs/*` — only this path (glob: `*` crosses `/`, `?` — one character except `/`; the path
  is case-sensitive, the link query and fragment do not enter the comparison). A single-label host
  with port/path is exact (`localhost:3000`, `localhost:3000/docs/*`).

The more specific wins (one resolver of the full address and source — live entry, IPC, link
testing and the remember preview decide identically): an exact host (`=…`) beats a domain, a domain
beats a zone; then specified port and path (more specific is stronger: an exact path beats a masked
path); within domains more labels is stronger, then mask literalness; on a full pattern tie a rule
whose source condition matched beats a general rule without a condition, then — the earlier rule in
the list; disabled rules do not participate. For patterns without port, path and masks the order is
the old one. If the top specificity coincides for rules with different targets (another browser,
profile or container), with the “Ask on rule tie” setting on (on by default, see below) the picker
shows only the tied choices instead of launching the first; the setting off returns the old order —
the earlier rule wins. The same browser with the same profile and container is not duplicated as a
choice.

Source-app condition: at entry the program determines the Windows foreground window's app (an
estimate by the foreground window at launch, before Switcheroo takes focus; window titles are not
read or stored) and carries its normalised exe with the address along the route, including to a
second instance over the channel. A rule without a condition — the old behaviour for any app. A rule
with a condition fires only when the source matched: a full path is compared whole (case and
separators do not distinguish), a single-file-name condition — by file name in any directory. An
unknown source (no foreground window, the process did not open, the foreground window is Switcheroo
itself, non-Windows) never matches a condition: the next general rule or the picker works. Old
settings.json files without the field read as rules without a condition; rules remembered from the
picker get no condition. Rule order changes with the “Up”/“Down” buttons on the rule row and is saved
immediately. Under the pattern field in the rule editor is a live hint (“Only this host”, “Domain and
all subdomains”, “Any host in the .com zone” or “Host mask”, plus a specified “port …” and
“path …”). Rule-editor errors: “Specify a pattern”, “Invalid pattern”, “Specify a browser”. A
normalised duplicate — the same rule at another entry (host case and trailing dot do not distinguish;
`*.youtube.com` equals `youtube.com`, an exact host does not; the port is significant —
`youtube.com:8443` is not a duplicate of the bare `youtube.com`, and the path is significant whole
and case-sensitive; another profile of the same pattern is not a duplicate; another source condition
of the same pattern and profile is not a duplicate either — such rules coexist) — the error “Such an
entry already exists” under the pattern field, saving unavailable; editing the rule itself with the
same pattern is allowed. Existing saved patterns: rules saved by the shipped editor of previous
versions contain no port or path (the editor cut the port on save and rejected the path), so they
behave exactly as before. Otherwise — only in a manually edited or imported `settings.json` (the file
format is unchanged): a pattern with a port (`youtube.com:8443`) used to match any port, now matches
only this port — a narrowing, the rule does not widen; a pattern with a path (`youtube.com/watch`) used
never to fire (an unparsable pattern was skipped), now fires only on this path — such a “dead” rule
comes alive on its path, worth checking after updating. Any rule can be checked in the “Rules” tab
in the link-check field: enter an address with the needed source, port and path — the result line
shows which rule and browser will fire (or the picker). Between the editor's pattern and browser is
the “Source app” field (the secondary “Browse…” button opens the native exe-choice dialog, text entry
is equal): empty — the hint “Any app”, a path or file name — the hint “Only from the {file name} app”;
the rule row shows the condition as a second line “· from the {file name} app” (the full path in the
tooltip). In the rule editor there is also a “Action” drop-down: “Open immediately” (open in the rule's
browser with no picker — the old behaviour), “Show picker” (the picker with the rule's browser,
profile or container preselected; an unavailable choice falls back to the browser row) or “Do not
open” (a match ends the launch with no window and no opening). Old settings without a rule action read
as “Open immediately”. Under the list — the “Open as a separate app window” switch with the note
“Without browser panels (--app=link); the profile is preserved. Only for Chrome, Chromium, Brave,
Vivaldi and Edge.”: a ticked option launches the rule target as a Chromium app window without panels
(`--app=URL`, the address exactly once as this argument's value, the chosen profile passed as usual).
The switch is available only to known supported browsers and not with the “Do not open” action; for
other browsers and custom entries it is off and not saved. With the “Open immediately” action the app
window opens with no picker; with “Show picker” (and with `Shift` over a direct rule) the picker
preselects the target, and confirming it opens a separate app window, while any other choice is an
ordinary launch of that choice; privacy does not combine with the app window until a joint launch is
confirmed: the first private attempt on a matched choice (`Alt`+digit, mask) shows the reason and
launches nothing (neither the link, nor the recent choice, nor a rule), an explicit repeat of the same
action after the refusal opens privately with an ordinary window and no app window. Changing the
address by editing (F2) does not carry the app-window intent from the previous address. An unsupported
combination (a browser outside the list, a custom entry, a choice with a container) makes no direct
launch: the route goes to the picker, and in the preselection the app window is not promised. The app
window address is the same launch address as the ordinary route: a corporate Safe Links wrapper goes
out as the original bytewise by default (in the picker — by the mode switch), cleaning applies to the
real address inside it. Old `settings.json` files without the app-window field read with the option
off, the old behaviour unchanged.

Post-rule stage — address replacement and a protocol app (module `src/url_rewrite.rs`). The rule
editor's “Target” select: “Browser” (the old target), the presets “Spotify”/“Zoom”/“Telegram”/
“Steam”/“Twitch”/“Discord” or “Custom protocol…” with a prefix field (`spotify:`, `zoomus://`,
`tg://`, `steam://`, `twitch://`, `discord://` — the scheme in lowercase, then `:` and an optional
`//`; anything else is rejected with the “Invalid protocol” error). Choosing a preset fills the
prefix, the replacement fields and the live-test example; everything is editable by hand. Under the
app window — the “Address replacement after the rule” section: “Find” and “Replace with” fields (an
empty “Find” — no replacement, an empty replacement with a non-empty find — deletion) and a
“Replacement check” with an example-address field: the result, “not found” or the refusal reason are
visible as you edit. Order is strict: a known wrapper is unwrapped, tracking parameters are cleaned,
the rule is chosen by the prepared address and its original host — and only then is the stage applied
exactly once; the result is not re-routed (a new host chooses no other rule, there is nothing to loop
routing with). Replacement is literal over the whole address (all occurrences); there are no regular
expressions — the `regex` crate is not among the program's allowed dependencies, no new dependencies
were added. An address after replacement longer than 8192 bytes, with spaces/control characters or
backslashes, is not launched: the route goes to the picker, the original address is not silently
opened. Presets turn a web address into an app address by the suggested replacement: Spotify
`https://open.spotify.com/` → `spotify:`, Zoom `https://zoom.us/` → `zoomus://zoom.us/`, Telegram
`https://t.me/` → `tg://resolve?domain=` (the rest of the path after `t.me/` whole — the `domain`
value, extra segments are not cut off), Steam `https://store.steampowered.com` →
`steam://openurl/https://store.steampowered.com` (any store page is opened by the client), Twitch
`https://www.twitch.tv/` → `twitch://stream/` (channels only; `/v/` recordings and clips are not
covered) and Discord `https://discord.com/channels/` → `discord://discord.com/channels/` (server and
channel — as in the link). Without a replacement the protocol is built by changing the scheme: a prefix
with `//` keeps the address as-is after the scheme (`zoomus://zoom.us/j/…`), a prefix without `//`
drops the host (`spotify:track/…`); with a replacement the result must start with the same prefix.
Opening the app is `explorer.exe` with the finished address as one argument after validation; the
program touches no network thereby, the journal on refusal writes only the reason (no original
address), and only the stage result goes to launch. The scheme handler is pre-checked in the registry
(HKCU/HKLM `Software\Classes\<scheme>` with a `URL Protocol` value): not registered — opening refuses
before launch, the route goes to the picker (the original address is not silently launched by a
browser), and link testing shows the outcome “picker — rule …, protocol app unavailable” and the
details line “Protocol app unavailable: the handler is not registered.”. In `settings.json` the stage
is the rule's `rewrite` (`find`/`replace`) and `protocol` fields; old files without them read with no
stage, the old file shape unchanged. Conflicts are resolved thus: a valid stage outranks the wrapper
policy (the replaced real address launches, not the original Safe Links/Facebook wrapper) and cleaning
runs before the stage (the stage sees the already cleaned address); explicit picker actions remove
the stage — the mode caption/`Ctrl+O` on first click, the “Original” switch and F2 edit confirmation
(a manual address is not re-run through the stage); an asking rule tie skips the stage until a choice
is made (the tester explains this with its line), with the setting off the first rule wins and its
stage applies; held `Shift` still shows the picker — an http stage in it launches by the replaced
address on any confirmed choice, a protocol stage does not go into the showing (a browser will not
open such an address) and the showing goes by the prepared address as usual; the “Do not open” action
never carries the stage (the editor on save removes it together with the app-window switch, the
runtime ignores a saved stage — the explicit ban cuts the launch and no original address leaks into
an app). In link testing the protocol outcome is “Will open: the … app — rule …”, on a stage refusal
— the picker marked “address replacement did not work”, and details show the chain to the launch
address with the “(after the rule)” suffix and the lines “Replacement by rule “…” → “…” : {address}” /
“not found” / the reason and “Protocol app: {address}”. The link-check group on the tab shows the
outcome for the address under the field: “Will open: …” — the chosen browser and rule, the picker
(including when the rule's browser is unavailable; for “Show picker” — with the target preselected;
for a supported app-window combination — with the “as a separate app window” or “then as a separate app
window” suffix) or for “Do not open” — “Will not open — rule …”; at equal top specificity with
different targets and the tie setting on — “Will open: picker — several rules matched ({patterns})”;
with no matched rule the outcome of the “If there is no rule” setting: “Will open: {browser} — the only
running browser”, “Will open: {browser} — fallback browser”, or the picker with a reason (“fallback
browser unavailable” / “fallback browser not chosen” / “several browsers running” / “no browser
running”) — the app window is never inherited by a fallback launch. Under the address field — the
check source (“Source app”, “Browse…” or typed input; empty — “Source: any (unknown)”, rules with a
condition do not match at it; set — “Source: {file name}”): testing decides by the same resolver as
live entry. Under the result line — “Details”: expanded details (collapse with “Hide details”, state
only for the showing) show the address chain (original address → known-wrapper unwrapping →
tracking-parameter cleaning → launch address with the wrapper policy accounted) and why this result
was chosen (the rule, its action, priority by class/port/path/labels/exact-host axes and the source
condition; at an equal-strength tie — the competing targets “pattern → browser” and the consequence
of the `ask_on_rule_tie` setting: on — a picker with only the tied choices (the full list — by the
“Show all” action in the picker), off — the first rule in the list wins and the tester explains
exactly the order) and the verdict of every rule in list order (matched and chosen / equal-strength
tie / matched weaker / disabled / source did not match / unparsable pattern / host, port or path did
not match) with its priority and source. The explanation calculation is the same general resolver
with the tie as routing and the picker (`check_url_source` over `resolution_for_url_source`/
`ranked_rules_*` in `src/rules.rs`), there is no separate copy of rank/choice logic; the showing itself
opens nothing — launch is only by the “Open” button in the field. “Open” inside the field on the right
opens the address by the same route as a launch with a link, with the tester's source instead of the
foreground window and a Shift snapshot at click time (a bare host/path is understood as `https://…`;
an empty address — “Enter an address”, an unparsable one — “Invalid address”, the button disabled
thereby). A match is checked before the picker: matched with the “Open immediately” action and the exe
exists — the link opens immediately; exception — held `Shift` at link opening: it one-time raises any
matched action (including “Do not open”) to the picker with the rule target preselected, without
changing the rule itself (see above and “Limitations” about the key snapshot); otherwise the picker is
shown, and the rule's browser is preselected in it if visible in the list (both when the direct launch
failed and when the rule's browser exe is absent on disk). Rules remembered from the picker are
ordinary rules of this tab: edited and deleted here; re-remembering the same host replaces only the
same rule (the same pattern and profile) and puts it first in the list — competing previous rules stay
in their places, the remember card warns about them (see above).

If no rule matches, the “If there is no rule” setting decides (Settings tab, after the “Links”
group; one algorithm for a launch with an argument, an address over the internal channel into an
already open window, and link testing): “Picker window” — the old behaviour and the default;
“Only running browser” — the link opens immediately in the only running available browser (visible in
the picker, exe on disk, the process determined by the exe file name, as the “Running” status in the
picker; hidden browsers do not count); “Chosen browser” — the link opens immediately in the fallback
browser with the chosen profile and container (the “Fallback browser”/“Profile”/“Container” selects in
the same group; the default profile — the browser's effective profile). No guessing: not exactly one
available browser running, the fallback browser not chosen, unavailable on disk or its profile not
found, or a direct launch failing — the picker opens (on a launch error and unavailability — with this
target preselected, if visible). A matched rule is not overridden by this setting: “Do not open” on a
match still ends the launch without opening — including an address accepted by an already open picker
over the internal channel — and held `Shift` always outranks a fallback launch and shows the window
(see above); the setting itself changes no rules. An address accepted by an already open picker is
decided by the same algorithm: running state is taken by a fresh process snapshot for this request
(not the showing's snapshot from when the window opened), an explicit target — a rule or the fallback
browser — is looked up in the full list including hidden in the window, and only a visible available
browser counts as the only running one. The app-window intent (a rule with the “Open as a separate app
window” option) lives only with the matched rule and its exact preselection: fallback and only-running
launches do not inherit it, address editing (F2) and a new address over the channel do not carry it to
another rule.

The Settings tab is divided by a left vertical section list (112 logical px; the second horizontal
tab strip over the scroll is gone; “Appearance” opens): on the left, items “Appearance”, “Behavior”,
“Data” and “Updates” (the active one is filled `raised`, with an accent strip 3×16 and a dot on the
left; a click/Enter/Space switches the section and resets the right panel's scroll to the start, the
section list stays in place while scrolling — only the content on the right scrolls, about 290 px):
“Appearance” (the “Appearance” group), “Behavior” (the “Links”, “Behavior” and “Hotkey” groups),
“Data” (the “Data” and “Openings journal” groups) and “Updates” (the “Updates” group and the “About”
row). In the narrow right column, setting rows are vertical: the label on top, a full-card-width
control (selects 258 logical px) under it; long switch labels wrap whole, uncut. Groups: “Appearance” —
Theme (System/Light/Dark/High contrast), Language (Russian/English), Text size (100%/125%/150%),
Picker row density (Compact/Large — picker row heights 52/44 or 80/56; picker window width 440 or 560)
and Window position (“Picker window position”: At the cursor — the window at the cursor point, as
before, by default and in an old settings file; Screen centre — the centre of the active monitor's
work area at the cursor; Last position — the window opens at the outer place where it was left last
time: the actual position after a manual move is saved at picker close (a successful launch, Esc and
an ordinary close) and restored clamped into the current monitor's work area; if there is no save yet
— the centre of the cursor monitor's work area; the values in “Appearance” are shown as drop-downs
under the row labels), applied immediately and also acting on the next picker; the open window grows
proportionally to the scale thereby (the same number of points in the window, the layout does not
break), the open settings window regrows in place with its previous height; a separate “Links” group —
the “Unwrap redirects” switch (on by default; when off, the second is unavailable), “Safe Links directly”
with an ⓘ explanation about the local recognition of Outlook Safe Links and Facebook and the launch
policy (see the known-wrappers description above) and “Ask on rule tie” with an ⓘ explanation about an
equal-top-specificity tie (on by default; off returns the old “the first rule wins” order) and “Open HTML
files” with an ⓘ explanation (off by default; see “Local files” below); a separate “Hotkey” group — the
“Link from the clipboard” row with the chosen combination (Ctrl+Alt+B is suggested by default) and the
“Record”, “Create shortcut” (if its own already exists — “Update shortcut”) and “Delete shortcut”
buttons: “Record” waits for the next combination with Ctrl, Alt or Shift and a letter, digit or F1–F12
(Esc cancels recording, an unsuitable key shows the reason), the chosen combination is saved immediately,
but the shortcut is created only by the create button. The button creates its own
`Switcheroo\Switcheroo.lnk` shortcut in the current user's Start menu (programs → Switcheroo) with the
target — the current exe, arguments exactly `--clipboard` and the chosen hotkey; Windows holds the
combination itself, no constant Switcheroo process is needed. Under the buttons — the file state and
the action outcome: a foreign or unreadable file at this path the program neither rewrites nor deletes
(the buttons are unavailable, the reason is visible there), and after writing the shortcut is re-read
and verified. Delete-shortcut by button can delete only its own; deleting the file manually in Explorer
is also possible — settings will immediately show “not created”. If the combination is already taken by
another program, Windows may show no error on creation: the shortcut appears but the key will not fire —
then choose another combination with “Record” and update the shortcut. An inadmissible combination does
not save the recording: the previous choice stays, the refusal reason is a line in the card; a recorded
combination is written into the shortcut whole — after an update the previous combination does not stay.
Shortcut lifecycle: the target is the exe's absolute path at creation time. A rebuild and program update
at the same path are picked up automatically (the version is not stored in the shortcut). After moving
the exe to another directory with the same file name the shortcut is recognised as its own, and the
“Update shortcut” button repoints it to the current exe; after renaming the exe (another file name) the
previous shortcut is foreign — the program does not touch it. A portable move carries only the chosen
combination from settings.json: there is no shortcut file at the new place (state “not created”) —
create it with the button; a manually copied shortcut from the old machine after a move is fixed by the
same update button. If the user deleted `Switcheroo.lnk` manually, the status honestly shows “not
created”, and the buttons stay working (creation recreates the file). If the exe is deleted or renamed,
the hotkey launches nothing (Windows will show a missing-target error); a foreign file with another name
will never launch the shortcut — its target is exactly one, written at creation and verified after
writing; below — the “Data” section (settings export, import and reset, see above) and the “About”
row with the version, opening program information.

Links: in the Settings tab the “Links” group with the “Remove tracking parameters” switch (off by
default) and an ⓘ explanation. The switch on applies immediately and is saved; cleaning runs before
routing at every entry (see above), signed links are skipped whole (a signature only by known
parameter names — see above).

Local files: in the Settings tab the “Links” group, the “Open HTML files” switch (off by default; an
old file without the field reads as off, the off value is not written to the file) applies immediately
and is saved. The switch on recognises only two forms of one local file: a `file://` address (host
empty or `localhost`) and a bare path to a file (absolute, or relative — from the caller's current
directory; in quotes at the edges — with quotes) with a `.html`/`.htm` extension (case does not
matter); a query `?…` and fragment `#…` do not enter the path. With the switch off an invocation with
a file does not become a route (journal and exit code 1, no window opens); with it on it rejects a
nonexistent file (including a folder named `*.html` — a file is needed exactly), network paths
(`\\server\…`, `//server/…`, `file://server/…`), devices (`\\.\…`), a drive-relative path
(`C:file.html`), segments with Windows-forbidden characters or with `:` (ADS streams) and addresses
with broken percent encoding — journal and exit code 1; long paths are checked with the `\\?\` prefix.
A ready file goes by a separate route: domain rules do not match it, the “If there is no rule” setting
does not apply to it, tracking cleaning and known-wrapper unwrapping do not apply to files (the launch
address is `file://` as it came or assembled from the bare path bytewise unchanged). In the picker the
header shows the file name and folder with a monospace tail (the full address — the header tooltip,
`Ctrl+C` copies the launch address); the pencil and `F2` are dimmed and do not start editing — edit
validation stays strict http(s), as for links; the favicon is not loaded (a file has no http source),
the recent choice by file (MRU) is neither written nor read. Direct launch with no window is only by a
matched folder rule with no held `Shift` at open time; `Shift`, an unavailable rule target and a launch
error open the picker (with the rule target preselected where visible). The remember card for a file is
“Remember for this folder” with a folder preview: ticked and successfully written, it writes a folder
rule for the file (acting on the folder itself and subfolders; the deepest folder wins, at equal depth
the first in the list; comparison is case-insensitive by separator boundary), not a domain rule; there is
no warning about a winning domain rule for a folder. The folder-rules list is in the “Rules” tab in the
“Folder rules” group (folder, target browser and profile, enabled switch, removal with confirmation);
a folder cannot be created there — only from the picker, and changing the target is by removal and
re-remembering. To a second instance the file is forwarded by the same IPC channel (absolute forms
only: a relative path the sender resolves from its own directory before forwarding), the receiver repeats
the gate by its own settings and rejects the file whole, without replacing the shown link and draft. The
link tester in settings and clipboard mode stay http(s)-only: a file form there is “Invalid address”/
refusal, as before. Registering itself as a file handler the program offers nowhere: no automatic or
button path exists — only an explicit invocation by command argument.

The “Rules” tab is arranged like “Settings” (15.12.2026): on the left a short vertical section list
“Sites”, “Folders”, “Test” (opens “Sites”), on the right — the chosen section's content with its own
scroll (the section list stays in place). “Sites” — the “Site rules” group, the rules card and
“Add rule…”; “Folders” — the “Folder rules” group; “Test” — the “Link test” group (the address field
full width, the “Open” button in its own row under it). In the narrow right column a rule row is
two-line: the pattern and “Up”/“Down”/“…” on top, the status with the target and the switch below; a
folder-rule row — the previous two-line with the switch and removal. Screenshot scenes:
`--settings-scene rules`, `rules-folders`, `rules-check`.

In the Settings tab in the “Behavior” group after “Links” — the “If there is no rule” row with a
drop-down “Picker window” / “Only running browser” / “Chosen browser” (applies immediately and is
saved, like the “Appearance” values). In “Chosen browser” mode under the row are the “Fallback
browser” (“Not chosen” — no target, the route leads to the picker), “Profile” and “Container” selects
(by default — the browser's effective profile; rows visible when profiles and containers exist, as in
the rule editor). Changing the fallback browser resets profile and container; leaving to another mode
and back does not erase the fallback target. By ⓘ — an explanation about the picker on ambiguity,
unavailability, launch error and the always-on window by `Shift` (see above, “Rules”).

Updates: in the Settings tab the “Check on startup” (on by default) and “Offer pre-releases” (off by
default) switches. Checking runs when the settings window and the picker window (GPUI) open, in the
background and only if the first switch is on; the picker is not delayed by it: the program looks at
the releases (GitHub Releases) of the AgitAngst/Switcheroo repository; an available update shows a
banner at the top of the settings window — under the tabs, on all tabs — and first in the picker, over
the address header (visible also with an empty list, on a launch error, and while editing the address;
the picker grows by the banner height, within 720 and the work-area ceiling): “Install” downloads the
release archive `switcheroo-<version>-windows-x64.zip`, verifies `SHA256SUMS` and installs the new
version (download progress in percents in the banner), then the banner changes to “Update installed —
Restart the program to move to v…” with a “Restart” button: it launches the new exe with the same
arguments and closes the current window, the app exits; update traces (`*.old-<time>`, the
`.anvil-update` folder) are removed at the next ordinary launch of any mode (not only opening settings).
An install error — the “Update failed” banner with “Retry” and “Hide” in both windows; a restart error
in the picker is shown as the line “Could not restart: …” in the banner itself (there is no toast in
the picker). “Later” hides the banner, “Skip this version” remembers the version and does not offer it
again on auto-check; “Install”/“Restart”/“Retry” are the banner's primary buttons. A manual check is
the “Check for updates” button in “About”. With no network or a GitHub error the picker does not
suffer: a check error there is not shown (it checks in the background, the banner appears only when an
update is really available); in settings a check error is visible only as a quiet line under the banner.
In settings for updates are stored: the check enabled state, pre-releases and the skipped version.

### Profiles and containers

For browsers with several profiles, in the picker under the browser row expand profile sub-rows
(Chromium: Chrome/Edge/Brave/Vivaldi/Chromium from their `User Data` — the list is taken from
`Local State`, the name from it or from `Preferences`; Firefox, Zen and Waterfox — from
`profiles.ini` and, when a profile entry carries a `StoreID`, from the new profile manager's
`Profile Groups\<StoreID>.sqlite` database (`Profiles` table) — the two lists are merged
without duplicates by profile path and the name comes from the database; the database is
read read-only through the Windows system SQLite (at most 8 databases and 16 open attempts
per discovery, at most 128 viewed rows per database; paths with NUL or invalid UTF-8 are
rejected), and when it is unavailable the previous
`profiles.ini`-only list is kept). The browser row launches the default profile (native, or the one chosen by radio
button in the “Browsers” tab), a sub-row launches its own profile: Chromium gets
`--profile-directory=<folder name>`, Firefox — `--profile <profile path>`.
With Firefox's standard Windows command, Switcheroo keeps `-osint -url` for ordinary links.
For a specified profile or private window it omits `-osint` and passes the link once,
after `-url` or `-private-window`. In settings each profile
can be hidden from the picker and appointed the main one; all profile groups in settings start
collapsed (including single-profile ones) and expand by the chevron in the first slot of the browser
row's rail or by clicking its icon; in the picker groups also always start collapsed; under the
profile list — the “Profiles in browser…” / “Profiles in browser…” button, opening the browser's
profile-management page (`chrome://settings/manageProfile`, `edge://settings/profiles`,
`about:profiles`). A single-profile browser has no sub-rows, and custom entries have no profiles.
For Chromium profiles with an account photo on disk the sub-row and the settings row show the real
profile picture (24 px); for Firefox profiles there is no picture — only the name; for containers
with a set colour — a dot of the container colour.

Under a Firefox profile its containers are shown: a container is launched by a link of the form
`ext+container:name=…&url=…` — such an address is handled by the **“Open external links in a
container”** extension (it, not Firefox itself, opens external links into containers: containers in
the browser without it work, an ordinary launch into a profile too, but a link into a container
cannot be opened without it). On a container row in the picker, as a second line, stands “Extension
needed”, and the exact tooltip — in the tooltip on the row name; the same tooltip stands in the
tooltips on the full name and full id of a container row in the settings “Browsers” tab. Privately
into a container cannot be opened: a private window does not support containers — on container rows
the mask is dimmed, and a click on it (like Alt+digit) shows the message “Private container
unavailable…” and launches nothing: neither an ordinary session, nor another profile instead of the
chosen one. The same for browsers without a known private flag (custom entries and stems outside the
table above): a private launch of a browser row, profile or container of such a browser does not open
at all — the message “Private launch unavailable: no known private-launch flag for this browser; the
link was not opened. Open the link by choosing the row normally.”; the link is not opened thereby, MRU
and a rule are not written, and an explicit ordinary choice of the same choice by row opens in an
ordinary session. A rule and remembering from the picker store the chosen profile and container; a
rule row in the “Rules” tab shows “Browser · Profile” (and the container, if set). Opera is not
supported.

## Commands

| Command | What it does |
|---|---|
| `switcheroo <url>` | The browser-picker window for this link; a local `.html`/`.htm` file or a `file://` address — the same window only with the “Open HTML files” setting on (see above) |
| `switcheroo --version`, `-V` | Prints the version |
| `switcheroo --register` | Registers as the http/https handler (HKCU, the current exe's path) |
| `switcheroo --unregister` | Removes only its own registration keys |
| `switcheroo --settings` | The settings window (browsers, rules, appearance) |
| `switcheroo` (no link) | The picker window with no address (“No link selected”); a click launches the chosen browser empty |
| `switcheroo --clipboard` | Takes exactly one link from the clipboard and shows the picker for it (forced) |
| `switcheroo --list-browsers` | The found-browsers list with no window: name, exe, argument template, `default`/`available`/`missing` marks |
| `switcheroo --doctor` | Headless diagnostics: version, exe path, settings.json path and whether it exists, whether the file parses (error kind only), whether the ProgId command exists and whether its path matches the current exe, the ProgId from UserChoice (http/https, read-only), the found-browsers count and rule/custom-entry/profile counters. Exit code 1 — only on a settings.json read/parse error |
| `switcheroo --screenshot <file|folder> [--theme light\|dark\|hc] [--lang ru\|en] [--scene list\|collapsed\|empty\|empty-hidden\|search-empty\|error\|settings\|search\|help\|help-small\|help-min\|save-error\|remember-warning\|url-edit\|cleaned\|wrapped\|local-file] [--tab browsers\|rules\|program] [--dialog editor\|rule\|about] [--scroll-bottom] [--remember] [--save-error] [--favicon] [--scale 1.0\|1.25\|1.5] [--density large\|compact]` | Window screenshots on fictional data (for layout checks; a folder — all four theme/language combinations; the `settings` scene — the settings window with the initial `--tab` tab, `browsers` by default; the `empty` scene — no installed browsers, `empty-hidden` — all hidden or removed, `search-empty` — search with no results and live browsers; the `search` scene — the picker with active search; `help` — the picker with the “All keys” panel open; `help-small` — the same window 240 high with the list scrolled to the last item; `help-min` — the minimum 180 window with the scrolled list; `--dialog` opens the browser editor, rule editor or “About” over it; `--scroll-bottom` — the settings scene scrolled to the tab bottom (the “System settings” group in frame); `--remember` — a picker screenshot with the remember tick and the rule preview line; the `save-error` scene — the picker with the “Browser opened, but the rule was not saved” block, `remember-warning` — the remember card with the winning-rule warning, `url-edit` — the picker with the address-edit field and a confirmation error, `cleaned` — the picker with the tracking-cleaning indicator row under the header, `wrapped` — the picker with a corporate Safe Links wrapper (real address in the header, “Will open through Safe Links” launch mode), `local-file` — the local-file picker (file name and folder in the header, the “Remember for this folder” card, no edit pencil and no cleaning/wrapper indicators); `--save-error` with the `settings` scene — the save-refusal line under the tabs; `--favicon` — a picker screenshot with a fictional site icon by the host; `--theme hc` — high contrast from the machine's system colours, files suffixed `-hc-`; `--scale` — screenshot text scale, a proportionally larger PNG with the same layout; 1.0 by default; the screenshot window, as in the former eframe, is limited by the full size of the largest monitor in points (at 2560×1440 and 125% DPI — 1152 points = 1440 px), so scenes above the ceiling give a PNG of the former height; `--density` — picker row density (large — a 560 window and 80/56 rows), composes with `--scale`) |

## Limitations

- Links — http/https only; local `.html`/`.htm` files and `file://` — only with the “Open HTML
  files” setting on (off by default) and only existing local files, network paths are not accepted;
  the program never registers itself as a file handler (registration is http/https only, see above).
  Default appointments are the user's in Settings — the program does not appoint itself the default
  browser.
- Tracking-parameter cleaning (when on in settings) does not touch only links with a recognised
  signature (`signature`/`sig`/`X-Amz-*`, `AWSAccessKeyId`, `GoogleAccessId`, `hmac` in the query) —
  such an address opens as-is; an unrecognised signature is cleaned by the general rules, like an
  ordinary link. A direct launch by an “Open immediately” rule with cleaning on goes with no picker:
  a corporate wrapper launches as the original bytewise, and the cleaned real address is available
  only by choice in the picker (the indicator with the original — there).
- Wrapper recognition is only the listed Outlook Safe Links and Facebook above (https, exactly one
  target parameter, nesting up to three layers, no network requests): other shorteners, lookalike
  domains, http wrappers and double encoding are not unwrapped — the link goes as it came.
- A link into a Firefox container does not open privately (a private window does not support
  containers): the picker reports the limitation and launches nothing instead of the promised private
  container. The same for a private link in a browser without a reliably known private-launch flag
  (an unknown stem or a custom entry): the window reports “Private launch unavailable: no known
  private-launch flag for this browser; the link was not opened. Open the link by choosing the row
  normally.” and launches nothing instead of the promised privacy; unchecked flags are not added.
- A separate app window (`--app=URL`) is promised only to known supported browsers (Chrome,
  Chromium, Brave with Beta/Nightly, Vivaldi, Edge — not custom entries): for other browsers, custom
  entries and a choice with a container the app window is not launched; the direct route goes to the
  picker with no app-window promise, and an ordinary launch from it — only by an explicit row choice.
  The mode was not verified by a live launch in a real browser (the assembled arguments were verified:
  the address exactly once as the `--app=` value, the profile before it; a private flag does not combine
  with `--app=` — a refusal with a reason, then an explicit repeat opens privately with no app window).
- `Shift` at link opening is a snapshot of the key state at handler-process start on Windows
  (`GetAsyncKeyState`, only the senior “key held” bit), not intent detection: pressed after the click
  but released before the process started, it may miss the snapshot; held at start — it hits, even if
  released right after. States from other sources (Sticky Keys, on-screen keyboard, synthetic
  automation events) are visible exactly as Windows reports them at that moment. Outside Windows the
  snapshot is always empty (no detector). At a second instance the flag is carried by the IPC v2
  message, so the receiver takes no repeated snapshot.
- Only one windowed instance runs at a time: a second GUI launch with a link forwards a message to
  the already open window (the picker applies it, settings close and the address goes on by the route)
  and exits 0; with no link a second launch raises the already open window (a hidden one is shown, a
  minimised one restored) and exits 1. A hung background instance with no window (holding the
  single-instance mutex `Local\SwitcherooSingleInstance`, so new launches exited “already running” and
  links were lost) heals itself: if the mutex is taken and there is no “Switcheroo” window, the launch
  waits up to ~2 s for a window/mutex release, then ends such background `switcheroo.exe`/
  `switcheroo-gpui.exe` processes (except itself) and starts; if the mutex is still not released — it
  opens the window without it. “Restart” after an update launches the new exe flagged
  `SWITCHEROO_AFTER_UPDATE` and waits up to ~5 s for the old instance to exit. The Anvil kit (`gpui-kit-v0.2.0`):
  if the window did not open or the app is left with no windows, the process prints the reason and
  exits instead of hanging in the background. Headless commands (`--version`, `--list-browsers`,
  `--register`, `--unregister`, `--screenshot`) are not blocked. The exception to the transition with
  no second process is the empty picker with no available browsers: its “Open settings” button opens
  settings in the same process, after they close the link goes again by the normal route, and an address
  sent over the channel already into the settings window wins over the saved one (the last one defines
  the state, as everywhere). A channel message carries the address with context (entry source and
  `force_picker` — a snapshot of the sender's held Shift, off by default; with it any matched rule's
  action one-time turns into the picker with the target preselected): format v2 — JSON in one message,
  former single-address messages read as contextless; context is not lost on address replacement at
  any transition, the receiver takes no repeated snapshots.
- The source by foreground window is an estimate: if the link was opened not by the process that was
  foreground at entry (a shell, a terminal, an intermediary chain), a rule condition may not match or
  may match the shell instead of the real app. Window titles are not read or stored; outside Windows
  the source is always unknown.
- The list is `StartMenuInternet` entries: a browser without such an entry will not appear; a row's
  icon is the browser exe's real icon, and if it could not be extracted (no file or icon) — the kit's
  neutral mark (a square with the general window icon).
- Third-party choosers unknown by exe name (not `switcheroo`, not `browserchooser`, not
  `browserpicker`) are not excluded from the list and may end up there.
- “Domain → browser” rules exist (see “Settings and rules”), and remembering a choice per site is
  also implemented — the remembered choice is written as an ordinary rule and is editable and deletable
  in the “Rules” tab.
- A custom entry: the native “Browse…” by the “Command” field works only on Windows; outside Windows
  the command is typed as text (quotes, spaces and `%VAR%` are still understood in the field).
- Updates are checked only at window opening (settings and, in the background, the picker — see
  “Updates” above); before the first GitHub Release a check simply finds no new version.
- `--doctor` does not print settings.json contents or browser names/paths (only their count and
  rule/custom-entry/profile counters); its own exe path, settings.json path and the ProgId from
  UserChoice for http/https it does show — values of the same machine, like `--list-browsers`. On
  UserChoice rows “(none)” — not assigned, “(unknown)” — could not be read; on the registration row
  “unknown” is the same unreadability, not a missing key.
- In a release build there is no console window (`windows_subsystem = "windows"`), so a call from
  Windows does not flash a console; `--version`, `--list-browsers` and `--doctor` from a terminal —
  a debug build.
- Settings input fields (the “Rules”, “Settings” tabs both and the editor dialogs) give the screen
  reader their visible label's name through the kit's `controls_ext::text_field_named` (raw TextEdits —
  through `labelled_by`): UIA sees an Edit with a name, the field stays an ordinary Edit with a
  ValuePattern and editing. Widget texts for AccessKit are computed before the `widget_info` closure —
  reading context inside it under the AccessKit lock hung the “Settings” tab with a live UIA client.

## How to build

```bash
cargo build -j 4
cargo test -p switcheroo -j 4
```

A full check before handover is one command `python E:/dev_personal/tools/checks.py all`
(see `CLAUDE.md` in the root). Builds and journals — on disk E: only (`CARGO_TARGET_DIR` is set).

Release build (`cargo build --release --locked --bin switcheroo`): the `[profile.release]`
in `Cargo.toml` is tuned for size (`opt-level = "z"`, fat LTO, one codegen unit,
`panic = "abort"`, stripped) — the 1.1.0 exe is 8,655,360 bytes (~8.25 MiB), down from
28,282,880 bytes in 1.0.18.

## Contents

- [Interface guideline](ui-guideline.md) — the picker window: sizes, accent colours, RU/EN texts,
  screenshot gear; taken from the first screen of the `browser-intercept` change.
