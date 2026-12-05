# Auto Clicker for Windows

A native Rust application for automatic left mouse button clicking over a specified duration. Supports three modes: clicks only, hybrid mode (click + keyboard), and mouse move with click. Single portable executable — no installation, no runtime dependencies.

Works great with [Bongo Cat](https://store.steampowered.com/app/3419430/Bongo_Cat/):

| Per minute |   Per hour   |      Per day       |
| :--------: | :----------: | :----------------: |
|  ~47,400   | ~2.8 million | **32+ million** ❗ |

![Clicks demo](docs/clicks.gif)

- **Coordinate clicking** — automatically collects chests by clicking at specified screen positions

![Coordinate clicking demo](docs/coord.gif)

## For Regular Users

### Requirements

- Windows 10 or later
- OpenGL 2.0+ (any normal desktop; will not start over RDP / VMs without GPU acceleration)
- Internet connection only for downloading

### Quick Start

1. [Download the latest release](https://github.com/dluhhbiu/electron-auto-clicker/releases) (`ClickerApp.<version>.exe`, ~3 MB)
2. Run the downloaded file — no installation needed
3. Press the button to start
4. Move the cursor to the desired location

### Operating Modes

#### 1. Clicks Only

- Press "Clicks (10 sec)" or "Clicks until ESC"
- The application will click the left mouse button
- Each click takes ~50 ms

#### 2. Hybrid Mode (click + keyboard)

- Press "Click+Keys (10 sec)" or "Click+Keys until ESC"
- Each cycle performs: 1 click + key presses (letters, digits, arrows, F13-F24, navigation keys) in 4 SendInput batches — 84 keys by default, up to 86
- The "Keys in cycle" grid lets you toggle any key on/off (default: all on except `F` and `R`, which break Bongo Cat); the list persists between launches and applies from the next run
- Uses pre-allocated INPUT arrays and batched SendInput API for maximum throughput
- Suitable for games with click frequency limits

#### 3. Mouse Move with Click

- Press "Start moving mouse with click"
- Moves the cursor through specified coordinates and clicks at each point
- Requires at least one coordinate added via "Add point by clicking" (button is disabled until coordinates are added)
- Press `ESC` to stop

### Controls

- All buttons become disabled while running
- The "Keys in cycle" grid is locked and collapsed while a run is active; key changes apply from the next run
- Press `ESC` (even when another window is focused) to stop infinite modes
- Key toggles and UI language persist between launches (`%LOCALAPPDATA%\ClickerApp\config.json`)
- A technical log is written to `%LOCALAPPDATA%\ClickerApp\clicker.log`

**Note for 1.x users:** settings are stored in a new location and are not migrated — the first launch of 2.0 starts fresh (re-toggle keys and language once).

### Security

The application does not require administrator privileges, does not modify system files, and does not collect any data.

---

## For Developers

### Requirements

- Rust stable ([rustup](https://rustup.rs/); asdf users — the repo pins `rust 1.100.1` in `.tool-versions`)
- For cross-compiling the Windows exe from Linux/WSL: `rustup target add x86_64-pc-windows-gnu` and `gcc-mingw-w64-x86-64` (`sudo apt-get install gcc-mingw-w64-x86-64`)
- Git (optional)

### Verify

```bash
cargo fmt --check
cargo test --lib        # host-testable suite (pure logic + invariants)
cargo clippy --lib -- -D warnings
cargo check --target x86_64-pc-windows-gnu
```

Note: plain `cargo test` (without `--lib`) fails on Linux **by design** — the binary target carries a Windows-only `compile_error!` gate.

### Build the Windows Executable

```bash
cargo build --release --target x86_64-pc-windows-gnu
```

The output file is `target/x86_64-pc-windows-gnu/release/ClickerApp.exe` (~3 MB, single portable binary, icon and fonts embedded).

### Architecture

Single process, no Electron, no PowerShell:

- **Pure logic** (host-tested with `cargo test --lib`): `keys.rs` (key universe + Bongo Cat invariants), `coords.rs` (coordinate list + sanitization), `i18n.rs` (6 languages), `settings.rs` (`config.json` restore semantics)
- **Input engine** (`src/input/`, Windows-gated): `primitives.rs` (SendInput hybrid batches, mouse click, release-all), `clicker.rs`, `mover.rs`, `capture.rs` (click-to-coordinates), `hotkey.rs` (global ESC)
- **Runner** (`runner.rs`): run modes on worker threads with cooperative stop; exactly-one final event per run
- **UI** (`app.rs`): egui/eframe (glow backend); **fonts**: committed glyph subsets in `fonts/` (regenerate with `tools/make-font-subsets.py`)
- **CI**: `.github/workflows/rust.yml` — fmt, clippy, tests, windows-target check

The Bongo Cat compatibility contract (forbidden keys, batch order, timings) is documented in [`AGENTS.md`](AGENTS.md) and pinned by tests.

## License

MIT
