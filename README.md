# Switcheroo

[Русская версия](README.ru.md)

**Choose the browser for each link — or set rules for the sites you already know.**

Switcheroo is a Windows program. Make it the handler for HTTP and HTTPS links, and when a
link is opened from mail, a messenger or any other app, a compact window appears listing
your browsers, profiles and Firefox containers. Clicking, `Enter` or a digit key opens the
link; `Esc` cancels without opening anything; and if a rule says “Open directly”, no
window appears at all — the link goes straight to the right browser and profile.

![The Switcheroo picker: link host and path, browsers, profiles, containers and the remember card](docs/images/picker-remember-en.png)

*Demonstration data: the browsers, site and paths in the screenshots are fictional.*

## Why

- **Different links — different browsers.** The work portal in the corporate browser, video in
  a personal profile, `localhost` in a dev browser.
- **No need to change your default browser** every time one link needs another.
- **Choosing never breaks anything.** `Esc` and closing the window open nothing and remember
  nothing.
- **No background service and no tray icon.** Switcheroo starts for a link and exits after your
  choice. The optional clipboard hotkey works through a Windows shortcut and also keeps no
  process running.

## A live example

1. You click a link such as `https://example.com/report` in a letter or messenger.
2. Windows starts Switcheroo. It shows a window: the site icon, the host and path, and the list
   of installed browsers with statuses, profiles and containers.
3. If you like, tick the “Remember this site” card first, while the window is open: after a
   successful open, a “host → browser” rule is saved, and the next visit to `example.com`
   opens immediately, without a window.
4. You pick a row by click, `Enter` on the selected row, or the digit shown on the row.
   `Alt`+digit opens the same choice privately.
5. The chosen browser opens the link and the window closes.
6. `Esc` (or the close button) cancels only before opening: the link is not launched and no
   rule is created. After opening, the window is already closed — there is nothing to cancel.

## Features

### The picker window

- Height fits the content. Up to six rows are visible; beyond that only the list scrolls.
  No manual resizing needed.
- Site favicon, host and path; a long address is shortened to the width, the full text is in
  the tooltip.
- Real browser icons from their executables, statuses “Default”, “Running” and “Path not
  found”, profile counts, choice digits.
- A collapsed browser row names the profile Switcheroo will pass to the browser.
  Expand it to pick another profile or Firefox container. **Remember this site**
  previews the saved destination; ⓘ explains its scope.
- Private launch with the mask button and `Alt`+digit — for browsers with a known flag.
- Search across browsers, profiles and containers, in-place address editing, copy-link,
  pin-on-top.
- A launch failure does not close the window: you see the reason, “Retry” and “Pick another”.
- Russian and English text, light, dark and high-contrast themes, three text sizes, compact
  and large rows, window position at the cursor, screen centre, or where you left it.

### Rules and automation

- “Site → browser” rules with host, zone, mask, port and path patterns.
- An optional “only from this app” condition matched by the source app's executable.
- Three actions: open immediately, show the picker with the target preselected, or do not open.
- Remember a site or a folder straight from the picker, with a preview and a warning when a
  stronger rule will override the remembered one.
- Test any rule and address in the “Rules” tab: which rule fires, where the link goes, and why.
- If no rule matches: the picker, the only running browser, or a preset fallback browser with
  its profile.
- After a rule: address replacement and launch of an app by protocol (`spotify:`, `zoomus://`,
  `tg://`, `steam://`, `twitch://`, `discord://`, or your own) for links a browser should not open.

### Working with the link

- Optional stripping of tracking parameters (`utm_*`, `fbclid`, `gclid` and others) — off by
  default; signed links are recognised and left alone.
- Local unwrapping of known Outlook Safe Links and Facebook wrappers — no network requests,
  with a choice between opening through the original wrapper or directly.
- A link from the clipboard on a hotkey: exactly one link, strict validation, no constant
  clipboard polling.
- Local `.html`/`.htm` files and `file://` — only when explicitly enabled and explicitly
  invoked; the “Remember this folder” card creates a folder rule covering the folder and
  its subfolders.

### Browsers and data

- Browser discovery from the Windows registry, your own entries with arguments, ordering,
  hiding, removal and list refresh.
- Settings in a single JSON file: theme, language, order, rules, hotkey, journal, updates.
  Export, import and reset live in the settings window.
- An optional decision journal: local, off by default, scheme and host only.
- Update checks from GitHub Releases with `SHA256SUMS` verification — from the settings
  window and, in the background, from the picker too.

![Settings, Appearance section: theme, language, text size, row density and window position](docs/images/settings-appearance-en.png)

*In Settings, pick values from the drop-down lists. The ⓘ button opens an explanation dialog;
the layout does not move.*

## Installing from Releases

Releases are published on the
[Releases](https://github.com/AgitAngst/Switcheroo/releases) page.

1. Download `switcheroo-<version>-windows-x64.zip` and `SHA256SUMS`.
2. Optionally verify the checksum:

   ```powershell
   Get-FileHash .\switcheroo-*-windows-x64.zip -Algorithm SHA256
   Get-Content .\SHA256SUMS
   ```

   The values must match.
3. Unpack `switcheroo.exe` into a permanent folder. There is no installer: the program is a
   single exe with the icon embedded. The registry records the exe path at registration time,
   so after moving the file you must register again.
4. Register the program as the link handler — for the current user, no administrator rights:

   ```powershell
   .\switcheroo.exe --register
   ```

5. Make Switcheroo your default browser in Windows Settings (see below).

Portable mode turns on by itself: put a `settings.json` file next to the exe and settings are
read from and written next to the program instead of the user profile.

## Configuring Windows

Registration is per-user only (HKCU): `--register` writes the path of the exe that is running.
After that, **you** make Switcheroo the default browser — Windows does not let a program
appoint itself:

1. Settings → Apps → Default apps.
2. Expand the “Web browser” section (in Windows 11 it is one of the link types at the top of
   the list).
3. Choose **Switcheroo**.

Links from other programs now open the Switcheroo window. The same action is available from
the settings window: “Browsers” tab → “Register…”, with registration and per-scheme default
diagnostics beside it.

- Only http and https schemes are registered. The program never registers itself as a file
  handler, and it only reads Windows `UserChoice` values, never writes them.
- To unregister: `.\switcheroo.exe --unregister` — only Switcheroo's own keys are removed.
  If Switcheroo was your default browser, pick another one in the same Settings.
- Commands: `--register` and `--unregister` for registration; `--version` (or `-V`),
  `--list-browsers` and `--doctor` are headless service commands; `--settings` opens the
  settings window; launching with no link opens the picker without an address;
  `--clipboard` takes one link from the clipboard; `--screenshot <file|folder>` takes
  window screenshots for layout checks. In a release build there is no console window, so the
  printing commands work in a debug build; the same diagnostics are in the settings window.

## Rules: scenarios and priorities

A rule is an address pattern, a target (browser, profile or container) and an action. A pattern
is written as `[=]host[:port][/path]`:

| Pattern | Matches |
|---|---|
| `youtube.com`, `*.youtube.com` | the domain and all subdomains |
| `ru.youtube.com` | that host and its subdomains |
| `=ru.youtube.com` | only that host, no subdomains |
| `*.com` | zone: any host ending in `.com` |
| `*.co.uk` | domain suffix `co.uk` and all subdomains |
| `exam?le.com`, `*.*.example.org` | host mask inside a label: `*` — any characters except `.`, `?` — one character except `.` |
| `example.com:3000` | only this port; `:*` — any port |
| `example.com/docs/*` | only this path (glob, `*` crosses `/`); the path is case-sensitive |

Port and path are optional. Without them a rule matches any port and path of the host.
Query and fragment never take part in matching.

**What wins.** One shared resolver serves launching, the picker, link testing and the remember
preview. Strength order:

1. exact host (`=…`) beats domain, domain beats zone;
2. specified port and path: an exact path beats a masked path;
3. within domains, more labels is stronger, then mask literalness;
4. on a full pattern tie, a rule with a matching source-app condition beats a general one;
5. on a further tie, the earlier rule in the list.

Disabled rules do not participate. Choose **More → Move up** or **Move down**
on a site rule or browser to change its order immediately. Click a rule's text to edit
it. The preview above **Save** follows the selected profile and action.

**When the strongest rules disagree.** When rules with different targets share the top
specificity and the “Ask when several rules tie” setting is on (it is by default), the picker
shows only the tied choices and launches none of them. “Show all” expands the full list.
Turning the setting off restores the old order: the first rule wins.

**Rule actions:** “Open directly” — no picker; “Show the picker” — the picker with the target
preselected; “Do not open” — launching ends, nothing opens. Settings files without an action
read as “Open directly”.

**Source condition.** In the editor you can name a source app — a full path or a file name.
The rule fires only when the foreground window's exe matched; an unknown source never matches
such a rule. Window titles are not read or stored, so this is an estimate, not a guarantee.

**If there is no rule** (Settings tab, “Behavior” section):

- “Picker window” — the default;
- “Only running browser” — straight into the only running available browser;
- “Chosen browser” — straight into the fallback browser with its chosen profile and container.

A matched rule is not overridden by this setting; “Do not open” still opens nothing.

**Held `Shift`** at the moment a link is opened shows the picker once over automatic rules:
the rule target is preselected, the rule itself is unchanged, and the next open without
`Shift` follows the normal route. `Shift` also outranks fallback launching.

**Testing a rule.** The “Rules” tab has an address field and a source field: the result line
shows what will happen (“Will open: …”, the picker, or “Will not open”), and “Details” shows
the address chain and the verdict for every rule in order. The “Open” button launches the
address by the same route as a live link.

A few typical setups:

- `=intranet.example.com` → work browser, “This host only” — internal pages never land in a
  personal browser by accident.
- `video.example.com` → personal profile, “Open directly” — video opens without a window.
- `localhost:*`, `127.0.0.1` → dev browser; port `:*` covers any dev server.
- `example.com/docs/*` → a docs-reading browser, the rest of the site by the general rule.
- A rule for `open.spotify.com/` → target “Spotify” with replacement to `spotify:` — the link
  goes to the app, not a browser.

![Rules tab: patterns, targets and enabled switches](docs/images/settings-rules-en.png)

*Site rules show the pattern, destination, action and enabled state.*

### Profiles, containers and private launch

For Chromium browsers (Chrome, Edge, Brave, Vivaldi, Chromium) profiles come from `User Data`;
for Firefox, Zen and Waterfox from `profiles.ini` and the Profile Groups database.
The browser row names the profile Switcheroo will pass at launch. If the browser
chooses its own profile, the profile name is omitted. Choose a profile row to open it directly. Chromium
gets `--profile-directory=<folder>`, Firefox gets `--profile <path>`. Profile groups start
collapsed.

Under a Firefox profile you see its containers. The “Open external links in a container”
extension opens external links in a container. The picker labels these rows “Extension required”.

Private launch uses a known browser flag: `--incognito` (Chrome, Brave, Vivaldi), `-inprivate`
(Edge), `-private-window` (Firefox, Zen), `--private` (Opera). A private container launch and
a private launch of a browser without a reliably known flag are not performed: the window
explains why and launches nothing instead of faking privacy. An explicit ordinary row choice
after a refusal opens the link in a normal session.

A separate app window (`--app=URL`, without browser panels) is supported by Chrome, Chromium,
Brave (including Beta/Nightly), Vivaldi and Edge. The profile is preserved. This option does
not combine with private launch.

### After the rule: address replacement and protocol apps

A rule target can be an app preset — “Spotify”, “Zoom”, “Telegram”, “Steam”, “Twitch”,
“Discord” — or your own protocol, instead of “Browser”. The “Address rewrite after the
rule” section sets “Find” and “Replace with”; an empty find means no replacement, an empty
replacement means deletion. Replacement is literal, over the whole address, with no regular
expressions, applied exactly once: the result is not re-routed.

Order is strict: a known wrapper is unwrapped, tracking parameters are cleaned, the rule is
chosen by the prepared address — and only then is the replacement applied. If the result is
longer than 8192 bytes, contains spaces, control characters or backslashes, nothing is
launched and the picker opens instead; the original address is never silently substituted.
For a protocol app, Windows additionally verifies that the scheme handler is registered.

## Browsers and profiles

![Browsers tab: order, profiles and visibility](docs/images/settings-browsers-en.png)

*Browsers: order in the picker window, profiles and visibility of each entry.*

If you opened settings from the picker, use **Back to picker** or `Esc` to return
to the same request with your saved changes.

- The list is built from the Windows registry (`Clients\StartMenuInternet` in HKCU and HKLM,
  including WOW6432Node); duplicates are merged, the default browser comes first. Switcheroo
  itself and known third-party choosers (`BrowserChooser`, `BrowserPicker` by exe name) are
  excluded.
- Choose “More” (⋯) → “Move up” or “Move down” to reorder browsers. The switch hides the browser from the picker;
  “…” → “Remove” deletes a discovered entry entirely; “Refresh list” brings it back from the
  registry at the end, without duplicates.
- “Add a browser…” is your own entry: name, command with a “Browse…” button, arguments with
  `%1`. Quotes around paths with spaces, unquoted paths and `%VAR%` variables are understood.
  If `%1` is absent, the link is appended as the last argument.
- Hiding and removing differ: a hidden browser shows in settings but not in the picker; a
  removed discovered one disappears from both lists until a refresh.
- “Default browser…” opens Windows Settings; “Register…” does what `--register` does and shows
  the result.

## Controls

| Key | Action |
|---|---|
| `↑` `↓` | move the selection |
| `Enter` | open the selected row |
| `1`–`9` | open the Nth visible choice |
| `Alt`+`1`–`9` | open the Nth choice privately |
| `Ctrl`+`F`, `Ctrl`+`K` | search browsers, profiles and containers |
| `Ctrl`+`C` | copy the link |
| `Ctrl`+`O` | original or direct, for a known wrapper |
| `F2` | edit the address |
| `F1` | pin/unpin the window on top |
| `Tab` | move to row buttons and “All shortcuts” |
| `Esc` | close search, panel or window without opening |

![The “All shortcuts” panel](docs/images/picker-help-en.png)

*The “All shortcuts” panel with the full action list.*

- Address editing: the pencil or `F2`. `Enter` only confirms the edit, `Esc` cancels it;
  validation is strict — an explicit http/https scheme and a non-empty host. After
  confirmation the header, favicon, rule, copy and launch all read the new address. Clearing
  the field entirely is also allowed: the header then shows “No link selected” and clicking a
  browser launches it empty, without a link argument.
- Search filters rows by browser name, exe path, profile and container. Digits in the search
  field are text, not launching. An empty result reads “Nothing found”.
- The picker window stretches only vertically. The list scrolls; the header, footer and errors
  stay put.
- A second launch with a link does not open a second window: the address is forwarded to the
  already running instance over an internal channel and replaces the current one. A launch
  without a link raises the open window.
- The settings window has the “Browsers”, “Rules” and “Settings” tabs; Settings is split into
  sections on the left: Appearance, Behavior, Data, Updates. Theme (system, light, dark,
  high contrast), language (Russian, English), text size 100/125/150%, row density and picker
  window position apply immediately. In “Data” — settings export to `backups/`, import from
  those copies only, and reset.

![The picker in the dark theme](docs/images/picker-list-dark-en.png)

*Dark theme: the same browsers and profiles, styled from settings.*

### A link from the clipboard

In settings, the “Hotkey” group, choose a combination (Ctrl+Alt+B is suggested by default) and
press “Create shortcut”. Switcheroo puts its own shortcut into the Start menu with the
`--clipboard` argument and the chosen key; Windows holds the combination, no process keeps
running. Pressing it reads the clipboard once, accepts exactly one valid link and shows the
picker; text next to a link, a second link and a non-http address are refused. The shortcut
can be updated or deleted from the same settings.

## Privacy and limitations

### Privacy

- **No telemetry, accounts or background analytics.** Settings, rules and the journal are
  stored locally: `settings.json` in `%LOCALAPPDATA%\Switcheroo\` or next to the exe in
  portable mode; the journal lives in `Logs\` next to the exe.
- **The network is used for only two things.** The site favicon is fetched in the background
  from the link's origin: standard paths (`/favicon.ico`, `/favicon.png`, `/favicon.svg`,
  `/apple-touch-icon.png`, `/apple-touch-icon-precomposed.png`) with no HTML parsing and no
  third-party services; the result is cached for the run, and if there is no icon the slot
  simply stays empty. Updates are checked only when a window opens (settings, and the picker
  in the background) if checking is enabled, and only against this repository's GitHub
  Releases.
- **The source app is an estimate from the foreground window.** The exe is read, not the
  window title; titles are never read or stored. Outside Windows the source is always unknown.
- **The clipboard is read only on explicit invocation** of `--clipboard` (the hotkey or a
  manual run). There is no constant clipboard polling.
- **The decision journal is off by default.** When on, it writes local JSON records: time,
  entry source, addresses only as `scheme://host` (path, query, fragment, credentials and port
  are cut off), the rule pattern, the target exe name and the outcome. Private launches and
  app-window launches are not recorded; error texts and the profile never enter the journal.
  Limit is about 1 MiB per file and about 2 MiB in total; search and clear live in settings.
- **Windows integration is minimal.** Registration writes only Switcheroo's own http/https
  keys under HKCU. `UserChoice` values are only read; the program never appoints itself the
  default browser and never registers as a file handler.

### Limitations

- http/https links only. Local `.html`/`.htm` and `file://` — only with the “Open HTML files”
  setting on, only existing local files, only on explicit invocation; network paths are not
  accepted.
- Only Outlook Safe Links and Facebook wrappers are recognised: https, exactly one target
  parameter, up to three nesting layers, no network requests. Other shorteners, lookalike
  domains, http wrappers and double encoding are not unwrapped.
- Tracking stripping does not touch links with a recognised signature (`signature`, `sig`,
  `X-Amz-*`, `AWSAccessKeyId`, `GoogleAccessId`, `hmac`); an unrecognised signature is cleaned
  like an ordinary link.
- Firefox containers and browsers without a reliably known flag do not open privately — instead
  of fake privacy the window explains why and launches nothing.
- A separate app window is promised only to the listed browsers; custom entries and container
  choices do not have it.
- `Shift` is a snapshot of the key state at handler start, not intent detection: pressed after
  the click but released before startup, it may miss the snapshot.
- A browser without a `StartMenuInternet` entry does not appear. Third-party choosers unknown
  by exe name are not excluded. Opera profiles are not supported.
- In a release build there is no console window: `--version`, `--list-browsers` and `--doctor`
  print only in a debug build; the diagnostics are also in settings.

## Updating and removing

**Updating.** The program checks GitHub Releases itself when a window opens, if the “Check on
startup” switch is on. An available release shows a banner: “Install” downloads
`switcheroo-<version>-windows-x64.zip`, verifies `SHA256SUMS` and installs the new version,
then offers a restart. “Later” hides the banner until next time, “Skip this version” remembers
the version. A manual check is “Check for updates” in About. A network or GitHub error never
affects the picker. Pre-releases are offered only when the option is on.

**Removing.**

1. Unregister: `.\switcheroo.exe --unregister`.
2. If Switcheroo was your default browser, choose another in Windows Settings.
3. If you created the hotkey shortcut, delete it from the Start menu (or with the “Delete
   shortcut” button before deleting the exe).
4. Close the program windows and delete `switcheroo.exe`.
5. Delete the data if you no longer need it: `%LOCALAPPDATA%\Switcheroo\` (`settings.json`,
   `backups\`), the `Logs\` folder next to the exe, or the files next to the exe in portable
   mode.

After step 1 the registry is clean: only Windows' own default-choice records remain, which the
program neither wrote nor changes.

## More

- [docs/README.md](docs/README.md) — the full guide to current behaviour: every
  behaviour, state, file format and rule in detail.
- [docs/ui-guideline.md](docs/ui-guideline.md) — the interface guideline: sizes, colours,
  RU/EN texts, screenshots.
- [SPEC.md](SPEC.md) — intent and stages.
- [HANDOFF.md](HANDOFF.md) — work state for the next session.

## Building

Rust is needed (the release pins 1.98.1); the product builds for Windows. The Anvil kit
dependencies (`anvil-gpui`, `anvil-update`) come from a git repository and are pinned in
`Cargo.toml` and `Cargo.lock` to a published revision, so the first build needs GitHub access.

```bash
cargo build -j 4
cargo test -p switcheroo -j 4
cargo build --release --locked -j 4 -p switcheroo
```

The result is `target\release\switcheroo.exe`. A release build uses the same
`cargo build --release --locked` and publishes `switcheroo-<version>-windows-x64.zip` with a
single exe at the root plus a separate `SHA256SUMS`.

Main modules: `main.rs` (entry point and link route), `picker.rs` and `settings.rs` (windows),
`browsers.rs` and `profiles.rs` (browsers and profiles), `rules.rs` (the rule resolver),
`url_clean.rs` (tracking parameters), `link_unwrap.rs` (Safe Links and Facebook),
`url_rewrite.rs` (address replacement and protocols), `ipc.rs` (forwarding a link to the
second instance), `journal.rs`, `updates.rs`.
