#!/usr/bin/env python3
"""Build the committed UI font subsets (Task 5 of the rust-rewrite plan).

Pipeline
    1. Scan every Rust string literal in ``src/i18n.rs`` and ``src/keys.rs``
       (comments stripped, Rust escapes unescaped) and write the sorted,
       unique character inventory to ``fonts/charset.txt``.
    2. Acquire the base fonts once into ``tools/cache/base/`` (NOT committed):
       - ``DejaVuSans.ttf`` from the local system fonts (has Latin, Cyrillic,
         the arrows U+2190-2193 and punctuation — Noto Sans may lack arrows,
         so per controller ruling R6b it is the latin.ttf base);
       - Noto Sans SC / KR variable TTFs downloaded from the google/fonts repo:
         https://github.com/google/fonts/raw/main/ofl/notosanssc/NotoSansSC%5Bwght%5D.ttf
         https://github.com/google/fonts/raw/main/ofl/notosanskr/NotoSansKR%5Bwght%5D.ttf
       The variable fonts are instantiated to static Regular (wght=400) first
       — egui/ab_glyph renders glyf outlines of static fonts only (R6a).
    3. Run ``pyftsubset`` (fontTools.subset) for each base with
       ``--text-file=charset.txt --no-hinting --layout-features= ``
       ``--notdef-outline`` plus name-table stripping, producing
       ``fonts/latin.ttf``, ``fonts/sc.ttf`` and ``fonts/kr.ttf`` (committed).
    4. Verify coverage the hard way (R6c): reopen each output font, read its
       real cmap and assert that the UNION of the three cmaps covers every
       character of charset.txt. On any missing character print it and exit
       non-zero — pyftsubset silently skipping unknown codepoints must never
       mask a tofu (□) bug.

Run with the project's font venv:  tools/cache/venv/bin/python tools/make-font-subsets.py
"""

import shutil
import subprocess
import sys
import unicodedata
import urllib.request
from pathlib import Path

from fontTools import ttLib
from fontTools.varLib import instancer

REPO_ROOT = Path(__file__).resolve().parent.parent
SRC_FILES = [REPO_ROOT / "src" / "i18n.rs", REPO_ROOT / "src" / "keys.rs"]
CHARSET_PATH = REPO_ROOT / "fonts" / "charset.txt"
CACHE_BASE = REPO_ROOT / "tools" / "cache" / "base"

DEJAVU_CANDIDATES = [
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
]

NOTO_URLS = {
    # google/fonts variable TTFs (TrueType glyf outlines, R6a)
    "NotoSansSC[wght].ttf": "https://github.com/google/fonts/raw/main/ofl/notosanssc/NotoSansSC%5Bwght%5D.ttf",
    "NotoSansKR[wght].ttf": "https://github.com/google/fonts/raw/main/ofl/notosanskr/NotoSansKR%5Bwght%5D.ttf",
}

# Output font -> base font used to build it (ruling R6b).
SUBSETS = {
    REPO_ROOT / "fonts" / "latin.ttf": "DejaVuSans.ttf",
    REPO_ROOT / "fonts" / "sc.ttf": "NotoSansSC-Regular.ttf",
    REPO_ROOT / "fonts" / "kr.ttf": "NotoSansKR-Regular.ttf",
}

# Chars whose presence in the inventory is called out explicitly in the task
# (arrows come from keys::key_name, «Ё» from the 0xC0 OEM name).
MUST_HAVE = ["←", "↑", "→", "↓", "Ё"]


def collect_string_literals(src: str) -> list[str]:
    """Extract the content of every double-quoted string literal, skipping
    // and /* */ comments (a doc comment may contain quotes) and char
    literals/lifetimes (so quotes cannot desynchronize the scanner)."""
    literals: list[str] = []
    i, n = 0, len(src)
    while i < n:
        c = src[i]
        if c == "/" and src[i + 1 : i + 2] == "/":
            end = src.find("\n", i)
            i = n if end == -1 else end + 1
        elif c == "/" and src[i + 1 : i + 2] == "*":
            end = src.find("*/", i + 2)
            if end == -1:
                raise ValueError("unterminated /* comment")
            i = end + 2
        elif c == '"':
            i += 1
            buf: list[str] = []
            while i < n:
                if src[i] == "\\" and i + 1 < n:
                    buf.append(src[i : i + 2])
                    i += 2
                elif src[i] == '"':
                    i += 1
                    break
                else:
                    buf.append(src[i])
                    i += 1
            else:
                raise ValueError("unterminated string literal")
            literals.append("".join(buf))
        elif c == "'":
            if src[i + 1 : i + 2] == "\\":  # char literal with escape
                end = src.find("'", i + 2)
                if end == -1:
                    raise ValueError("unterminated char literal")
                i = end + 1
            elif src[i + 2 : i + 3] == "'":  # plain char literal, e.g. ' '
                i += 3
            # else: lifetime ('static) — not a literal, advance one char
            else:
                i += 1
        else:
            i += 1
    return literals


ESCAPES = {"n": "\n", "t": "\t", "r": "\r", "0": "\0", "\\": "\\", '"': '"', "'": "'"}


def rust_unescape(raw: str) -> str:
    """Unescape Rust string escapes so charset.txt holds real characters."""
    out: list[str] = []
    i, n = 0, len(raw)
    while i < n:
        c = raw[i]
        if c != "\\":
            out.append(c)
            i += 1
            continue
        e = raw[i + 1]
        if e in ESCAPES:
            out.append(ESCAPES[e])
            i += 2
        elif e == "u":
            close = raw.index("}", i + 2)
            out.append(chr(int(raw[i + 3 : close], 16)))
            i = close + 1
        else:
            raise ValueError(f"unsupported Rust escape: \\{e}")
    return "".join(out)


def build_charset() -> set[str]:
    raw: set[str] = set()
    for path in SRC_FILES:
        literals = collect_string_literals(path.read_text(encoding="utf-8"))
        raw |= set("".join(rust_unescape(l) for l in literals))
    if not raw:
        raise SystemExit(f"no string literals found in {[str(p) for p in SRC_FILES]}")
    # Control codes (Cc: C0 range + DEL) are layout directives, never drawn
    # glyphs — e.g. a "\n" in a test's format string. No font maps them in its
    # cmap, so keeping them would make the union check fail forever, and they
    # would break charset.txt's one-line format. Drop them.
    chars = {c for c in raw if unicodedata.category(c) != "Cc"}
    dropped = sorted(raw - chars)
    if dropped:
        print(f"dropped control chars from inventory: {[hex(ord(c)) for c in dropped]}")
    # No trailing newline: fonts have no U+000A glyph, and the subsetter must
    # be fed exactly the inventory (the coverage test reads this file too).
    CHARSET_PATH.parent.mkdir(parents=True, exist_ok=True)
    CHARSET_PATH.write_text("".join(sorted(chars)), encoding="utf-8")
    return chars


def acquire_base_fonts() -> None:
    CACHE_BASE.mkdir(parents=True, exist_ok=True)
    dejavu = CACHE_BASE / "DejaVuSans.ttf"
    if not dejavu.exists():
        for candidate in DEJAVU_CANDIDATES:
            if Path(candidate).exists():
                shutil.copyfile(candidate, dejavu)
                break
        else:
            raise SystemExit(f"DejaVuSans.ttf not found in {DEJAVU_CANDIDATES}")
    for name, url in NOTO_URLS.items():
        target = CACHE_BASE / name
        if not target.exists():
            print(f"downloading {url}")
            urllib.request.urlretrieve(url, target)


def instantiate_static_regular(vf_name: str, static_name: str) -> None:
    """Pin the variable font to its Regular instance (egui needs static glyf)."""
    static_path = CACHE_BASE / static_name
    if static_path.exists():
        return
    font = ttLib.TTFont(CACHE_BASE / vf_name)
    if "fvar" in font:
        instancer.instantiateVariableFont(font, {"wght": 400}, inplace=True, updateFontNames=False)
    font.save(static_path)


def run_pyftsubset(base: Path, output: Path) -> None:
    cmd = [
        sys.executable,
        "-m",
        "fontTools.subset",
        str(base),
        f"--output-file={output}",
        f"--text-file={CHARSET_PATH}",
        "--no-hinting",
        "--layout-features=",  # drop all layout features
        "--notdef-outline",  # keep the tofu box drawable
        "--name-IDs=",  # strip name records
        "--name-languages=",
    ]
    subprocess.run(cmd, check=True)


def verify_coverage(charset: set[str]) -> bool:
    """R6c: read the OUTPUT fonts' cmaps and check the union covers charset."""
    union: set[int] = set()
    ok = True
    for output in SUBSETS:
        font = ttLib.TTFont(output)
        if "glyf" not in font:
            print(f"FAIL: {output.name} has no glyf table (egui needs TrueType outlines)")
            ok = False
            continue
        cmap = set(font.getBestCmap())
        union |= cmap
        print(f"{output.name}: {output.stat().st_size:>8,} bytes, {len(cmap)} mapped codepoints")
    missing = sorted(ch for ch in charset if ord(ch) not in union)
    if missing:
        ok = False
        print(f"FAIL: {len(missing)} charset chars missing from the union of the three cmaps:")
        for ch in missing:
            print(f"  U+{ord(ch):04X} {ch!r}")
    else:
        print(f"UNION COVERAGE: PASS — all {len(charset)} charset chars are mapped in latin/sc/kr")
    for ch in MUST_HAVE:
        present = ord(ch) in union
        print(f"  {ch!r} (U+{ord(ch):04X}) in union: {'yes' if present else 'NO'}")
        ok &= present
    return ok


def main() -> None:
    charset = build_charset()
    print(f"charset.txt: {len(charset)} unique chars from {[p.name for p in SRC_FILES]}")
    acquire_base_fonts()
    for output, base_name in SUBSETS.items():
        output.parent.mkdir(parents=True, exist_ok=True)
        if base_name.startswith("NotoSans"):
            instantiate_static_regular(base_name.replace("-Regular", "[wght]"), base_name)
        run_pyftsubset(CACHE_BASE / base_name, output)
    if not verify_coverage(charset):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
