// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2011, 2017 Günter Milde
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! The punctuation classes of docutils' inline markup recognition rules
//! (`docutils.utils.punctuation_chars`, BSD-2-Clause): characters that
//! may come before a start-string or after an end-string, and the pairs of
//! opening and closing characters that make a start-string "quoted".

#![allow(clippy::unreadable_literal)]

/// Opening punctuation (the regular expression class; without the backslash).
const OPENERS: &[(u32, u32)] = &[
    (0x22, 0x22),
    (0x27, 0x28),
    (0x3c, 0x3c),
    (0x5b, 0x5b),
    (0x7b, 0x7b),
    (0xab, 0xab),
    (0xbb, 0xbb),
    (0xf3a, 0xf3a),
    (0xf3c, 0xf3c),
    (0x169b, 0x169b),
    (0x2018, 0x201f),
    (0x2039, 0x203a),
    (0x2045, 0x2045),
    (0x207d, 0x207d),
    (0x208d, 0x208d),
    (0x2329, 0x2329),
    (0x2768, 0x2768),
    (0x276a, 0x276a),
    (0x276c, 0x276c),
    (0x276e, 0x276e),
    (0x2770, 0x2770),
    (0x2772, 0x2772),
    (0x2774, 0x2774),
    (0x27c5, 0x27c5),
    (0x27e6, 0x27e6),
    (0x27e8, 0x27e8),
    (0x27ea, 0x27ea),
    (0x27ec, 0x27ec),
    (0x27ee, 0x27ee),
    (0x2983, 0x2983),
    (0x2985, 0x2985),
    (0x2987, 0x2987),
    (0x2989, 0x2989),
    (0x298b, 0x298b),
    (0x298d, 0x298d),
    (0x298f, 0x298f),
    (0x2991, 0x2991),
    (0x2993, 0x2993),
    (0x2995, 0x2995),
    (0x2997, 0x2997),
    (0x29d8, 0x29d8),
    (0x29da, 0x29da),
    (0x29fc, 0x29fc),
    (0x2e02, 0x2e05),
    (0x2e09, 0x2e0a),
    (0x2e0c, 0x2e0d),
    (0x2e1c, 0x2e1d),
    (0x2e20, 0x2e22),
    (0x2e24, 0x2e24),
    (0x2e26, 0x2e26),
    (0x2e28, 0x2e28),
    (0x3008, 0x3008),
    (0x300a, 0x300a),
    (0x300c, 0x300c),
    (0x300e, 0x300e),
    (0x3010, 0x3010),
    (0x3014, 0x3014),
    (0x3016, 0x3016),
    (0x3018, 0x3018),
    (0x301a, 0x301a),
    (0x301d, 0x301d),
    (0xfd3e, 0xfd3e),
    (0xfe17, 0xfe17),
    (0xfe35, 0xfe35),
    (0xfe37, 0xfe37),
    (0xfe39, 0xfe39),
    (0xfe3b, 0xfe3b),
    (0xfe3d, 0xfe3d),
    (0xfe3f, 0xfe3f),
    (0xfe41, 0xfe41),
    (0xfe43, 0xfe43),
    (0xfe47, 0xfe47),
    (0xfe59, 0xfe59),
    (0xfe5b, 0xfe5b),
    (0xfe5d, 0xfe5d),
    (0xff08, 0xff08),
    (0xff3b, 0xff3b),
    (0xff5b, 0xff5b),
    (0xff5f, 0xff5f),
    (0xff62, 0xff62),
];

/// Closing punctuation (the regular expression class; without the backslash).
const CLOSERS: &[(u32, u32)] = &[
    (0x22, 0x22),
    (0x27, 0x27),
    (0x29, 0x29),
    (0x3e, 0x3e),
    (0x5d, 0x5d),
    (0x7d, 0x7d),
    (0xab, 0xab),
    (0xbb, 0xbb),
    (0xf3b, 0xf3b),
    (0xf3d, 0xf3d),
    (0x169c, 0x169c),
    (0x2018, 0x201f),
    (0x2039, 0x203a),
    (0x2046, 0x2046),
    (0x207e, 0x207e),
    (0x208e, 0x208e),
    (0x232a, 0x232a),
    (0x2769, 0x2769),
    (0x276b, 0x276b),
    (0x276d, 0x276d),
    (0x276f, 0x276f),
    (0x2771, 0x2771),
    (0x2773, 0x2773),
    (0x2775, 0x2775),
    (0x27c6, 0x27c6),
    (0x27e7, 0x27e7),
    (0x27e9, 0x27e9),
    (0x27eb, 0x27eb),
    (0x27ed, 0x27ed),
    (0x27ef, 0x27ef),
    (0x2984, 0x2984),
    (0x2986, 0x2986),
    (0x2988, 0x2988),
    (0x298a, 0x298a),
    (0x298c, 0x298c),
    (0x298e, 0x298e),
    (0x2990, 0x2990),
    (0x2992, 0x2992),
    (0x2994, 0x2994),
    (0x2996, 0x2996),
    (0x2998, 0x2998),
    (0x29d9, 0x29d9),
    (0x29db, 0x29db),
    (0x29fd, 0x29fd),
    (0x2e02, 0x2e05),
    (0x2e09, 0x2e0a),
    (0x2e0c, 0x2e0d),
    (0x2e1c, 0x2e1d),
    (0x2e20, 0x2e21),
    (0x2e23, 0x2e23),
    (0x2e25, 0x2e25),
    (0x2e27, 0x2e27),
    (0x2e29, 0x2e29),
    (0x3009, 0x3009),
    (0x300b, 0x300b),
    (0x300d, 0x300d),
    (0x300f, 0x300f),
    (0x3011, 0x3011),
    (0x3015, 0x3015),
    (0x3017, 0x3017),
    (0x3019, 0x3019),
    (0x301b, 0x301b),
    (0x301e, 0x301f),
    (0xfd3f, 0xfd3f),
    (0xfe18, 0xfe18),
    (0xfe36, 0xfe36),
    (0xfe38, 0xfe38),
    (0xfe3a, 0xfe3a),
    (0xfe3c, 0xfe3c),
    (0xfe3e, 0xfe3e),
    (0xfe40, 0xfe40),
    (0xfe42, 0xfe42),
    (0xfe44, 0xfe44),
    (0xfe48, 0xfe48),
    (0xfe5a, 0xfe5a),
    (0xfe5c, 0xfe5c),
    (0xfe5e, 0xfe5e),
    (0xff09, 0xff09),
    (0xff3d, 0xff3d),
    (0xff5d, 0xff5d),
    (0xff60, 0xff60),
    (0xff63, 0xff63),
];

/// Delimiters, which may come before a start-string or after an end-string.
const DELIMITERS: &[(u32, u32)] = &[
    (0x2d, 0x2d),
    (0x2f, 0x2f),
    (0x3a, 0x3a),
    (0xa1, 0xa1),
    (0xb7, 0xb7),
    (0xbf, 0xbf),
    (0x37e, 0x37e),
    (0x387, 0x387),
    (0x55a, 0x55f),
    (0x589, 0x58a),
    (0x5be, 0x5be),
    (0x5c0, 0x5c0),
    (0x5c3, 0x5c3),
    (0x5c6, 0x5c6),
    (0x5f3, 0x5f4),
    (0x609, 0x60a),
    (0x60c, 0x60d),
    (0x61b, 0x61b),
    (0x61e, 0x61f),
    (0x66a, 0x66d),
    (0x6d4, 0x6d4),
    (0x700, 0x70d),
    (0x7f7, 0x7f9),
    (0x830, 0x83e),
    (0x964, 0x965),
    (0x970, 0x970),
    (0xdf4, 0xdf4),
    (0xe4f, 0xe4f),
    (0xe5a, 0xe5b),
    (0xf04, 0xf12),
    (0xf85, 0xf85),
    (0xfd0, 0xfd4),
    (0x104a, 0x104f),
    (0x10fb, 0x10fb),
    (0x1361, 0x1368),
    (0x1400, 0x1400),
    (0x166d, 0x166e),
    (0x16eb, 0x16ed),
    (0x1735, 0x1736),
    (0x17d4, 0x17d6),
    (0x17d8, 0x17da),
    (0x1800, 0x180a),
    (0x1944, 0x1945),
    (0x19de, 0x19df),
    (0x1a1e, 0x1a1f),
    (0x1aa0, 0x1aa6),
    (0x1aa8, 0x1aad),
    (0x1b5a, 0x1b60),
    (0x1c3b, 0x1c3f),
    (0x1c7e, 0x1c7f),
    (0x1cd3, 0x1cd3),
    (0x2010, 0x2017),
    (0x2020, 0x2027),
    (0x2030, 0x2038),
    (0x203b, 0x203e),
    (0x2041, 0x2043),
    (0x2047, 0x2051),
    (0x2053, 0x2053),
    (0x2055, 0x205e),
    (0x2cf9, 0x2cfc),
    (0x2cfe, 0x2cff),
    (0x2e00, 0x2e01),
    (0x2e06, 0x2e08),
    (0x2e0b, 0x2e0b),
    (0x2e0e, 0x2e1b),
    (0x2e1e, 0x2e1f),
    (0x2e2a, 0x2e2e),
    (0x2e30, 0x2e31),
    (0x3001, 0x3003),
    (0x301c, 0x301c),
    (0x3030, 0x3030),
    (0x303d, 0x303d),
    (0x30a0, 0x30a0),
    (0x30fb, 0x30fb),
    (0xa4fe, 0xa4ff),
    (0xa60d, 0xa60f),
    (0xa673, 0xa673),
    (0xa67e, 0xa67e),
    (0xa6f2, 0xa6f7),
    (0xa874, 0xa877),
    (0xa8ce, 0xa8cf),
    (0xa8f8, 0xa8fa),
    (0xa92e, 0xa92f),
    (0xa95f, 0xa95f),
    (0xa9c1, 0xa9cd),
    (0xa9de, 0xa9df),
    (0xaa5c, 0xaa5f),
    (0xaade, 0xaadf),
    (0xabeb, 0xabeb),
    (0xfe10, 0xfe16),
    (0xfe19, 0xfe19),
    (0xfe30, 0xfe32),
    (0xfe45, 0xfe46),
    (0xfe49, 0xfe4c),
    (0xfe50, 0xfe52),
    (0xfe54, 0xfe58),
    (0xfe5f, 0xfe61),
    (0xfe63, 0xfe63),
    (0xfe68, 0xfe68),
    (0xfe6a, 0xfe6b),
    (0xff01, 0xff03),
    (0xff05, 0xff07),
    (0xff0a, 0xff0a),
    (0xff0c, 0xff0f),
    (0xff1a, 0xff1b),
    (0xff1f, 0xff20),
    (0xff3c, 0xff3c),
    (0xff61, 0xff61),
    (0xff64, 0xff65),
    (0x10100, 0x10101),
    (0x1039f, 0x1039f),
    (0x103d0, 0x103d0),
    (0x10857, 0x10857),
    (0x1091f, 0x1091f),
    (0x1093f, 0x1093f),
    (0x10a50, 0x10a58),
    (0x10a7f, 0x10a7f),
    (0x10b39, 0x10b3f),
    (0x110bb, 0x110bc),
    (0x110be, 0x110c1),
    (0x12470, 0x12473),
];

/// Punctuation that may follow an end-string.
const CLOSING_DELIMITERS: &[(u32, u32)] = &[
    (0x21, 0x21),
    (0x2c, 0x2c),
    (0x2e, 0x2e),
    (0x3b, 0x3b),
    (0x3f, 0x3f),
    (0x5c, 0x5c),
];

/// docutils' `openers` string, in order; `match_chars` pairs it index by
/// index with [`CLOSERS_STR`] (here the backslash is included).
const OPENERS_STR: &str = concat!(
    "\"'(<\\[{\u{f3a}\u{f3c}\u{169b}\u{2045}\u{207d}",
    "\u{208d}\u{2329}\u{2768}\u{276a}\u{276c}\u{276e}\u{2770}\u{2772}\u{2774}\u{27c5}\u{27e6}\u{27e8}",
    "\u{27ea}\u{27ec}\u{27ee}\u{2983}\u{2985}\u{2987}\u{2989}\u{298b}\u{298d}\u{298f}\u{2991}\u{2993}",
    "\u{2995}\u{2997}\u{29d8}\u{29da}\u{29fc}\u{2e22}\u{2e24}\u{2e26}\u{2e28}\u{3008}\u{300a}\u{300c}",
    "\u{300e}\u{3010}\u{3014}\u{3016}\u{3018}\u{301a}\u{301d}\u{301d}\u{fd3e}\u{fe17}\u{fe35}\u{fe37}",
    "\u{fe39}\u{fe3b}\u{fe3d}\u{fe3f}\u{fe41}\u{fe43}\u{fe47}\u{fe59}\u{fe5b}\u{fe5d}\u{ff08}\u{ff3b}",
    "\u{ff5b}\u{ff5f}\u{ff62}\u{ab}\u{2018}\u{201c}\u{2039}\u{2e02}\u{2e04}\u{2e09}\u{2e0c}\u{2e1c}",
    "\u{2e20}\u{201a}\u{201e}\u{bb}\u{2019}\u{201d}\u{203a}\u{2e03}\u{2e05}\u{2e0a}\u{2e0d}\u{2e1d}",
    "\u{2e21}\u{201b}\u{201f}",
);

/// docutils' `closers` string, in the order of [`OPENERS_STR`].
const CLOSERS_STR: &str = concat!(
    "\"')>\\]}\u{f3b}\u{f3d}\u{169c}\u{2046}\u{207e}",
    "\u{208e}\u{232a}\u{2769}\u{276b}\u{276d}\u{276f}\u{2771}\u{2773}\u{2775}\u{27c6}\u{27e7}\u{27e9}",
    "\u{27eb}\u{27ed}\u{27ef}\u{2984}\u{2986}\u{2988}\u{298a}\u{298c}\u{298e}\u{2990}\u{2992}\u{2994}",
    "\u{2996}\u{2998}\u{29d9}\u{29db}\u{29fd}\u{2e23}\u{2e25}\u{2e27}\u{2e29}\u{3009}\u{300b}\u{300d}",
    "\u{300f}\u{3011}\u{3015}\u{3017}\u{3019}\u{301b}\u{301e}\u{301f}\u{fd3f}\u{fe18}\u{fe36}\u{fe38}",
    "\u{fe3a}\u{fe3c}\u{fe3e}\u{fe40}\u{fe42}\u{fe44}\u{fe48}\u{fe5a}\u{fe5c}\u{fe5e}\u{ff09}\u{ff3d}",
    "\u{ff5d}\u{ff60}\u{ff63}\u{bb}\u{2019}\u{201d}\u{203a}\u{2e03}\u{2e05}\u{2e0a}\u{2e0d}\u{2e1d}",
    "\u{2e21}\u{201b}\u{201f}\u{ab}\u{2018}\u{201c}\u{2039}\u{2e02}\u{2e04}\u{2e09}\u{2e0c}\u{2e1c}",
    "\u{2e20}\u{201a}\u{201e}",
);

/// docutils' `quote_pairs`: further closing quotes of some opening quotes.
const QUOTE_PAIRS: &[(char, &str)] = &[
    ('\u{bb}', "\u{bb}"),
    ('\u{2018}', "\u{201a}"),
    ('\u{2019}', "\u{2019}"),
    ('\u{201a}', "\u{2018}\u{2019}"),
    ('\u{201c}', "\u{201e}"),
    ('\u{201e}', "\u{201c}\u{201d}"),
    ('\u{201d}', "\u{201d}"),
    ('\u{203a}', "\u{203a}"),
];

fn in_ranges(c: char, ranges: &[(u32, u32)]) -> bool {
    let c = u32::from(c);
    let i = ranges.partition_point(|&(_, hi)| hi < c);
    ranges.get(i).is_some_and(|&(lo, _)| lo <= c)
}

/// `in_ranges` for compile-time tables.
// Indexes are below the lengths, and the tables are computed at compile
// time, where a panic would fail the build.
#[allow(clippy::indexing_slicing)]
const fn const_in_ranges(c: u32, ranges: &[(u32, u32)]) -> bool {
    let mut i = 0;
    while i < ranges.len() {
        let (lo, hi) = ranges[i];
        if lo <= c && c <= hi {
            return true;
        }
        i += 1;
    }
    false
}

/// For each ASCII character, whether it is whitespace or in one of
/// `classes`, and for NUL whether `nul` (lookup tables for the hot
/// predicates below).
#[allow(clippy::indexing_slicing)]
const fn ascii_table(classes: &[&[(u32, u32)]], nul: bool) -> [bool; 128] {
    let mut table = [false; 128];
    let mut c = 0;
    while c < 128 {
        let mut hit = c == 0 && nul;
        if let Some(ch) = char::from_u32(c) {
            hit = hit || crate::lines::py_isspace(ch);
        }
        let mut k = 0;
        while k < classes.len() {
            hit = hit || const_in_ranges(c, classes[k]);
            k += 1;
        }
        table[c as usize] = hit;
        c += 1;
    }
    table
}

static START_PREFIX_ASCII: [bool; 128] = ascii_table(&[OPENERS, DELIMITERS], false);
static END_SUFFIX_ASCII: [bool; 128] =
    ascii_table(&[CLOSING_DELIMITERS, DELIMITERS, CLOSERS], true);

/// Whether `c` may come before an inline markup start-string: whitespace,
/// an opener or a delimiter (docutils' `start_string_prefix`).
pub(super) fn is_start_prefix(c: char) -> bool {
    if let Some(&hit) = START_PREFIX_ASCII.get(c as usize) {
        return hit;
    }
    crate::lines::py_isspace(c) || in_ranges(c, OPENERS) || in_ranges(c, DELIMITERS)
}

/// Whether `c` may come after an inline markup end-string: whitespace, an
/// escape (NUL), a closing delimiter, a delimiter or a closer (docutils'
/// `end_string_suffix`).
pub(super) fn is_end_suffix(c: char) -> bool {
    if let Some(&hit) = END_SUFFIX_ASCII.get(c as usize) {
        return hit;
    }
    c == '\0'
        || crate::lines::py_isspace(c)
        || in_ranges(c, CLOSING_DELIMITERS)
        || in_ranges(c, DELIMITERS)
        || in_ranges(c, CLOSERS)
}

/// docutils' `punctuation_chars.match_chars`: whether `c1` and `c2` are a
/// matching pair of opening and closing characters.
pub(super) fn match_chars(c1: char, c2: char) -> bool {
    // Most characters before a start-string are ASCII, and few of them
    // are openers: they are looked up without scanning the string.
    if c1.is_ascii() {
        return ascii_closer(c1) == Some(c2);
    }
    slow_match_chars(c1, c2)
}

/// The closer of an ASCII opener of [`OPENERS_STR`] (none of which has
/// further closing quotes).
fn ascii_closer(c: char) -> Option<char> {
    Some(match c {
        '"' => '"',
        '\'' => '\'',
        '(' => ')',
        '<' => '>',
        '\\' => '\\',
        '[' => ']',
        '{' => '}',
        _ => return None,
    })
}

/// [`match_chars`] by docutils' lookup in its strings.
fn slow_match_chars(c1: char, c2: char) -> bool {
    let Some(i) = OPENERS_STR.chars().position(|c| c == c1) else {
        return false;
    };
    CLOSERS_STR.chars().nth(i) == Some(c2)
        || QUOTE_PAIRS
            .iter()
            .any(|&(open, closes)| open == c1 && closes.contains(c2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_tables_agree_with_the_ranges() {
        for c in (0u8..128).map(char::from) {
            let space = crate::lines::py_isspace(c);
            let start = space || in_ranges(c, OPENERS) || in_ranges(c, DELIMITERS);
            assert_eq!(is_start_prefix(c), start, "{c:?}");
            let end = c == '\0'
                || space
                || in_ranges(c, CLOSING_DELIMITERS)
                || in_ranges(c, DELIMITERS)
                || in_ranges(c, CLOSERS);
            assert_eq!(is_end_suffix(c), end, "{c:?}");
        }
    }

    #[test]
    fn ascii_openers_match_the_strings() {
        for c1 in (0u8..128).map(char::from) {
            for c2 in (0u8..128).map(char::from).chain(['\u{bb}', '\u{2019}']) {
                assert_eq!(
                    match_chars(c1, c2),
                    slow_match_chars(c1, c2),
                    "{c1:?} {c2:?}"
                );
            }
        }
    }

    #[test]
    fn classes() {
        for c in [' ', '(', '"', '-', '/', ':', '\u{2014}', '\u{ab}'] {
            assert!(is_start_prefix(c), "{c:?}");
        }
        for c in ['a', '\\', '*', ')', '.', '\0'] {
            assert!(!is_start_prefix(c), "{c:?}");
        }
        for c in [' ', '\0', '.', '\\', ')', '-', '\u{bb}'] {
            assert!(is_end_suffix(c), "{c:?}");
        }
        for c in ['a', '*', '(', '_'] {
            assert!(!is_end_suffix(c), "{c:?}");
        }
    }

    #[test]
    fn pairs() {
        assert!(match_chars('(', ')'));
        assert!(match_chars('"', '"'));
        assert!(match_chars('\u{201e}', '\u{201c}'));
        assert!(match_chars('\u{bb}', '\u{bb}'));
        assert!(match_chars('\\', '\\'));
        assert!(!match_chars('(', ']'));
        assert!(!match_chars(')', '('));
    }
}
