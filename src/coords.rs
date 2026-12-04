//! Pure coordinate/interval logic, ported from `lib/coordinates.js` with its
//! characterization suite from `test/coordinates.test.js`. Used by the runner
//! to interpolate only validated, in-range values into the generated
//! PowerShell script.

/// Default per-move pause in milliseconds when the captured value is not a
/// usable number (`parseInterval(...) || 5000`).
pub const DEFAULT_INTERVAL: i32 = 5000;

/// Floor for accepted interval edits: the UI number input's minimum.
pub const MIN_INTERVAL: i32 = 10;

/// One captured point of the move loop: screen position plus the pause after
/// the click, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coord {
    pub x: i32,
    pub y: i32,
    pub interval: i32,
}

/// Parse an interval value; returns the integer prefix, or `None` when the
/// string does not start with a number. JS `parseInt(value, 10)` semantics:
/// skip leading whitespace, optional sign, then consume the ASCII digit run
/// and stop at the first non-digit ("10.5" → 10, "1e3" → 1, "  12" → 12,
/// "abc"/"" → None).
///
/// Port notes:
/// - JS also accepted number inputs (parseInt stringifies them); Rust callers
///   pass the string the UI already produced.
/// - A digit run too large for i32 is unrepresentable here (JS kept the full
///   double); it is treated like any other parse failure. The sanitize path
///   is where raw f64 magnitudes get clamped instead.
pub fn parse_interval(s: &str) -> Option<i32> {
    let rest = s.trim_start();
    // parseInt accepts both signs; radix 10 also makes "0x1F" parse as 0
    // (stops at 'x'), reproducing the JS comment in lib/coordinates.js.
    let (negative, rest) = match rest.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, rest.strip_prefix('+').unwrap_or(rest)),
    };
    // Only the ASCII digit run is consumed; `char::is_numeric` would swallow
    // non-ASCII digits that i32::from_str then rejects, changing the split.
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    digits
        .parse::<i32>()
        .ok()
        .map(|n| if negative { -n } else { n })
}

/// Whether an interval value is acceptable (numeric and >= MIN_INTERVAL).
pub fn is_valid_interval(s: &str) -> bool {
    matches!(parse_interval(s), Some(n) if n >= MIN_INTERVAL)
}

/// Append a captured point. The interval falls back to DEFAULT_INTERVAL when
/// the provided value is not a usable number. Mirrors the old
/// `parseInt() || 5000`: 0 is falsy too, and exotic strings like "1e3" → 1
/// and "-5" → -5 are kept as-is (truthy in JS even though invalid intervals).
pub fn add_coordinate(coords: &[Coord], x: i32, y: i32, interval: &str) -> Vec<Coord> {
    // JS `parseInterval(point.interval) || DEFAULT_INTERVAL`: 0 is falsy too.
    let interval = match parse_interval(interval) {
        None | Some(0) => DEFAULT_INTERVAL,
        Some(n) => n,
    };
    let mut next = coords.to_vec();
    next.push(Coord { x, y, interval });
    next
}

/// Replace the position of an existing coordinate, keeping its interval.
/// Out-of-range indexes return the list unchanged (the JS negative-index case
/// is unrepresentable in usize).
pub fn replace_coordinate(coords: &[Coord], index: usize, x: i32, y: i32) -> Vec<Coord> {
    let mut next = coords.to_vec();
    if let Some(existing) = next.get_mut(index) {
        existing.x = x;
        existing.y = y;
    }
    next
}

/// Remove a coordinate by index. Out-of-range indexes return the list
/// unchanged.
pub fn remove_coordinate(coords: &[Coord], index: usize) -> Vec<Coord> {
    let mut next = coords.to_vec();
    if index < next.len() {
        next.remove(index);
    }
    next
}

/// Update the interval of a coordinate. Returns the list unchanged when the
/// interval is invalid (the caller surfaces the validation message).
pub fn update_interval(coords: &[Coord], index: usize, value: &str) -> Vec<Coord> {
    // Validity first, exactly like the JS check order; an invalid or
    // out-of-range request returns the list unchanged.
    let interval = match parse_interval(value) {
        Some(n) if n >= MIN_INTERVAL => n,
        _ => return coords.to_vec(),
    };
    let mut next = coords.to_vec();
    if let Some(existing) = next.get_mut(index) {
        existing.interval = interval;
    }
    next
}

/// Payload for the main process: the coordinates, or None when empty (JS
/// `getCoords`).
pub fn to_payload(coords: &[Coord]) -> Option<Vec<Coord>> {
    if coords.is_empty() {
        None
    } else {
        Some(coords.to_vec())
    }
}

/// A coordinate as it arrives over IPC before validation. JS values of any
/// shape (strings, objects, missing fields) surface here as raw f64s;
/// non-numeric or malformed entries become NaN/∞ and are dropped by
/// [`sanitize`].
#[derive(Debug, Clone, Copy)]
pub struct RawCoord {
    pub x: f64,
    pub y: f64,
    pub interval: f64,
}

/// Validate a coordinates payload received over IPC in the main process: only
/// plain in-range integers may ever be interpolated into a PowerShell script.
/// Malformed entries (any non-finite field — the f64 face of JS non-numeric
/// or malformed values) are dropped, surviving values are truncated and
/// clamped into the ranges the generated script can handle.
///
/// Port note: the JS non-array-payload case (`null`, `"abc"`, … → []) lives
/// in the JSON-decoding layer above this function; a `&[RawCoord]` is always
/// an array, so an empty slice simply yields an empty Vec.
pub fn sanitize(raw: &[RawCoord]) -> Vec<Coord> {
    raw.iter()
        .map(|c| (c.x.trunc(), c.y.trunc(), c.interval.trunc()))
        // JS filtered on Number.isFinite after trunc; trunc preserves NaN/∞
        // and keeps finite values finite, so the check is equivalent.
        .filter(|(x, y, interval)| x.is_finite() && y.is_finite() && interval.is_finite())
        .map(|(x, y, interval)| Coord {
            x: clamp_to_i32(x, i32::MIN as f64),
            y: clamp_to_i32(y, i32::MIN as f64),
            // floor at MIN_INTERVAL, not 0: a stray sub-minimum interval must
            // not turn the PowerShell move loop into a zero-sleep busy loop
            interval: clamp_to_i32(interval, MIN_INTERVAL as f64),
        })
        .collect()
}

/// JS `Math.min(Math.max(value, min), INT32_MAX)`: clamp a finite truncated
/// value into i32, the range SetCursorPos/Start-Sleep can take. The bounds
/// are exact f64s, so the `as` cast after clamping is lossless.
fn clamp_to_i32(value: f64, min: f64) -> i32 {
    value.clamp(min, i32::MAX as f64) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coord(x: i32, y: i32, interval: i32) -> Coord {
        Coord { x, y, interval }
    }

    fn raw(x: f64, y: f64, interval: f64) -> RawCoord {
        RawCoord { x, y, interval }
    }

    /// parseInterval parses integers and rejects non-numbers
    ///
    /// Port note: JS `parseInterval(250)` also accepted a number (parseInt
    /// stringifies it); the Rust layer receives the string the UI produced.
    #[test]
    fn parse_interval_parses_integers_and_rejects_non_numbers() {
        assert_eq!(parse_interval("5000"), Some(5000));
        assert_eq!(parse_interval("250"), Some(250));
        assert_eq!(parse_interval("abc"), None);
        assert_eq!(parse_interval(""), None);
        // leading whitespace is skipped, exactly like parseInt
        assert_eq!(parse_interval("  12"), Some(12));
    }

    /// isValidInterval enforces the minimum
    #[test]
    fn is_valid_interval_enforces_the_minimum() {
        assert!(is_valid_interval("5000"));
        assert!(is_valid_interval("10"));
        assert!(!is_valid_interval("9"));
        assert!(!is_valid_interval("abc"));
        assert!(!is_valid_interval(""));
    }

    /// addCoordinate appends and uses the provided interval
    #[test]
    fn add_coordinate_appends_and_uses_the_provided_interval() {
        assert_eq!(
            add_coordinate(&[], 100, 200, "3000"),
            vec![coord(100, 200, 3000)]
        );
    }

    /// addCoordinate falls back to the default interval
    #[test]
    fn add_coordinate_falls_back_to_the_default_interval() {
        assert_eq!(add_coordinate(&[], 1, 2, "")[0].interval, DEFAULT_INTERVAL);
        // matches the old `parseInt() || 5000`: 0 is treated as falsy → default
        // (JS passed the number 0; the Rust layer sees its string form "0")
        assert_eq!(add_coordinate(&[], 1, 2, "0")[0].interval, DEFAULT_INTERVAL);
    }

    /// addCoordinate does not mutate the input array
    ///
    /// Port note: `&[Coord]` is immutable in Rust; freshness is asserted by
    /// checking the original slice is unaffected after the call.
    #[test]
    fn add_coordinate_does_not_mutate_the_input_array() {
        let original = [coord(1, 1, 1000)];
        let next = add_coordinate(&original, 2, 2, "2000");
        assert_eq!(next.len(), 2);
        assert_eq!(original.to_vec(), vec![coord(1, 1, 1000)]);
    }

    /// replaceCoordinate keeps the existing interval
    #[test]
    fn replace_coordinate_keeps_the_existing_interval() {
        let coords = [coord(1, 1, 1000)];
        let next = replace_coordinate(&coords, 0, 9, 9);
        assert_eq!(next, vec![coord(9, 9, 1000)]);
    }

    /// replaceCoordinate ignores out-of-range indexes
    ///
    /// Port note: the JS `-1` case is unrepresentable in usize — only
    /// `index >= len` is covered.
    #[test]
    fn replace_coordinate_ignores_out_of_range_indexes() {
        let coords = [coord(1, 1, 1000)];
        assert_eq!(replace_coordinate(&coords, 5, 9, 9), coords.to_vec());
    }

    /// removeCoordinate removes by index without mutating
    #[test]
    fn remove_coordinate_removes_by_index_without_mutating() {
        let coords = [coord(1, 1, 1000), coord(2, 2, 2000)];
        let next = remove_coordinate(&coords, 0);
        assert_eq!(next, vec![coord(2, 2, 2000)]);
        assert_eq!(coords.len(), 2);
    }

    /// updateInterval applies valid intervals and rejects invalid ones
    #[test]
    fn update_interval_applies_valid_intervals_and_rejects_invalid_ones() {
        let coords = [coord(1, 1, 1000)];
        assert_eq!(update_interval(&coords, 0, "2500")[0].interval, 2500);
        // invalid (< MIN_INTERVAL) → unchanged list returned
        assert_eq!(update_interval(&coords, 0, "5"), coords.to_vec());
        assert_eq!(update_interval(&coords, 0, "abc"), coords.to_vec());
    }

    /// getCoords returns the array or null when empty
    #[test]
    fn to_payload_returns_the_array_or_none_when_empty() {
        assert_eq!(to_payload(&[]), None);
        let coords = [coord(1, 1, 1000)];
        assert_eq!(to_payload(&coords), Some(coords.to_vec()));
    }

    // ── characterization tests: intentionally preserved legacy behavior ──

    /// parseInterval truncates float strings like the old parseInt
    #[test]
    fn parse_interval_truncates_float_strings_like_the_old_parse_int() {
        assert_eq!(parse_interval("10.5"), Some(10));
    }

    /// addCoordinate preserves legacy quirks for exotic numeric strings
    #[test]
    fn add_coordinate_preserves_legacy_quirks_for_exotic_numeric_strings() {
        // `parseInt("1e3") || 5000` → 1: below MIN_INTERVAL but truthy, kept as-is
        assert_eq!(add_coordinate(&[], 1, 2, "1e3")[0].interval, 1);
        // negative values are truthy too — min="10" on the input does not block typing
        assert_eq!(add_coordinate(&[], 1, 2, "-5")[0].interval, -5);
    }

    // ── sanitize: main-process IPC validation ──

    /// sanitizeCoordinates returns [] for non-array payloads
    ///
    /// Port note: a `&[RawCoord]` is always an array — the JS non-array cases
    /// (null, "abc", 5, …) are rejected by the JSON-decoding layer above this
    /// function and surface here as an empty slice.
    #[test]
    fn sanitize_returns_empty_for_non_array_payloads() {
        assert!(sanitize(&[]).is_empty());
    }

    /// sanitizeCoordinates truncates values to plain integers
    ///
    /// Port note: the JS entries carried strings ("10.7", "5000") that
    /// Number() converted; RawCoord receives the already-numeric f64 values.
    #[test]
    fn sanitize_truncates_values_to_plain_integers() {
        let raws = [raw(10.7, 20.2, 5000.0)];
        assert_eq!(sanitize(&raws), vec![coord(10, 20, 5000)]);
    }

    /// sanitizeCoordinates drops non-numeric and malformed entries
    ///
    /// Port note: the JS mixed-type input maps onto f64 fields — `"abc"`/`{}`
    /// /missing field → NaN (non-finite → dropped); JS `null` and `"junk"`
    /// were dropped by the object pre-filter before sanitize ever saw them
    /// and are represented here as all-NaN entries taking the same drop path.
    #[test]
    fn sanitize_drops_non_numeric_and_malformed_entries() {
        let input = [
            raw(f64::NAN, 1.0, 100.0),         // JS { x: "abc", … }
            raw(1.0, f64::NAN, 100.0),         // JS { y: {}, … }
            raw(1.0, 1.0, f64::NAN),           // JS { x: 1, y: 1 } — no interval
            raw(f64::NAN, f64::NAN, f64::NAN), // JS null
            raw(f64::NAN, f64::NAN, f64::NAN), // JS "junk"
            raw(5.0, 6.0, 700.0),              // survives
        ];
        assert_eq!(sanitize(&input), vec![coord(5, 6, 700)]);
    }

    /// sanitizeCoordinates clamps coordinates to the int32 range
    #[test]
    fn sanitize_clamps_coordinates_to_the_int32_range() {
        let sanitized = sanitize(&[raw(1e21, -1e21, 100.0)]);
        assert_eq!(sanitized, vec![coord(2147483647, -2147483648, 100)]);
    }

    /// sanitizeCoordinates clamps the interval to [MIN_INTERVAL, int32 max]
    #[test]
    fn sanitize_clamps_the_interval_to_min_interval_int32_max() {
        // Start-Sleep -Milliseconds binds to Int32 and rejects negatives:
        // out-of-range values would otherwise error on every loop iteration
        // with no sleep at all. The floor is MIN_INTERVAL (not 0) so a stray
        // sub-minimum value (the UI minimum is 10) can never turn the mover
        // into a zero-sleep busy loop.
        assert_eq!(sanitize(&[raw(1.0, 2.0, 1e21)])[0].interval, 2147483647);
        assert_eq!(sanitize(&[raw(1.0, 2.0, -5.0)])[0].interval, MIN_INTERVAL);
        assert_eq!(sanitize(&[raw(1.0, 2.0, 0.0)])[0].interval, MIN_INTERVAL);
    }
}
