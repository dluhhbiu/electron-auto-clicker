# Rust Rewrite (ClickerApp 2.0) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Заменить Electron-приложение одним портативным `ClickerApp.exe` на Rust (egui/glow), с паритетом поведения 1:1 и RAM ~40–80 МБ вместо 300–400 МБ.

**Architecture:** Один процесс. Чистая логика (ключи, координаты, i18n, настройки) — кроссплатформенная библиотека с `cargo test` на хосте. Ввод — WinAPI через крейт `windows` в worker-тредах с общим `AtomicBool`-стопом; UI — egui/eframe (glow), общение через `std::sync::mpsc`. Глобальный ESC — `RegisterHotKey` на фоновом треде с message pump.

**Tech Stack:** Rust stable, eframe (glow, default-features off), windows-rs, serde/serde_json, dirs, winresource (иконка), fonttools/pyftsubset (шрифтовые сабсеты, один раз).

**Spec:** `docs/superpowers/specs/2026-12-04-rust-rewrite-design.md` — план аргументируется от него, исполнитель читает и спеку, и план.

## Global Constraints

- Результат — один портативный `ClickerApp.exe`, никаких рантайм-зависимостей (нет WebView2, нет .NET, нет файлов рядом).
- Целевая платформа — только Windows 10+; сборка на других целях падает намеренно (gate в `src/main.rs`).
- Сборка из Linux/WSL: цель `x86_64-pc-windows-gnu` (mingw-w64), GUI-бэкенд glow. Хост-проверки: `cargo test --lib` (bin содержит `compile_error!` на не-Windows, поэтому голый `cargo test` на хосте падает — всегда `--lib`); полная проверка — `cargo check --target x86_64-pc-windows-gnu`.
- Bongo Cat-контракт (нерушимо): F (0x46) и R (0x52) исключены по умолчанию; F1–F12 (0x70–0x7B) вне юниверса навсегда; гибрид = ровно 4 батча SendInput в порядке press(mouse+keys) → Sleep(15) → release → Sleep(10) → press(shift+alpha) → Sleep(15) → release(alpha, затем shift последним) → Sleep(10); mouse-only = down → Sleep(20) → up → Sleep(10); timed = ровно 10 секунд.
- Тайминги не «улучшаем»: без `timeBeginPeriod`, `std::thread::sleep` с тем же квантованием, что у C# `Thread.Sleep`. Слипы циклов (интервалы мовера, поллинг capture) нарезаются по ≤20 мс с проверкой стоп-флага, чтобы остановка была быстрой; слипы внутри батчей и `click_once` — обычные.
- Настройки: чистый старт, миграции из localStorage электрона НЕТ. Файл `%LOCALAPPDATA%\ClickerApp\config.json` (`dirs::data_local_dir()`, не `config_dir()` — тот даёт Roaming). Логи: `%LOCALAPPDATA%\ClickerApp\clicker.log`, панели логов в UI нет. Координаты между сессиями не сохраняются.
- Шрифты: только сабсеты (латиница+кириллица+символы; CJK из Noto Sans SC/KR по реестру глифов переводов), полный 16 МБ CJK не тащим. Файлы шрифтов и `charset.txt` коммитятся.
- Тема — светлая, реплика текущей: #f0f0f0 фон, кнопки #4caf50/#2196f3/#ff9800/#f44336, зачёркивание выключенных клавиш. Пиксельный паритет не требуется, палитра и семантика цветов — да.
- Кват «Готово!» после ESC в move-only не воспроизводим: там «Клики остановлены.»
- Версия 2.0.0 в Cargo.toml с первого коммита. Релиз публикуется ТОЛЬКО после чек-листа паритета владельцем на реальной Windows.
- **Коммиты — только с явного разрешения владельца** (правило AGENTS.md): перед каждым шагом Commit исполнитель спрашивает в чате, если владелец не дал разовое разрешение на серию в начале выполнения.

## Review Focus

Самые вероятные проблемы, которые тесты задач покрывают не полностью:

1. **Дрейф Bongo Cat-контракта** (состав/порядок батчей, флаги, дефолт F/R) — геймплей ломается незаметно на хосте. Пинning: тесты состава батчей (Task 7) + тесты FORBIDDEN/effectiveKeys (Task 2); финально — чек-лист в Bongo Cat (Task 15).
2. **Квадраты вместо букв** в любом из 6 языков — egui молча рисует `□`. Пиннинг: coverage-тест «каждый символ переводов ∈ charset.txt» (Task 5).
3. **Семантика настроек** (нет файла → дефолт [F,R]; явный `[]` → жать всё; мусор → дефолт) — тихая потеря пользовательских настроек или тихое включение F/R. Пиннинг: тесты `load_from` (Task 6).
4. **Утечка остановки**: залипшие клавиши, двойной финальный ивент, осиротевший мовер при завершении timed-кликера. Пиннинг: тест `slice_sleep` при поднятом флаге (Task 8) + release-once guard + чек-лист (ESC в каждом режиме).
5. **Числа координат на масштабированных экранах** (DPI) — владельцу числа могут показаться «неправильными» против старой версии; ожидание: клики попадают в те же точки, числа могут отличаться (принято в спеке). Пиннинг: пункт чек-листа (Task 15).

---

### Task 1: Scaffold — Cargo-проект, тулчейн, Windows-gate, CI

**Files:**
- Create: `Cargo.toml`, `build.rs`, `src/main.rs`, `src/lib.rs` (пустые модули), `.github/workflows/rust.yml`
- Modify: `.gitignore` (добавить `/target`)

**Interfaces:**
- Produces: бин `ClickerApp` ([[bin]] name), crate `clicker_app` с модулями `keys`, `coords`, `i18n`, `settings` (позже), `input`, `runner`, `app`, `log` (позже); `app::run()` — точка входа UI.

- [ ] **Step 1: Установить тулчейн** — `rustup target add x86_64-pc-windows-gnu`; `sudo apt-get install -y gcc-mingw-w64-x86-64`. Проверка: `rustup target list --installed | grep windows-gnu`.

- [ ] **Step 2: Cargo.toml**

```toml
[package]
name = "clicker-app"
version = "2.0.0"
edition = "2021"
build = "build.rs"

[[bin]]
name = "ClickerApp"
path = "src/main.rs"

[lib]
name = "clicker_app"
path = "src/lib.rs"

[dependencies]
eframe = { version = "0.31", default-features = false, features = ["glow"] }
windows = { version = "0.6x", features = [
  "Win32_Foundation",
  "Win32_UI_Input_KeyboardAndMouse",
  "Win32_UI_WindowsAndMessaging",
  "Win32_System_Threading",
] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
dirs = "6"

[build-dependencies]
winresource = "0.1"

[dev-dependencies]
tempfile = "3"

[profile.release]
lto = "fat"
codegen-units = 1
strip = true
```

(Точные минорные версии крейтов — на усмотрение исполнителя, спека оставляет их билдеру; если свежий eframe требует других feature-имён — брать актуальные, backend glow обязателен.)

- [ ] **Step 3: build.rs** — вшить `assets/icon.ico` через `winresource` только когда `std::env::var("CARGO_CFG_TARGET_OS") == "windows"`; на прочих целях — no-op.

- [ ] **Step 4: src/main.rs** — gate + запуск:

```rust
#[cfg(not(windows))]
compile_error!("This application targets Windows only. Build with --target x86_64-pc-windows-gnu");

#[cfg(windows)]
fn main() -> eframe::Result<()> {
    clicker_app::app::run()
}
```

- [ ] **Step 5: src/lib.rs** — объявления модулей `pub mod keys; pub mod coords; pub mod i18n; pub mod settings; pub mod input; pub mod runner; pub mod app; pub mod log;` и создать файлы-заглушки `pub struct Placeholder;` (Task 2+ заменяют). Заглушки в `input/runner/app/log` пометить `#![allow(dead_code)]` временно.

- [ ] **Step 6: Verify** — `cargo check --target x86_64-pc-windows-gnu` → PASS (eframe линкуется под mingw); `cargo test --lib` → PASS (0 тестов — ок).

- [ ] **Step 7: .github/workflows/rust.yml** — ubuntu-latest, push/PR в `master` и `rust-rewrite`: setup Rust + `rustup target add x86_64-pc-windows-gnu` + `sudo apt-get install gcc-mingw-w64-x86-64`, шаги: `cargo fmt --check`, `cargo clippy --lib -- -D warnings`, `cargo test --lib`, `cargo check --target x86_64-pc-windows-gnu`.

- [ ] **Step 8: Commit** (с разрешения): `feat: scaffold Rust project (egui/glow, windows-gnu target)`

### Task 2: keys.rs — перенос гибридных клавиш + инварианты

**Files:**
- Create: `src/keys.rs`
- Reference (источник семантики и тестов): `lib/hybrid-keys.js`, `test/hybrid-keys.test.js`, сетка групп — `index.html:749-765`

**Interfaces:**
- Produces: `pub const HYBRID_KEYS: [u8; 84]`, `pub const ALL_KEYS: [u8; 86]`, `pub struct ForbiddenKey { pub code: u8, pub name: &'static str, pub reason: &'static str }`, `pub const FORBIDDEN_KEYS: [ForbiddenKey; 15]`, `pub const DEFAULT_EXCLUDED_CODES: [u8; 2]`, `pub fn key_name(code: u8) -> &'static str`, `pub struct EffectiveKeys { pub keys: Vec<u8>, pub alpha_keys: Vec<u8> }`, `pub fn effective_keys(excluded: Option<&[u8]>) -> EffectiveKeys`, `pub fn key_groups() -> Vec<(&'static str, Vec<u8>)>` (метки — i18n-ключи `kgLetters|kgDigits|kgNumpad|kgNavigation|kgOther|kgF13`).

- [ ] **Step 1: Написать падающие тесты** — перенести 1:1 ассерты из `test/hybrid-keys.test.js` (все 19 тестов, имена сохранить в doc-комментариях): FORBIDDEN∩HYBRID=∅; F/R/F1–F12 в FORBIDDEN и вне HYBRID; без дубликатов; диапазон байт; alpha = A-Z∩HYBRID, длина 24; ALL_KEYS = 86, без F1–F12, без дубликатов; DEFAULT == [0x46, 0x52]; `effective_keys(None)` и `effective_keys(Some(&[0x46,0x52]))` → HYBRID/ALPHA; `Some(&[])` → 86/26 включая F и R; исключение Q (0x51) уходит из обоих множеств; коды вне юниверса (0x70, 0x7b, 0x05, 0x5b) игнорируются; дубли схлопываются; источники не мутируются (const-массивы — проверять свежесть Vec); KEY_NAMES — биекция над ALL_KEYS, уникальные имена, уникальные в lowercase, все непустые. Плюс новый тест: объединение `key_groups()` == ALL_KEYS без повторов.
  JS-тесты «garbage entries» (строки/float/0x100) на уровне Rust непредставимы (тип `u8`) — их эквивалент покрывает Task 6 (фильтрация JSON-значений до `Vec<u8>`).

- [ ] **Step 2: Run** — `cargo test --lib keys` → FAIL (модуль пуст).

- [ ] **Step 3: Реализовать** `src/keys.rs` — константы дословно из `lib/hybrid-keys.js` (84/86 кодов, 15 forbidden с reason, KEY_NAMES через `match`); `effective_keys`: `None` → DEFAULT; вычитание множества исключённых; alpha = `0x41..=0x5A`.

- [ ] **Step 4: Run** — `cargo test --lib keys` → PASS.

- [ ] **Step 5: Commit** (с разрешения): `feat(keys): port hybrid key set with Bongo Cat invariants`

### Task 3: coords.rs — перенос координат + тесты

**Files:**
- Create: `src/coords.rs`
- Reference: `lib/coordinates.js`, `test/coordinates.test.js`

**Interfaces:**
- Produces: `pub const DEFAULT_INTERVAL: i32 = 5000`, `pub const MIN_INTERVAL: i32 = 10`, `pub struct Coord { pub x: i32, pub y: i32, pub interval: i32 }`, `pub fn parse_interval(s: &str) -> Option<i32>`, `pub fn is_valid_interval(s: &str) -> bool`, `pub fn add_coordinate(coords: &[Coord], x: i32, y: i32, interval: &str) -> Vec<Coord>`, `pub fn replace_coordinate(coords: &[Coord], index: usize, x: i32, y: i32) -> Vec<Coord>`, `pub fn remove_coordinate(coords: &[Coord], index: usize) -> Vec<Coord>`, `pub fn update_interval(coords: &[Coord], index: usize, value: &str) -> Vec<Coord>`, `pub fn to_payload(coords: &[Coord]) -> Option<Vec<Coord>>`, `pub struct RawCoord { pub x: f64, pub y: f64, pub interval: f64 }`, `pub fn sanitize(raw: &[RawCoord]) -> Vec<Coord>`.

- [ ] **Step 1: Падающие тесты** — перенести все 18 тестов из `test/coordinates.test.js` (имена в doc-комментариях). Семантика `parse_interval` = JS `parseInt` с radix 10: `"10.5"`→10, `"1e3"`→1, `"-5"`→-5, `"  12"`→12, `"abc"`/`""`→None. `add_coordinate`: `Some(0) | None → DEFAULT_INTERVAL` (JS `|| 5000`); `"1e3"`→1 и `"-5"`→-5 сохраняются как есть (characterization-тесты). `sanitize`: trunc к int, NaN → дроп записи, clamp x/y в int32, clamp interval в `[MIN_INTERVAL, i32::MAX]`.
  Тест `replaceCoordinate ignores out-of-range` для `-1` невоспроизводим (usize) — покрыть только `>= len`.

- [ ] **Step 2: Run** — `cargo test --lib coords` → FAIL.

- [ ] **Step 3: Реализовать** `src/coords.rs`.

- [ ] **Step 4: Run** — `cargo test --lib coords` → PASS.

- [ ] **Step 5: Commit** (с разрешения): `feat(coords): port coordinate logic with legacy quirks and sanitization`

### Task 4: i18n.rs — 6 языков

**Files:**
- Create: `src/i18n.rs`
- Reference (значения строк дословно): `index.html:383-622` (объект `translations`)

**Interfaces:**
- Produces: `pub enum Language { En, Zh, Es, Fr, Ru, Ko }` (`FromStr`-подобный `from_code(&str) -> Language`, невалидный → En; `code() -> &'static str`), `pub enum Key` (36 вариантов: title, clicks10sec, clicksEsc, clickKeys10sec, clickKeysEsc, pressToStart, pressEscToStop, cursorMovement, intervalMs, addPoint, noCoordinates, interval, changePosition, delete, clickAnywhere, clickNewPosition, intervalMin10, clicking10sec, clickingEsc, clicksKeys10sec, clicksKeysEsc, done, stopped, error, startMovingMouse, movingMouseEsc, keysInCycle, keysShow, keysHide, keysHint, keysAllOff, kgLetters, kgDigits, kgNumpad, kgNavigation, kgOther, kgF13), `pub fn t(lang: Language, key: Key) -> &'static str`, `pub const ALL_LANGUAGES: [(Language, &'static str); 6]` (для селектора: код + нативное название из `index.html:275-282`).

- [ ] **Step 1: Падающий тест** — для каждого `Key` и каждого `Language` `t()` возвращает непустую строку; значения для `En` дословно равны строкам из `index.html` (выборочно запиннить 5: title=«Auto Clicker», ru title=«Авто Кликер», zh title=«自动点击器», ko title=«자동 클릭기», ru keysAllOff).

- [ ] **Step 2: Run** — `cargo test --lib i18n` → FAIL.

- [ ] **Step 3: Реализовать** — таблицы транскрибировать из `index.html` verbatim (включая «Ё/`», стрелки, тире).

- [ ] **Step 4: Run** — `cargo test --lib i18n` → PASS.

- [ ] **Step 5: Commit** (с разрешения): `feat(i18n): port 6-language string tables`

### Task 5: Шрифтовые сабсеты + coverage-тест

**Files:**
- Create: `tools/make-font-subsets.py`, `fonts/charset.txt`, `fonts/latin.ttf`, `fonts/sc.ttf`, `fonts/kr.ttf` (бинарники коммитятся)
- Modify: `src/i18n.rs` (тест coverage)

**Interfaces:**
- Produces: `fonts/charset.txt` — отсортированный набор уникальных символов всех строк i18n + KEY_NAMES; три сабсета. `charset.txt` используется тестом coverage; `.ttf` — Task 12 (`include_bytes!`).

- [ ] **Step 1: Скрипт** `tools/make-font-subsets.py`: regex'ом собирает все строковые литералы из `src/i18n.rs` и `src/keys.rs`, пишет `charset.txt` (одна строка — все уникальные символы); запускает `pyftsubset` для трёх базовых шрифтов с `--text-file=charset.txt`: NotoSans-Regular.ttf → `latin.ttf`, NotoSansSC-Regular.otf → `sc.ttf`, NotoSansKR-Regular.otf → `kr.ttf`. Базовые шрифты скачать один раз из google/fonts (URL в шапке скрипта), в репо не коммитить.

- [ ] **Step 2: Run** — `pip install fonttools brotli`; скачать базовые шрифты; `python3 tools/make-font-subsets.py`. Проверка: файлы созданы, `latin.ttf` < 100 КБ, sc/kr — единицы МБ; **убедиться, что стрелки ←↑→↓ и Ё есть в charset.txt** (если NotoSans их не покрывает — взять DejaVuSans как базу latin).

- [ ] **Step 3: Coverage-тест** (в `src/i18n.rs` `#[cfg(test)]`): `include_str!("../fonts/charset.txt")`; каждый `char` каждого значения `t()` для всех языков и всех имён `key_name()` ∈ charset. Run: `cargo test --lib i18n` → PASS.

- [ ] **Step 4: Commit** (с разрешения): `feat(fonts): committed glyph subsets for all 6 UI languages`

### Task 6: settings.rs — config.json с семантикой переноса

**Files:**
- Create: `src/settings.rs`
- Reference (семантика восстановления): `index.html:769-781` (`loadExcludedKeys`)

**Interfaces:**
- Consumes: `keys::ALL_KEYS`, `i18n::Language`.
- Produces: `pub struct Config { pub excluded_keys: Vec<u8>, pub language: Language }`, `pub fn config_dir() -> PathBuf` (`dirs::data_local_dir()/ClickerApp`), `pub fn config_path() -> PathBuf`, `pub fn load() -> Config`, `pub fn save(cfg: &Config) -> std::io::Result<()>`, `pub fn load_from(path: &Path) -> Config`, `pub fn save_to(path: &Path, cfg: &Config) -> std::io::Result<()>`, `pub fn default_config() -> Config`.

- [ ] **Step 1: Падающие тесты** (tempfile): файла нет → дефолт ([0x46,0x52], En); битый JSON → дефолт; `{"excludedKeys": 5}` (не массив) → дефолт; `{"excludedKeys": []}` → пустой (жать всё); `[0x46,0x52,0x46]` → дедуп; коды вне юниверса (0x70, 0x100, не-целые `"x"`) → дропнуты; `lang: "ru"` → Ru, `"xx"` → En; save→load roundtrip сохраняет оба поля.

- [ ] **Step 2: Run** — `cargo test --lib settings` → FAIL.

- [ ] **Step 3: Реализовать** — serde-структура `RawConfig { excluded_keys: Option<serde_json::Value>, language: Option<String> }`; восстановление: Value не массив → дефолт; элементы — только целые (serde_json::Value::is_u64/i64), ∈ ALL_KEYS, дедуп; `save` создаёт каталог `create_dir_all`.

- [ ] **Step 4: Run** — `cargo test --lib settings` → PASS.

- [ ] **Step 5: Commit** (с разрешения): `feat(settings): config.json with faithful restore semantics, clean start (no electron migration)`

### Task 7: input/primitives — батчи SendInput, release, клик

**Files:**
- Create: `src/input/mod.rs`, `src/input/primitives.rs`

**Interfaces:**
- Consumes: `keys::ALL_KEYS`, `keys::EffectiveKeys`.
- Produces: `pub struct HybridBatches { pub press1: Vec<INPUT>, pub release1: Vec<INPUT>, pub press2: Vec<INPUT>, pub release2: Vec<INPUT> }` (тип `windows::Win32::UI::Input::KeyboardAndMouse::INPUT`); `pub fn build_hybrid_batches(keys: &[u8], alpha_keys: &[u8]) -> HybridBatches`; `pub fn send_batch(inputs: &[INPUT]) -> u32`; `pub fn click_once()` (down → sleep 20ms → up → sleep 10ms, mouse_event); `pub fn set_cursor_pos(x: i32, y: i32) -> bool`; `pub fn release_all_keys()` (LEFTUP → Shift 0x10 up → keybd_event KEYUP по ALL_KEYS).

- [ ] **Step 1: Падающие тесты состава батчей** (хост-раннable — `windows` кросс-компилируется, тесты не зовут линкуемые функции): длины (1+n, 1+n, 1+m, m+1); `press1[0]` — mouse, флаг LEFTDOWN (0x0002); `release1[0]` — LEFTUP (0x0004); клавиши press1/press2 — type KEYBDINPUT, wVk по порядку `keys`/`alpha_keys`, dwFlags == 0 (keydown); release-записи — KEYEVENTF_KEYUP; `press2[0]` — wVk == 0x10 (Shift), keydown; `release2` — alpha по порядку, **последний элемент — Shift (0x10) с KEYEVENTF_KEYUP**.

- [ ] **Step 2: Run** — `cargo test --lib input` → FAIL.

- [ ] **Step 3: Реализовать** `src/input/primitives.rs` — состав байт-в-байт как C# `HybridClicker` static ctor (`main.js:216-253`): хелперы `fn key_input(vk: u8, keyup: bool) -> INPUT`, `fn mouse_input(down: bool) -> INPUT`. `send_batch` → `SendInput(len, ptr, size_of::<INPUT>() as i32)`. `click_once`/`release_all_keys`/`set_cursor_pos` — дословный порт (`mouse_event` 0x0002/0x0004, `keybd_event` 0x0002-флаг, `SetCursorPos`). Слипы в `click_once` — обычные `thread::sleep` (контракт таймингов).

- [ ] **Step 4: Run** — `cargo test --lib input` → PASS; `cargo check --target x86_64-pc-windows-gnu` → PASS (линковка WinAPI).

- [ ] **Step 5: Commit** (с разрешения): `feat(input): SendInput hybrid batches, mouse click, release-all`

### Task 8: log + runner — режимы, мовер, стоп-семантика

**Files:**
- Create: `src/log.rs`, `src/runner.rs`, `src/input/clicker.rs`, `src/input/mover.rs`
- Modify: `src/input/mod.rs`

**Interfaces:**
- Consumes: Task 7 primitives, `coords::Coord`.
- Produces: `pub enum Mode { Clicks, ClicksInfinite, Hybrid, HybridInfinite, Moving }`; `pub enum AppEvent { HotkeyEsc, Complete, Stopped, Error(String), Captured { gen: u64, x: i32, y: i32 }, CaptureCancelled { gen: u64 }, CaptureError(String) }`; `pub struct Runner { /* Arc<AtomicBool> stop, busy-флаг, JoinHandle'ы кликера/мовера, Sender<AppEvent> */ }` с `Runner::new(events: Sender<AppEvent>)`, `pub fn is_busy(&self) -> bool`, `pub fn start(&self, mode: Mode, coords: Option<Vec<Coord>>, excluded: Option<&[u8]>) -> Result<(), StartError>`, `pub fn stop(&self)`; `pub fn log(msg: &str)` (log.rs, append + timestamp в `settings::config_dir()/clicker.log`); `pub fn slice_sleep(total_ms: u64, stop: &AtomicBool)` (шаги ≤20 мс); `pub fn smash(batches: &HybridBatches)` (4 send_batch с Sleep 15/10/15/10 — обычными).

- [ ] **Step 1: Падающий тест** `slice_sleep` (в `runner.rs`): с заранее поднятым `AtomicBool` `slice_sleep(5000, &stop)` возвращает быстрее 1 с (Instant).

- [ ] **Step 2: Run** — `cargo test --lib runner` → FAIL.

- [ ] **Step 3: Реализовать.**
  - `log.rs`: append-строки, ошибки игнорировать (лог не должен ронять кликер).
  - `clicker.rs`: `pub fn run_mouse(stop: &AtomicBool, events: &Sender<AppEvent>, seconds: Option<u64>)` — цикл `click_once()` до дедлайна `Instant` (10 c) или стопа; при естественном конце — `log("Done. Total clicks: N")` + `events.send(Complete)`. `pub fn run_hybrid(stop, events, seconds, excluded: Option<&[u8]>)` — `effective_keys` → `build_hybrid_batches` → цикл `smash()` до дедлайна/стопа; при естественном конце `log("Done. Cycles: N, Total actions: M in Tms")` (actions_per_cycle = 1+keys+1+alpha) + `Complete`.
  - `mover.rs`: `pub fn run_mover(stop, coords: &[Coord], with_click: bool)` — по кругу: `log("Moving to: X=x Y=y")` → `set_cursor_pos` → `if with_click { click_once() }` → `slice_sleep(interval)`.
  - `runner.rs`: `start` — busy-guard (`Err` при занятости); спавн кликер-треда по режиму; **связка с мовером** (спеченная фича): для 4 кликер-режимов при непустом `coords` параллельно спавнится мовер `with_click=false`, общий `stop`-флаг; для `Moving` — только мовер `with_click=true`. Хендлы в Mutex; `stop()`: если busy — поднять флаг, в отдельном joiner-треде join-нуть кликер+мовер, **один раз** вызвать `release_all_keys` (AtomicBool-страж), отправить `Stopped`, снять busy; если не busy — просто отправить `Stopped` (паритет: стоп без кликера тоже репортит остановку). Естественный конец timed-кликера: кликер-тред сам гасит мовер — поднимает общий stop после своего выхода (мовер умирает с кликером; `Complete` уходит ровно один).

- [ ] **Step 4: Run** — `cargo test --lib` → PASS; `cargo check --target x86_64-pc-windows-gnu` → PASS.

- [ ] **Step 5: Commit** (с разрешения): `feat(runner): run modes with mover coupling, cooperative stop, file log`

### Task 9: hybrid wiring в runner

**Files:**
- Modify: `src/runner.rs` (arms Hybrid/HybridInfinite в `start`)
- Reference: `main.js:671-697` (warn-if-no-keys → лог)

**Interfaces:**
- Consumes: Task 8 `run_hybrid`.
- Produces: полные 4 кликер-режима; при `effective_keys(excluded).keys.is_empty()` — `log("Warning: all keys are excluded — the clicker will only click")` до старта.

- [ ] **Step 1: Реализовать** два arms + warning.

- [ ] **Step 2: Verify** — `cargo check --target x86_64-pc-windows-gnu` → PASS; `cargo test --lib` → PASS.

- [ ] **Step 3: Commit** (с разрешения): `feat(runner): hybrid modes with empty-key warning`

### Task 10: глобальный ESC (RegisterHotKey)

**Files:**
- Create: `src/input/hotkey.rs`
- Modify: `src/input/mod.rs`, `src/runner.rs`

**Interfaces:**
- Consumes: `AppEvent::HotkeyEsc`, `Runner`.
- Produces: `pub struct EscHotkey { cancel: Sender<()> }`, `pub fn spawn_esc_hotkey(events: Sender<AppEvent>) -> EscHotkey` (тред: `GetCurrentThreadId` → запомнить id; `RegisterHotKey(None, 1, 0, 0x1B)`; цикл `GetMessageW`; `WM_HOTKEY` → `events.send(HotkeyEsc)`; по cancel → `PostThreadMessageW(id, WM_QUIT)`); Runner: `start` после успешного спавна создаёт hotkey (паритет: ESC grabbing только на время прогона), `stop()` первым делом cancel-ает hotkey.

- [ ] **Step 1: Реализовать.**

- [ ] **Step 2: Verify** — `cargo check --target x86_64-pc-windows-gnu` → PASS; `cargo test --lib` → PASS.

- [ ] **Step 3: Commit** (с разрешения): `feat(input): global ESC hotkey registered only while running`

### Task 11: capture worker

**Files:**
- Create: `src/input/capture.rs`
- Modify: `src/input/mod.rs`, `src/runner.rs`

**Interfaces:**
- Consumes: `AppEvent::{Captured, CaptureCancelled, CaptureError}`.
- Produces: `pub struct CaptureHandle { stop: Arc<AtomicBool>, joined: JoinHandle<()> }`, `pub fn spawn_capture(events: Sender<AppEvent>, gen: u64) -> CaptureHandle`; Runner: `pub fn start_capture(&self)` — предыдущий poller стопится (stop + join) перед спавном нового (паритет supersede); `gen`-счётчик в `Captured`/`Cancelled` — UI отбрасывает устаревшие ответы. Логика треда: начальный сэмпл VK_LBUTTON (0x01) high-bit → `was_pressed`; цикл 10 мс (`slice_sleep`): ESC (0x1B) → `CaptureCancelled` + выход; edge «LB только что нажата» → `GetCursorPos` → `Captured{x,y}` + выход.

- [ ] **Step 1: Реализовать.**

- [ ] **Step 2: Verify** — `cargo check --target x86_64-pc-windows-gnu`; `cargo test --lib`.

- [ ] **Step 3: Commit** (с разрешения): `feat(input): click-capture worker with supersede and ESC cancel`

### Task 12: app shell — окно, шрифты, тема, кнопки, event loop, закрытие

**Files:**
- Create: `src/app.rs`
- Reference UI-структура: `index.html:273-360` (разметка), палитра `index.html:7-271`

**Interfaces:**
- Consumes: `i18n`, `settings`, `runner`, `fonts/*.ttf`.
- Produces: `pub fn run() -> eframe::Result<()>`; `struct ClickerApp` (поля: `lang: Language`, `status: String`, `escape_hint: bool`, `excluded: Vec<u8>`, `coords: Vec<Coord>`, `runner: Runner`, `event_rx: Receiver<AppEvent>`, `cfg_path`-save helper); `fn apply_theme(ctx: &Context)` — светлая тема: фон #f0f0f0, константы `GREEN #4caf50`, `BLUE #2196f3`, `ORANGE #ff9800`, `RED #f44336` (виджеты красятся точечно через `ui.style_mut()` на группу кнопок); `fn load_fonts(ctx)` — `FontDefinitions` с latin.ttf, sc.ttf, kr.ttf (порядок fallback: latin → sc → kr).

- [ ] **Step 1: Реализовать:**
  - Окно: title «Auto Clicker», `maximized(true)`, иконка — из build.rs (winresource).
  - Startup: `settings::load()` → lang+excluded; `log("App started")`.
  - Layout (вертикальный центрированный столбец): заголовок `t(title)`; ряд 1 — `Clicks (10 sec)`/`Clicks until ESC`; ряд 2 — `Click+Keys (10 sec)`/`Click+Keys until ESC`; ряд 3 — `Start moving mouse with click` (disabled при пустых coords); статус `t(...)`; escape hint при infinite-режимах.
  - Кнопки: клик → `runner.start(mode, coords_payload, Some(excluded.as_slice()))`, `status = t(clicking10sec|clickingEsc|clicksKeys10sec|clicksKeysEsc|movingMouseEsc)`, escape_hint по режиму; все 5 кнопок disabled при `runner.is_busy()` (и на время capture-запроса — Task 13).
  - Event pump (каждый кадр): `event_rx.try_recv()` в цикле — `Complete` → `status=t(done)`, `Stopped` → `t(stopped)`, `Error(e)` → `t(error)+e`; `HotkeyEsc` → `runner.stop()`.
  - ESC в окне: `input(Key::Escape) == Pressed` → `runner.stop()` (тот же идемпотентный путь).
  - Селектор языка (ComboBox, правый верх): смена → `lang`, `save(Config { excluded_keys: excluded.clone(), language: lang })`, `ViewportCommand::Title(t(title))`, `status` перерисовать.
  - Закрытие окна: `on_exit`/`Option::on_close_event` → `runner.stop()` + `release_all_keys()` один раз (паритет «всё освобождается на выходе»).

- [ ] **Step 2: Verify** — `cargo check --target x86_64-pc-windows-gnu` → PASS; `cargo test --lib` → PASS; `cargo clippy --lib -- -D warnings` → чисто.

- [ ] **Step 3: Commit** (с разрешения): `feat(app): eframe shell with theme, fonts, modes, event loop`

### Task 13: координатная секция UI + capture-поток

**Files:**
- Modify: `src/app.rs`
- Reference: `index.html:341-360` + `renderCoordinates` `index.html:656-720`, `updateCoordInterval` `index.html:705-713`

**Interfaces:**
- Consumes: `coords::*`, `runner.start_capture()`, `AppEvent::{Captured, CaptureCancelled, CaptureError}`.
- Produces: поля `coord_interval_input: String` (default «5000»), `capture_pending: bool`, `editing_index: Option<usize>`; секция: Numeric-инпут интервала + оранжевая кнопка `t(addPoint)`; список координат: строка `(x, y) - t(interval) Nms`, инпут правки интервала, оранжевая `t(changePosition)`, красная `t(delete)`.

- [ ] **Step 1: Реализовать:**
  - Add point: кнопка → `capture_pending=true`, текст `t(clickAnywhere)`, `runner.start_capture()`. `Captured{x,y}` (ген не устарел) → `editing_index` = Some → `replace_coordinate`, None → `add_coordinate` с полем интервала; сброс `capture_pending`. `CaptureCancelled` → тихий сброс (без alert — паритет). `CaptureError(e)` → сброс + `status = t(error)+e`.
  - Change position: `editing_index=Some(i)`, `capture_pending=true`, текст `t(clickNewPosition)`, `start_capture()`.
  - Interval edit: невалидное значение → `status = t(intervalMin10)` + перерисовать как было (`update_interval` уже возвращает без изменений); валидное → `update_interval`.
  - Delete → `remove_coordinate`.
  - Кнопка moving enabled ⇔ `!coords.is_empty()`; пересчитывать после каждой операции.
  - Кнопки старта также disabled при `capture_pending` (паритет `selectCoordBtn.disabled`).

- [ ] **Step 2: Verify** — `cargo check --target x86_64-pc-windows-gnu`; `cargo test --lib`.

- [ ] **Step 3: Commit** (с разрешения): `feat(app): coordinates section with capture flow`

### Task 14: сетка клавиш UI + сохранение настроек

**Files:**
- Modify: `src/app.rs`
- Reference: `index.html:301-339` + `renderKeysGrid/setKeysLocked` `index.html:789-868`

**Interfaces:**
- Consumes: `keys::{key_groups, key_name, ALL_KEYS}`, `settings::{load, save}`.
- Produces: поля `keys_grid_open: bool`, `keys_grid_was_open: bool`; секция: заголовок `t(keysInCycle)` + счётчик `N/86` + кнопка Show/Hide; hint `t(keysHint)`; предупреждение `t(keysAllOff)` при `excluded.len() == ALL_KEYS.len()`; 6 групп `key_groups()`; кнопка клавиши: зелёная с `key_name(code)` (numpad — короткое имя без префикса «Numpad»/«Num»), выключенная — серая с зачёркиванием.

- [ ] **Step 1: Реализовать:**
  - Тоггл клика → исключён/включён в `excluded` → `save(Config { excluded_keys: excluded.clone(), language: lang })` (каждое изменение).
  - Блокировка на время прогона (паритет `setKeysLocked`): при busy — кнопки сетки disabled, контейнер скрыт, `keys_grid_was_open` запоминается; по завершении (Complete/Stopped/Error) — восстановить видимость. (Квод DOM-фокуса «клик блюрит кнопку» в egui структурно отсутствует — pointer-клик не оставляет keyboard focus на кнопке, действие не требуется.)
  - Show/Hide тогглит `keys_grid_open`.

- [ ] **Step 2: Verify** — `cargo check --target x86_64-pc-windows-gnu`; `cargo test --lib`; `cargo fmt --check`.

- [ ] **Step 3: Commit** (с разрешения): `feat(app): key toggle grid with lock-during-run and persistence`

### Task 15: Release-сборка + чек-лист паритета (передача владельцу)

**Files:**
- Create: `docs/parity-checklist.md`, `docs/release-notes-2.0.0-draft.md`
- Build: `target/x86_64-pc-windows-gnu/release/ClickerApp.exe`

**Interfaces:**
- Consumes: всё выше.

- [ ] **Step 1: Release-сборка** — `cargo build --release --target x86_64-pc-windows-gnu`; проверить: exe существует, размер в пределах ~10–25 МБ (с шрифтами); иконка вшита (свойства exe на Windows — на чек-листе).

- [ ] **Step 2: parity-checklist.md** — чек-лист ручной проверки на Windows: 5 режимов (timed — ровно 10 c, статус-тексты); ESC глобально в каждом режиме; статус после ESC в move-only = «остановлено» (не «Готово!»); связка «кликер патрулирует координаты»; capture add/change/cancel; сетка: тогглы, счётчик, lock+collapse при прогоне, персистентность между запусками; 6 языков без квадратов (особенно zh/ko); **Bongo Cat живой**: F/R выключены по умолчанию, F1–F12 не приходят, гибрид работает; DPI-экран: клики по координатам попадают в точки (числа могут отличаться от старой версии); настройки в `%LOCALAPPDATA%\ClickerApp\config.json`, лог пишется; закрытие приложения не оставляет зажатых клавиш.

- [ ] **Step 3: release-notes-2.0.0-draft.md** — в текущем стиле (секции-эмодзи): переписывание на Rust (RAM ~40–80 МБ, exe ~10–25 МБ), функционально паритет, чистый старт настроек, требования Windows 10+ и OpenGL 2.0+.

- [ ] **Step 4: Передать владельцу**: exe + чек-лист. **НЕ публиковать релиз** до явного подтверждения владельца.

- [ ] **Step 5: Commit** (с разрешения): `docs: parity checklist and 2.0.0 release notes draft`

### Task 16: cleanup — удаление JS-приложения, README/AGENTS (gated: только после подтверждения паритета владельцем)

**Files:**
- Delete: `main.js`, `preload.js`, `index.html`, `lib/`, `test/`, `package.json`, `package-lock.json`, `.eslintrc.js`, `.prettierrc.json`, `.github/workflows/lint.yml`
- Modify: `README.md` (раздел сборки → cargo/x86_64-pc-windows-gnu; пользовательская часть остаётся), `AGENTS.md` (переписать: архитектура Rust, валидация `cargo fmt/clippy/test --lib` + `cargo check --target x86_64-pc-windows-gnu`, Bongo Cat-контракт и правила клавиш переносятся дословно)

- [ ] **Step 1: Удалить JS-стек**, обновить README и AGENTS.md.

- [ ] **Step 2: Verify** — `cargo test --lib`, `cargo check --target x86_64-pc-windows-gnu`, `cargo fmt --check`, `cargo clippy --lib -- -D warnings` → всё чисто; `git status` не содержит мусора.

- [ ] **Step 3: Commit** (с разрешения): `chore: remove electron app, docs for rust build`
