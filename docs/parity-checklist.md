# ClickerApp Release Checklist — Manual Verification on Real Windows Before Publishing

Standing release checklist: manual verification by the owner on **real Windows**
before publishing a release. Each item is one action. A release is published
only after full confirmation.

**Status: v2.0.0 passed the full checklist on 2026-12-05** (owner, real
Windows). Below are the recorded facts from that run; for the next release the
items are checked again.

## Build

Facts about the built file (recorded during the final rebuild in WSL,
2026-12-05, after the final review fix wave):

- File: `target/x86_64-pc-windows-gnu/release/ClickerApp.exe` → copy in `dist-rust/ClickerApp.exe`
- Format: **PE32+ executable (GUI)** x86-64, for MS Windows, 11 sections (no console window at launch)
- Size: **3 254 784 bytes ≈ 3.1 MB** (CJK fonts embedded, `strip = true`; after the centered-column, window-icon and stable-scrollbar fixes — 2026-12-05)
- Icon: embedded via `winresource` — the `.rsrc` section is present (exe properties on Windows — item below)
- Release profile: `lto = "fat"`, `codegen-units = 1`, `strip = true`
- Build: `cargo build --release --target x86_64-pc-windows-gnu`; `cargo test --lib` — 74/74

## First launch and portability

- [ ] Copy the exe into an empty folder → double-click → the app starts without DLL errors (no external dependencies).
- [ ] The app window opens in the old theme (light background, green/blue/orange buttons) — with no black console window next to it.
- [ ] The exe icon in Explorer and in the window title bar is the old one (embedded via `.rsrc`).

## 5 modes (timed ~10 s, statuses)

- [ ] "Clicks (10 sec)" → clicking runs for ~10 s; at the end the status shows "Done! Clicking complete."
- [ ] "Clicks until ESC" → clicking until stopped; after ESC the status shows "Clicking stopped."
- [ ] "Click+Keys (10 sec)" → the mouse+keys cycle runs for ~10 s; status "Done! Clicking complete."
- [ ] "Click+Keys until ESC" → until ESC; after ESC the status shows "Clicking stopped."
- [ ] "Start moving mouse with click" (coordinates set) → the cursor walks the points with clicks; after ESC the status shows "Clicking stopped." (NOT "Done!" — a bug of the old version, fixed).
- [ ] At the start of each run a running status is shown, e.g. "Clicking... (press ESC to stop)" / "Clicks + keys for 10 seconds...".
- [ ] An error does not hang around: enter an invalid interval in the coordinates → the message is shown and the value is not applied (the row edit reverts; the run itself is unrelated — only the row is edited).

## ESC (global, focus in another window)

- [ ] Clicker 10 s: click into Notepad, press ESC → clicking stops.
- [ ] Clicker until ESC: ESC from another window → stop.
- [ ] Hybrid 10 s: ESC from another window → stop (no keys left pressed).
- [ ] Hybrid until ESC: ESC from another window → stop.
- [ ] Mover: ESC from another window → the cursor stops, status "Clicking stopped."
- [ ] ESC while the language selector is open → record the actual behavior (known nuance T12, see the end).

## "Clicker patrols the coordinates" coupling

- [ ] Capture 2–3 points; start "Clicks (10 sec)" → the cursor walks the points (mover without clicks) on top of the clicking; when the timed run ends the cursor stops moving (the mover shuts down).

## Capture (coordinates)

- [ ] "Add point by clicking" → a click on the screen adds a row with coordinates.
- [ ] "Change position" on an existing row → the next click updates that row's coordinates.
- [ ] ESC during capture → silent cancel: no messages, the row is unchanged.
- [ ] Editing the interval to an invalid value ("abc", a negative number) → message, the value is not saved.
- [ ] Delete a row → the row disappears; check where focus lands (known nuance T13, see the end).

## Key grid ("Keys in cycle")

- [ ] Click a key → toggle: a disabled key is struck through, the N/86 counter changes.
- [ ] Turn everything off → the "All keys are off — only clicks will be sent" warning appears.
- [ ] During a run the grid is locked and collapsed; after the run it is restored and unlocked.
- [ ] Show/Hide — the grid collapses and expands.
- [ ] Restart the app → the toggles persisted (persistence across launches).
- [ ] Numpad keys are labeled short: Numpad0…Numpad9.

## i18n (6 languages, no tofu)

- [ ] Selector: English → UI in English, fonts are clean.
- [ ] Selector: 中文 → the whole UI in Chinese, NOT A SINGLE "□" box.
- [ ] Selector: Español → no boxes.
- [ ] Selector: Français → no boxes.
- [ ] Selector: Русский → no boxes.
- [ ] Selector: 한국어 → the whole UI in Korean, NOT A SINGLE "□" box.
- [ ] The selected language persists across app launches.

## Bongo Cat alive

- [ ] F and R are off by default (struck through in the grid); during a hybrid run the cat does not spin or flip.
- [ ] Turn F and R on via the toggles → in hybrid mode the game receives F/R (a cat reaction with them enabled is expected).
- [ ] F1–F12 are absent from the grid as a class — they can never reach the game, even with everything enabled.

## Settings and log

- [ ] After the first launch `%LOCALAPPDATA%\ClickerApp\config.json` is created.
- [ ] After a timed run, entries appear in `%LOCALAPPDATA%\ClickerApp\clicker.log`.

## Closing the window

- [ ] Start "Click+Keys until ESC" and close the app window mid-run → the process exited completely; no keys remain pressed in the game (check Shift and the letters).

## DPI (scaled display)

- [ ] At 125–150% scaling: capture points, then run a clicker mode → clicks land on the same points that were captured. Coordinate numbers may differ from the old version — documented (see below).

## RAM (fact for the release notes)

- [ ] Measure the `ClickerApp.exe` process memory in Task Manager after a ~1 min hybrid run → substitute the fact into the release description when publishing (v2.0.0 measurement: **36 MB**, 2026-12-05).

## Known nuances (not blockers, record the fact)

- **Click cadence (mouse-only)**: injections follow the legacy .NET-quantized cadence (press ~31 ms, release ~16 ms, ≈210 injections per 10 s), not the literal 20/10 ms from the C# source — with a high-resolution timer, the Rust literal 20/10 produced 33 clicks/s, which the game lost (it registered ~6%). Expected in-game: the click counter for a 10-second run ≈ 190–210, same as the Electron version.

1. **ESC vs the language selector (T12).** ESC behavior with the language
   dropdown open in egui was not verified automatically. If ESC with the popup
   open closes the popup instead of stopping the run (or vice versa) — record
   what happens; the guard decision was planned for T16.
2. **Focus after deleting a row (T13).** egui restores focus automatically;
   check that after deleting a row, input in the list does not "break" (can the
   neighboring row be edited right away).
3. **DPI numbers.** The old version was DPI-unaware (coordinates via
   PowerShell processes), the new one is per-monitor-aware (the winit default).
   On 125–150% displays the coordinate numbers differ, but clicks are
   self-consistent and land on the same physical points. This is a decision
   from the spec, not a bug.
4. **OpenGL.** OpenGL 2.0+ is required. Over RDP / in a VM without GL the app
   will not start — a documented limitation, not part of the checklist.
5. **Clean settings start.** Settings from the old (Electron) version are NOT
   migrated: `config.json` is created from scratch in `%LOCALAPPDATA%\ClickerApp\`.
