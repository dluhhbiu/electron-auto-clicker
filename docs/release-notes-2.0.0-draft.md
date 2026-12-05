> **DRAFT — DO NOT PUBLISH.** Release notes for v2.0.0. Publish only after the
> owner confirms the parity checklist on real Windows (`docs/parity-checklist.md`).

### 🦀 Rewritten in Rust

ClickerApp 2.0.0 is a ground-up rewrite of the auto clicker from Electron/PowerShell to native Rust (egui + SendInput). Same features, same look, same muscle memory — one native executable.

- **Single portable `ClickerApp.2.0.0.exe`, ~3 MB** (was ~84 MB installed Electron runtime) — fonts for all 6 languages are embedded, no DLLs, no installation
- **RAM: ~40–80 MB (estimate — measure the actual value in Task Manager after a ~1 min hybrid run, per the parity checklist; substitute the real figure before publish)** (was 300–400 MB with Electron + PowerShell child processes)
- Feature parity with 1.x: 5 modes (clicker / hybrid × timed / until-ESC, move-with-click), global ESC stop, click-to-capture coordinates with patrol, 86-key toggle grid, 6 UI languages, per-run key exclusions

### 🔒 Security
- The input engine is a native Rust process using `SendInput` directly — no more spawning PowerShell scripts with embedded C# code
- No Node.js, no renderer process, no embedded web server surface — the UI is rendered natively

### 🧹 Internal
- **Clean start**: settings now live in `%LOCALAPPDATA%\ClickerApp\config.json`. **Settings from the 1.x version are NOT migrated** — first launch starts fresh (key toggles and language re-set once)
- A technical log is written to `%LOCALAPPDATA%\ClickerApp\clicker.log`
- Coordinate numbers on scaled (125–150% DPI) screens may differ from 1.x — clicks still land on the captured points

### 🚀 Usage
Download `ClickerApp.2.0.0.exe` and run — no installation needed.

### 🔧 Requirements
- Windows 10 or higher
- OpenGL 2.0+ (will not start over RDP / VMs without GL)
- No admin rights required

---
**Download**: Run the `.exe` file directly, no extraction needed.
