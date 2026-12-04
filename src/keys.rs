//! The hybrid clicker key set, ported from `lib/hybrid-keys.js` with its
//! invariant suite from `test/hybrid-keys.test.js` — the Bongo Cat contract.

// Keys that must never be sent by the hybrid clicker: each one is bound to an
// action in Bongo Cat that the constant key spam would trigger. The test suite
// asserts none of them are in HYBRID_KEYS, so a future edit cannot bring one
// back unnoticed.
#[derive(Debug, Clone, Copy)]
pub struct ForbiddenKey {
    pub code: u8,
    pub name: &'static str,
    pub reason: &'static str,
}

// 14 entries: R + F + F1-F12, exactly as in lib/hybrid-keys.js.
pub const FORBIDDEN_KEYS: [ForbiddenKey; 14] = [
    ForbiddenKey {
        code: 0x52,
        name: "R",
        reason: "rotates the cat in Bongo Cat (issue #2)",
    },
    ForbiddenKey {
        code: 0x46,
        name: "F",
        reason: "flips the cat horizontally in Bongo Cat (issue #7)",
    },
    // F1-F12 break the game outright.
    ForbiddenKey {
        code: 0x70,
        name: "F1",
        reason: "breaks the game (Bongo Cat)",
    },
    ForbiddenKey {
        code: 0x71,
        name: "F2",
        reason: "breaks the game (Bongo Cat)",
    },
    ForbiddenKey {
        code: 0x72,
        name: "F3",
        reason: "breaks the game (Bongo Cat)",
    },
    ForbiddenKey {
        code: 0x73,
        name: "F4",
        reason: "breaks the game (Bongo Cat)",
    },
    ForbiddenKey {
        code: 0x74,
        name: "F5",
        reason: "breaks the game (Bongo Cat)",
    },
    ForbiddenKey {
        code: 0x75,
        name: "F6",
        reason: "breaks the game (Bongo Cat)",
    },
    ForbiddenKey {
        code: 0x76,
        name: "F7",
        reason: "breaks the game (Bongo Cat)",
    },
    ForbiddenKey {
        code: 0x77,
        name: "F8",
        reason: "breaks the game (Bongo Cat)",
    },
    ForbiddenKey {
        code: 0x78,
        name: "F9",
        reason: "breaks the game (Bongo Cat)",
    },
    ForbiddenKey {
        code: 0x79,
        name: "F10",
        reason: "breaks the game (Bongo Cat)",
    },
    ForbiddenKey {
        code: 0x7a,
        name: "F11",
        reason: "breaks the game (Bongo Cat)",
    },
    ForbiddenKey {
        code: 0x7b,
        name: "F12",
        reason: "breaks the game (Bongo Cat)",
    },
];

// Single source of truth for the hybrid clicker key set.
// NEVER add a key listed in FORBIDDEN_KEYS above.
pub const HYBRID_KEYS: [u8; 84] = [
    0x25, 0x26, 0x27, 0x28, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0xbd, 0xbb,
    0x60, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x6b, 0x6d, 0x6e, 0x6f, 0x41,
    0x42, 0x43, 0x44, 0x45, 0x47, 0x48, 0x49, 0x4a, 0x4b, 0x4c, 0x4d, 0x4e, 0x4f, 0x50, 0x51, 0x53,
    0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0xba, 0xbf, 0xc0, 0xdb, 0xdc, 0xdd, 0xde, 0xbc, 0xbe,
    0x7c, 0x7d, 0x7e, 0x7f, 0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x20, 0x08, 0x2d, 0x2e,
    0x24, 0x23, 0x21, 0x22,
];

// Every key the hybrid clicker can EVER press: HYBRID_KEYS plus F (0x46) and
// R (0x52). F and R stay excluded by DEFAULT (Bongo Cat issues #2/#7) but the
// user may re-enable them via the renderer's toggle grid — their presence here
// is deliberate, do NOT "clean them up". F1-F12 (0x70-0x7B) are outside this
// universe, so nothing can ever re-enable them.
pub const ALL_KEYS: [u8; 86] = {
    let mut all = [0u8; 86];
    let mut i = 0;
    while i < HYBRID_KEYS.len() {
        all[i] = HYBRID_KEYS[i];
        i += 1;
    }
    all[84] = 0x46;
    all[85] = 0x52;
    all
};

// Keys excluded by default: F and R (Bongo Cat issues #2/#7). The user can
// lift this via the toggle grid.
pub const DEFAULT_EXCLUDED_CODES: [u8; 2] = [0x46, 0x52];

/// Display names for the renderer's toggle grid — exactly one per ALL_KEYS
/// entry (asserted by the test suite). OEM names follow the US keyboard layout;
/// 0xC0 shows as Ё on the Russian layout.
///
/// Codes outside ALL_KEYS are unnamed (the JS lookup returned `undefined`).
pub fn key_name(code: u8) -> &'static str {
    match code {
        0x08 => "Bksp",
        0x20 => "Space",
        0x21 => "PgUp",
        0x22 => "PgDn",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "←",
        0x26 => "↑",
        0x27 => "→",
        0x28 => "↓",
        0x2d => "Ins",
        0x2e => "Del",
        0x30 => "0",
        0x31 => "1",
        0x32 => "2",
        0x33 => "3",
        0x34 => "4",
        0x35 => "5",
        0x36 => "6",
        0x37 => "7",
        0x38 => "8",
        0x39 => "9",
        0x41 => "A",
        0x42 => "B",
        0x43 => "C",
        0x44 => "D",
        0x45 => "E",
        0x46 => "F",
        0x47 => "G",
        0x48 => "H",
        0x49 => "I",
        0x4a => "J",
        0x4b => "K",
        0x4c => "L",
        0x4d => "M",
        0x4e => "N",
        0x4f => "O",
        0x50 => "P",
        0x51 => "Q",
        0x52 => "R",
        0x53 => "S",
        0x54 => "T",
        0x55 => "U",
        0x56 => "V",
        0x57 => "W",
        0x58 => "X",
        0x59 => "Y",
        0x5a => "Z",
        0x60 => "Numpad0",
        0x61 => "Numpad1",
        0x62 => "Numpad2",
        0x63 => "Numpad3",
        0x64 => "Numpad4",
        0x65 => "Numpad5",
        0x66 => "Numpad6",
        0x67 => "Numpad7",
        0x68 => "Numpad8",
        0x69 => "Numpad9",
        0x6a => "Num*",
        0x6b => "Num+",
        0x6d => "Num-",
        0x6e => "Num.",
        0x6f => "Num/",
        0x7c => "F13",
        0x7d => "F14",
        0x7e => "F15",
        0x7f => "F16",
        0x80 => "F17",
        0x81 => "F18",
        0x82 => "F19",
        0x83 => "F20",
        0x84 => "F21",
        0x85 => "F22",
        0x86 => "F23",
        0x87 => "F24",
        0xba => ";",
        0xbb => "=",
        0xbc => ",",
        0xbd => "-",
        0xbe => ".",
        0xbf => "/",
        0xc0 => "Ё/`",
        0xdb => "[",
        0xdc => "\\",
        0xdd => "]",
        0xde => "'",
        _ => "",
    }
}

/// The effective hybrid key set: every pressable key plus the A-Z subset used
/// for the shift-combo batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveKeys {
    pub keys: Vec<u8>,
    pub alpha_keys: Vec<u8>,
}

/// Resolve the effective hybrid key set from a list of excluded VK codes.
/// - `None` falls back to DEFAULT_EXCLUDED_CODES — a missing IPC payload field
///   must never silently re-enable F and R.
/// - `Some(&[])` means "press everything" (deliberate user opt-in).
/// - Excluded codes outside ALL_KEYS simply match nothing, so F1-F12 can never
///   appear. (JS also dropped non-integer/out-of-byte entries; u8 cannot hold
///   them, and filtering raw JSON values is Task 6's job.)
///
/// Always returns fresh vectors; never mutates ALL_KEYS or HYBRID_KEYS.
pub fn effective_keys(excluded: Option<&[u8]>) -> EffectiveKeys {
    let excluded: &[u8] = excluded.unwrap_or(&DEFAULT_EXCLUDED_CODES);
    let keys: Vec<u8> = ALL_KEYS
        .iter()
        .copied()
        .filter(|code| *code > 0x00 && !excluded.contains(code))
        .collect();
    let alpha_keys: Vec<u8> = keys
        .iter()
        .copied()
        .filter(|code| (0x41..=0x5A).contains(code))
        .collect();
    EffectiveKeys { keys, alpha_keys }
}

/// Display groups for the renderer's toggle grid — the same partition of
/// ALL_KEYS as `KEY_GROUPS` in index.html. Labels are i18n keys (resolved by
/// the i18n module).
pub fn key_groups() -> Vec<(&'static str, Vec<u8>)> {
    let mut letters: Vec<u8> = ALL_KEYS
        .iter()
        .copied()
        .filter(|code| (0x41..=0x5A).contains(code))
        .collect();
    letters.sort();
    let digits: Vec<u8> = ALL_KEYS
        .iter()
        .copied()
        .filter(|code| (0x30..=0x39).contains(code))
        .collect();
    let mut numpad: Vec<u8> = ALL_KEYS
        .iter()
        .copied()
        .filter(|code| (0x60..=0x6f).contains(code))
        .collect();
    numpad.sort();
    let f13: Vec<u8> = ALL_KEYS
        .iter()
        .copied()
        .filter(|code| (0x7c..=0x87).contains(code))
        .collect();
    vec![
        ("kgLetters", letters),
        ("kgDigits", digits),
        ("kgNumpad", numpad),
        (
            "kgNavigation",
            vec![0x25, 0x26, 0x27, 0x28, 0x24, 0x23, 0x21, 0x22, 0x2d, 0x2e],
        ),
        (
            "kgOther",
            vec![
                0x20, 0x08, 0xba, 0xbb, 0xbc, 0xbd, 0xbe, 0xbf, 0xc0, 0xdb, 0xdc, 0xdd, 0xde,
            ],
        ),
        ("kgF13", f13),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(mut codes: Vec<u8>) -> Vec<u8> {
        codes.sort();
        codes
    }

    /// Alpha keys (A-Z) of the hybrid set — the JS `HYBRID_ALPHA_KEYS`
    /// derivation, recomputed here as the test oracle.
    fn hybrid_alpha() -> Vec<u8> {
        HYBRID_KEYS
            .iter()
            .copied()
            .filter(|code| (0x41..=0x5A).contains(code))
            .collect()
    }

    fn forbidden_contains(code: u8) -> bool {
        FORBIDDEN_KEYS.iter().any(|k| k.code == code)
    }

    /// no forbidden key is in the hybrid key set
    #[test]
    fn no_forbidden_key_is_in_the_hybrid_key_set() {
        for forbidden in FORBIDDEN_KEYS {
            assert!(
                !HYBRID_KEYS.contains(&forbidden.code),
                "{} (0x{:x}) must stay out: {}",
                forbidden.name,
                forbidden.code,
                forbidden.reason
            );
        }
    }

    /// F is forbidden — it flips the cat in Bongo Cat (issue #7)
    #[test]
    fn f_is_forbidden_it_flips_the_cat_in_bongo_cat_issue_7() {
        let f = FORBIDDEN_KEYS.iter().find(|k| k.code == 0x46);
        assert!(f.is_some(), "0x46 must be listed in FORBIDDEN_KEYS");
        assert!(!HYBRID_KEYS.contains(&0x46));
        // JS asserts HYBRID_ALPHA_KEYS; the shipped alpha set in Rust is
        // effective_keys(None).alpha_keys (identical to HYBRID_KEYS ∩ A-Z).
        assert!(!effective_keys(None).alpha_keys.contains(&0x46));
    }

    /// R is still forbidden — it rotates the cat (issue #2)
    #[test]
    fn r_is_still_forbidden_it_rotates_the_cat_issue_2() {
        assert!(forbidden_contains(0x52));
        assert!(!HYBRID_KEYS.contains(&0x52));
    }

    /// F1-F12 are still forbidden
    #[test]
    fn f1_f12_are_still_forbidden() {
        for code in 0x70..=0x7b {
            assert!(
                forbidden_contains(code),
                "0x{:x} must be listed in FORBIDDEN_KEYS",
                code
            );
            assert!(!HYBRID_KEYS.contains(&code));
        }
    }

    /// the hybrid key set has no duplicates
    #[test]
    fn the_hybrid_key_set_has_no_duplicates() {
        let mut deduped = sorted(HYBRID_KEYS.to_vec());
        deduped.dedup();
        assert_eq!(deduped.len(), HYBRID_KEYS.len());
    }

    /// every key fits in the byte keybd_event/SendInput expects
    #[test]
    fn every_key_fits_in_the_byte_keybd_event_sendinput_expects() {
        // u8 already enforces the 0x00..=0xff range; JS's `code > 0x00` check
        // is what remains to assert.
        for code in HYBRID_KEYS {
            assert_ne!(code, 0x00, "0x{:x} is not a valid virtual-key byte", code);
        }
    }

    /// alpha keys are exactly the A-Z entries of the hybrid set
    #[test]
    fn alpha_keys_are_exactly_the_a_z_entries_of_the_hybrid_set() {
        assert_eq!(effective_keys(None).alpha_keys, hybrid_alpha());
        // A-Z minus R and F
        assert_eq!(hybrid_alpha().len(), 24);
    }

    /// ALL_KEYS is HYBRID_KEYS plus F and R (86 total, no duplicates)
    #[test]
    fn all_keys_is_hybrid_keys_plus_f_and_r_86_total_no_duplicates() {
        assert_eq!(ALL_KEYS.len(), 86);
        let mut expected = HYBRID_KEYS.to_vec();
        expected.extend_from_slice(&[0x46, 0x52]);
        assert_eq!(sorted(ALL_KEYS.to_vec()), sorted(expected));
        let mut deduped = sorted(ALL_KEYS.to_vec());
        deduped.dedup();
        assert_eq!(deduped.len(), ALL_KEYS.len());
    }

    /// ALL_KEYS never contains F1-F12
    #[test]
    fn all_keys_never_contains_f1_f12() {
        for code in 0x70..=0x7b {
            assert!(
                !ALL_KEYS.contains(&code),
                "0x{:x} leaked into ALL_KEYS",
                code
            );
        }
    }

    /// DEFAULT_EXCLUDED_CODES is exactly [F, R]
    #[test]
    fn default_excluded_codes_is_exactly_f_r() {
        assert_eq!(DEFAULT_EXCLUDED_CODES, [0x46, 0x52]);
    }

    /// effectiveKeys with no argument reproduces the default key set
    #[test]
    fn effective_keys_with_no_argument_reproduces_the_default_key_set() {
        let result = effective_keys(None);
        assert_eq!(result.keys, HYBRID_KEYS.to_vec());
        assert_eq!(result.alpha_keys, hybrid_alpha());
    }

    /// effectiveKeys falls back to the default exclusion for null and non-arrays
    ///
    /// Port note: `Option<&[u8]>` has no non-array case; the JS string input
    /// (`"0x52"`) is handled by the JSON-filtering layer (Task 6).
    #[test]
    fn effective_keys_falls_back_to_the_default_exclusion_for_null_and_non_arrays() {
        assert_eq!(effective_keys(None).keys, HYBRID_KEYS.to_vec());
    }

    /// effectiveKeys([F, R]) equals the current shipped behavior
    #[test]
    fn effective_keys_f_r_equals_the_current_shipped_behavior() {
        let result = effective_keys(Some(&[0x46, 0x52]));
        assert_eq!(result.keys, HYBRID_KEYS.to_vec());
        assert_eq!(result.alpha_keys, hybrid_alpha());
    }

    /// effectiveKeys([]) presses everything: 86 keys, 26 alpha, F and R included
    #[test]
    fn effective_keys_empty_presses_everything_86_keys_26_alpha_f_and_r_included() {
        let result = effective_keys(Some(&[]));
        assert_eq!(result.keys.len(), 86);
        assert_eq!(result.alpha_keys.len(), 26);
        assert!(
            result.keys.contains(&0x46),
            "F must be pressable when not excluded"
        );
        assert!(
            result.keys.contains(&0x52),
            "R must be pressable when not excluded"
        );
    }

    /// effectiveKeys removes an excluded letter from both key sets
    #[test]
    fn effective_keys_removes_an_excluded_letter_from_both_key_sets() {
        let result = effective_keys(Some(&[0x51]));
        assert!(!result.keys.contains(&0x51));
        assert!(!result.alpha_keys.contains(&0x51));
        // Baseline [] = all 26 letters; excluding Q leaves 25 (F/R stay included).
        assert_eq!(
            result.alpha_keys.len(),
            effective_keys(Some(&[])).alpha_keys.len() - 1
        );
    }

    /// effectiveKeys ignores out-of-universe codes — F1-F12 can never appear
    ///
    /// Port note: the JS list included 0x100, which cannot exist in u8.
    #[test]
    fn effective_keys_ignores_out_of_universe_codes_f1_f12_can_never_appear() {
        let result = effective_keys(Some(&[0x70, 0x7b, 0x05, 0x5b]));
        for code in 0x70..=0x7b {
            assert!(!result.keys.contains(&code));
        }
        assert_eq!(result.keys.len(), 86);
    }

    /// effectiveKeys collapses duplicate exclusions
    #[test]
    fn effective_keys_collapses_duplicate_exclusions() {
        assert_eq!(
            effective_keys(Some(&[0x51, 0x51, 81])).keys,
            effective_keys(Some(&[0x51])).keys
        );
    }

    /// effectiveKeys returns fresh arrays and never mutates its sources
    ///
    /// Port note: const arrays are immutable in Rust, so freshness is asserted
    /// by mutating the returned Vec and checking a fresh call is unaffected.
    #[test]
    fn effective_keys_returns_fresh_arrays_and_never_mutates_its_sources() {
        let all_snapshot = ALL_KEYS;
        let hybrid_snapshot = HYBRID_KEYS;
        let result = effective_keys(Some(&[0x51]));
        let mut keys = result.keys.clone();
        keys.push(0x70);
        assert!(!ALL_KEYS.contains(&0x70));
        assert_eq!(ALL_KEYS, all_snapshot);
        assert_eq!(HYBRID_KEYS, hybrid_snapshot);
        let fresh = effective_keys(None);
        assert_eq!(fresh.keys.len(), 84);
        assert!(!fresh.keys.contains(&0x70));
    }

    /// KEY_NAMES is a bijection over ALL_KEYS with unique names
    #[test]
    fn key_names_is_a_bijection_over_all_keys_with_unique_names() {
        let names: Vec<&str> = ALL_KEYS.iter().map(|code| key_name(*code)).collect();
        assert_eq!(names.len(), 86);
        for name in &names {
            assert!(!name.is_empty());
        }
        let unique = {
            let mut sorted_names = names.clone();
            sorted_names.sort();
            sorted_names.dedup();
            sorted_names.len()
        };
        assert_eq!(unique, names.len());
        let lowered: Vec<String> = names.iter().map(|name| name.to_lowercase()).collect();
        let unique_lowered = {
            let mut sorted_lowered = lowered.clone();
            sorted_lowered.sort();
            sorted_lowered.dedup();
            sorted_lowered.len()
        };
        assert_eq!(unique_lowered, lowered.len());
        // Codes outside ALL_KEYS are unnamed (the JS lookup returned undefined),
        // including the F1-F12 band right next to the universe.
        assert_eq!(key_name(0x70), "");
    }

    /// key_groups() union covers ALL_KEYS exactly once (new — grid parity with
    /// index.html KEY_GROUPS)
    #[test]
    fn key_groups_union_covers_all_keys_exactly_once() {
        let groups = key_groups();
        let labels: Vec<&str> = groups.iter().map(|(label, _)| *label).collect();
        assert_eq!(
            labels,
            [
                "kgLetters",
                "kgDigits",
                "kgNumpad",
                "kgNavigation",
                "kgOther",
                "kgF13"
            ]
        );
        let flat: Vec<u8> = groups
            .iter()
            .flat_map(|(_, codes)| codes.iter().copied())
            .collect();
        assert_eq!(
            flat.len(),
            86,
            "groups must not repeat a code across the grid"
        );
        assert_eq!(sorted(flat), sorted(ALL_KEYS.to_vec()));
    }
}
