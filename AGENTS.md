# Agent Guidelines for Clicker App (Rust)

## Project Overview

Single-process Windows auto-clicker in Rust: egui/eframe (glow backend) UI + WinAPI input synthesis (`SendInput`) via the `windows` crate. **Windows-only** — cross-compiled from Linux/WSL to `x86_64-pc-windows-gnu` (mingw-w64). Companion app for the Bongo Cat game.

Two processes never exist: the old Electron + PowerShell architecture is gone. Everything runs in one exe with worker threads.

## Validation Rules (CRITICAL)

Before declaring any task complete, ALWAYS run:

```bash
cargo fmt --check
cargo test --lib        # host-testable suite (pure logic + invariants)
cargo clippy --lib -- -D warnings
cargo check --target x86_64-pc-windows-gnu
cargo clippy --target x86_64-pc-windows-gnu --lib -- -D warnings
```

Never mark complete if any fails.

- Plain `cargo test` on Linux fails **by design**: `src/main.rs` carries a `compile_error!` gate (non-Windows targets are not supported). Always use `cargo test --lib`.
- `src/app.rs`, `src/runner.rs`, `src/input/*`, `src/log.rs` are `#[cfg(windows)]`-gated — the host test suite does not exercise them; their correctness gate is the windows-target check plus the manual parity checklist (`docs/parity-checklist.md`).

## Commands

```bash
cargo test --lib
cargo fmt --check
cargo clippy --lib -- -D warnings
cargo check --target x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

Release artifact: `target/x86_64-pc-windows-gnu/release/ClickerApp.exe` → refresh the copy in `dist-rust/` (gitignored) and the build-facts block in `docs/parity-checklist.md` after every code change.

CI (`.github/workflows/rust.yml`) runs the same set on ubuntu-latest with the pinned toolchain (`.tool-versions`, currently rust 1.100.1).

## Architecture

- **Pure modules** (host-tested): `keys.rs` (key universe + invariants), `coords.rs` (parseInt quirks + sanitization), `i18n.rs` (6 languages), `settings.rs` (`config.json` restore semantics)
- **Input** (`src/input/`, `#[cfg(windows)]`): `primitives.rs` (hybrid batch composition + SendInput / mouse_event / release-all), `clicker.rs`, `mover.rs`, `capture.rs` (click-to-coordinates, gen-filtered supersession), `hotkey.rs` (global ESC, registered only while a run is live)
- **Runner** (`runner.rs`): modes on worker threads, cooperative stop flags (`slice_sleep`, ≤20 ms steps, so stops are prompt), exactly-once final `AppEvent` per run (`Complete`/`Stopped` via `stopped_sent` CAS), `release_all_keys` only on stop paths, mover coupling (clicker modes with coordinates also patrol the cursor, no clicks)
- **UI** (`app.rs`): egui light theme, embedded font subsets (`fonts/*.ttf`), event pump, `on_exit` = stop → bounded wait → release
- **Log** (`log.rs`): `%LOCALAPPDATA%\ClickerApp\clicker.log`, errors swallowed (logging must never kill the clicker)
- **Settings** (`settings.rs`): `%LOCALAPPDATA%\ClickerApp\config.json` via `dirs::data_local_dir()`; restore semantics: absent/corrupt → defaults ([F, R] + en); explicit `[]` → press everything; universe-filtered, first-occurrence dedup. No migration from the old Electron localStorage.

**Exactly-once is load-bearing**: any new run path must keep one final event per run and keep `release_all_keys` exclusive to stop paths.

## Bongo Cat Contract (CRITICAL — breaking this breaks the game)

- `HYBRID_KEYS` = 84 keys; `ALL_KEYS` = 86 = `HYBRID_KEYS` + F (0x46) + R (0x52). F and R are excluded **by default** (Bongo Cat issues #2/#7) but the user may re-enable them via the grid.
- **F1–F12 (0x70–0x7B) are outside the key universe forever** — no code path can ever add them. `FORBIDDEN_KEYS` tests pin this.
- Hybrid cycle (byte-exact, never reorder): press(mouse + keys) → Sleep(15) → release → Sleep(10) → press(Shift + alpha) → Sleep(15) → release(alpha, **Shift last**) → Sleep(10). Plain `thread::sleep`s — never slice, never "optimize".
- Mouse-only cadence: **31 ms down / 16 ms up** — replicates .NET sleep quantization of the legacy `Sleep(20)/Sleep(10)` (Rust high-resolution sleeps at the literal values alias in the game and drop ~94% of registered clicks). NEVER change back to 20/10.
- Timed modes: exactly 10 seconds.

## Fonts

`fonts/charset.txt` + three glyph subsets (`latin/sc/kr`) are committed; regenerate with `tools/make-font-subsets.py` (requires fonttools). The coverage test fails the build if any translation character is missing from the charset — adding UI strings in a new language REQUIRES regenerating the subsets.

## Testing

74 host tests pin: FORBIDDEN_KEYS ∩ HYBRID_KEYS = ∅, `KEY_NAMES` bijection over ALL_KEYS, `effective_keys` semantics, coordinate legacy quirks (`.NET`-style parseInt, interval floor 10), settings restore rules, hybrid batch composition (Shift last in release2), font coverage. Porting anything back to JS literals without re-checking the JS source is forbidden — the JS sources are deleted; the Rust tests ARE the contract now.

## Git & Release

- NEVER commit or push without explicit owner permission.
- Release flow: build release exe → refresh `dist-rust/` copy + `docs/parity-checklist.md` build facts → **hand the owner the full checklist from `docs/parity-checklist.md` and wait for them to complete it on real Windows** (the windows-gated code is not covered by automated tests — this manual pass IS the release gate) → publish via `gh release create` with the notes prepared in the release description (substitute the measured RAM), only on the owner's order.

## Debugging

Logs go to `%LOCALAPPDATA%\ClickerApp\clicker.log` (timestamped, append). There is no console — `windows_subsystem = "windows"` is set; don't `println!`/`eprintln!` for diagnostics, use `crate::log::log`.
