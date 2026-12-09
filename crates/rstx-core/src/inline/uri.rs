// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Standalone hyperlinks: docutils' `uri` pattern (absolute URIs and email
//! addresses) as a hand-written matcher, and its list of URI schemes.
//!
//! The regular expression backtracks to the longest URI that is followed
//! by an end-string context character. Searched at every possible start,
//! that takes quadratic time on hostile input such as `a:a(a:a(...`,
//! because every start scans the same run of URI characters. Here the
//! longest valid end of each run is computed once and cached.

use super::chars::{is_end_suffix, is_start_prefix};

/// The URI schemes docutils recognises in standalone hyperlinks
/// (`docutils.utils.urischemes.schemes`, public domain), sorted.
const SCHEMES: &[&str] = &[
    "about",
    "acap",
    "addbook",
    "afp",
    "afs",
    "aim",
    "callto",
    "castanet",
    "chttp",
    "cid",
    "crid",
    "data",
    "dav",
    "dict",
    "dns",
    "eid",
    "fax",
    "feed",
    "file",
    "finger",
    "freenet",
    "ftp",
    "go",
    "gopher",
    "gsm-sms",
    "h323",
    "h324",
    "hdl",
    "hnews",
    "http",
    "https",
    "hydra",
    "iioploc",
    "ilu",
    "im",
    "imap",
    "info",
    "ior",
    "ipp",
    "irc",
    "iris.beep",
    "iseek",
    "jar",
    "javascript",
    "jdbc",
    "ldap",
    "lifn",
    "livescript",
    "lrq",
    "mailbox",
    "mailserver",
    "mailto",
    "md5",
    "mid",
    "mocha",
    "modem",
    "mtqp",
    "mupdate",
    "news",
    "nfs",
    "nntp",
    "opaquelocktoken",
    "phone",
    "pop",
    "pop3",
    "pres",
    "printer",
    "prospero",
    "rdar",
    "res",
    "rtsp",
    "rvp",
    "rwhois",
    "rx",
    "sdp",
    "service",
    "shttp",
    "sip",
    "sips",
    "smb",
    "snews",
    "snmp",
    "soap.beep",
    "soap.beeps",
    "ssh",
    "t120",
    "tag",
    "tcp",
    "tel",
    "telephone",
    "telnet",
    "tftp",
    "tip",
    "tn3270",
    "tv",
    "urn",
    "uuid",
    "vemmi",
    "videotex",
    "view-source",
    "wais",
    "whodp",
    "whois++",
    "x-man-page",
    "xmlrpc.beep",
    "xmlrpc.beeps",
    "z39.50r",
    "z39.50s",
];

/// Whether `scheme` (any case) is a known URI scheme.
pub(super) fn is_known_scheme(scheme: &str) -> bool {
    SCHEMES
        .binary_search(&scheme.to_lowercase().as_str())
        .is_ok()
}

/// Whether all of `s` matches docutils' `email_pattern`: dot-separated runs
/// of `emailc` characters, `@` (not escaped), a host of `emailc` characters
/// and dots that starts with an `emailc` character, and a final `urilast`
/// character.
pub(super) fn is_email(s: &str) -> bool {
    let emailc = |c: char| c.is_ascii_alphanumeric() || "-_!~*'{|}/#?^`&=+$%\0".contains(c);
    let urilast = |c: char| c.is_ascii_alphanumeric() || "_~*/=+".contains(c);
    let Some((name, host)) = s.split_once('@') else {
        return false;
    };
    let name_ok = name
        .split('.')
        .all(|run| !run.is_empty() && run.chars().all(emailc))
        && !name.ends_with('\0');
    let mut host_chars = host.chars();
    let host_ok = host.chars().count() >= 2
        && host_chars.next().is_some_and(emailc)
        && host.chars().all(|c| c == '.' || emailc(c))
        && host_chars.next_back().is_some_and(urilast);
    name_ok && host_ok
}

/// Whether `s` may contain a standalone hyperlink: a `:` between a
/// character of a scheme and one of a URI, or an `@` followed by a
/// character of an email address. Most text has neither, and checking
/// costs much less than [`UriScanner::search`], which tries a match at the
/// start of every word.
pub(super) fn may_match(s: &[char]) -> bool {
    // Only the colons and at signs are looked at closely.
    s.iter().enumerate().any(|(i, &b)| {
        let neighbours = || Some((*s.get(i.checked_sub(1)?)?, *s.get(i + 1)?));
        match b {
            ':' => neighbours().is_some_and(|(a, c)| {
                (a.is_ascii_alphanumeric() || matches!(a, '.' | '+' | '-')) && is_uric(c)
            }),
            '@' => neighbours().is_some_and(|(_, c)| is_emailc(c)),
            _ => false,
        }
    })
}

/// A standalone hyperlink at `start..end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct UriMatch {
    pub(super) start: usize,
    pub(super) end: usize,
    /// The range of the scheme of an absolute URI; `None` for an email
    /// address.
    pub(super) scheme: Option<(usize, usize)>,
}

/// docutils' `uric`: characters of a URI (NUL: an escaped character).
fn is_uric(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(
            c,
            '-' | '_'
                | '.'
                | '!'
                | '~'
                | '*'
                | '\''
                | '('
                | ')'
                | '['
                | ']'
                | ';'
                | '/'
                | ':'
                | '@'
                | '&'
                | '='
                | '+'
                | '$'
                | ','
                | '%'
                | '\0'
        )
}

/// docutils' `urilast`: characters a URI may end with.
fn is_urilast(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '~' | '*' | '/' | '=' | '+')
}

/// docutils' `emailc`: characters of an email address.
fn is_emailc(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(
            c,
            '-' | '_'
                | '!'
                | '~'
                | '*'
                | '\''
                | '{'
                | '|'
                | '}'
                | '/'
                | '#'
                | '?'
                | '^'
                | '`'
                | '&'
                | '='
                | '+'
                | '$'
                | '%'
                | '\0'
        )
}

/// A cached run: every query starting inside `from..end` has the same run
/// end `end`; `best` is the largest valid match end of the run, if any was
/// found scanning down to (excluding) `scanned`.
#[derive(Debug, Clone, Copy)]
struct Run {
    from: usize,
    end: usize,
    hi: usize,
    best: Option<usize>,
    scanned: usize,
}

/// Searches standalone hyperlinks in segments `lo..hi` of a text.
pub(super) struct UriScanner<'a> {
    s: &'a [char],
    hi: usize,
    uri_run: Option<Run>,
    scheme_run: (usize, usize),
    name_chain: (usize, usize),
    host_run: Option<Run>,
}

impl<'a> UriScanner<'a> {
    pub(super) fn new(s: &'a [char]) -> Self {
        UriScanner {
            s,
            hi: 0,
            uri_run: None,
            scheme_run: (0, 0),
            name_chain: (0, 0),
            host_run: None,
        }
    }

    /// The character at `i`, if it is inside the current segment.
    fn at(&self, i: usize) -> Option<char> {
        if i < self.hi {
            self.s.get(i).copied()
        } else {
            None
        }
    }

    fn holds(&self, i: usize, f: impl Fn(char) -> bool) -> bool {
        self.at(i).is_some_and(f)
    }

    /// `end_string_suffix` at `i`: the end of the segment or an end-string
    /// context character.
    fn end_ok(&self, i: usize) -> bool {
        self.at(i).is_none_or(is_end_suffix)
    }

    /// docutils' `uri_end` for a URI ending at `e`: the last character is a
    /// `urilast`, or any URI character followed by `>`.
    fn uri_end(&self, e: usize) -> bool {
        e > 0
            && (self.holds(e - 1, is_urilast)
                || (self.holds(e - 1, is_uric) && self.at(e) == Some('>')))
    }

    /// Searches the segment `lo..hi` like `patterns.uri.search(text[lo:hi])`.
    pub(super) fn search(&mut self, lo: usize, hi: usize) -> Option<UriMatch> {
        if hi != self.hi {
            self.hi = hi;
            self.uri_run = None;
            self.scheme_run = (0, 0);
            self.name_chain = (0, 0);
            self.host_run = None;
        }
        (lo..hi).find_map(|p| {
            if p > lo && !self.s.get(p - 1).copied().is_some_and(is_start_prefix) {
                return None;
            }
            self.absolute(p).or_else(|| self.email(p))
        })
    }

    /// Matches the segment `lo..hi` at its start, like
    /// `patterns.uri.match(text[lo:hi])`.
    pub(super) fn match_start(&mut self, lo: usize, hi: usize) -> Option<UriMatch> {
        if hi != self.hi {
            self.hi = hi;
            self.uri_run = None;
            self.scheme_run = (0, 0);
            self.name_chain = (0, 0);
            self.host_run = None;
        }
        self.absolute(lo).or_else(|| self.email(lo))
    }

    /// The absolute URI alternative at `p`: a scheme, `:`, the URI.
    fn absolute(&mut self, p: usize) -> Option<UriMatch> {
        if !self.holds(p, |c| c.is_ascii_alphabetic()) {
            return None;
        }
        // Every start inside a run of scheme characters ends with the run.
        let e = if self.scheme_run.0 <= p && p < self.scheme_run.1 {
            self.scheme_run.1
        } else {
            let mut e = p + 1;
            while self.holds(e, |c| c.is_ascii_alphanumeric() || ".+-".contains(c)) {
                e += 1;
            }
            self.scheme_run = (p, e);
            e
        };
        if self.at(e) != Some(':') {
            return None;
        }
        let end = self.uri_body_end(e + 1)?;
        Some(UriMatch {
            start: p,
            end,
            scheme: Some((p, e)),
        })
    }

    /// The end of `(//?)?uric*uri_end(\?uric*uri_end)?(#uric*uri_end)?`
    /// followed by `end_string_suffix`, starting at `q`: the largest valid
    /// end, which the backtracking regular expression finds first.
    fn uri_body_end(&mut self, q: usize) -> Option<usize> {
        let mut run = match self.uri_run {
            Some(run) if run.from <= q && q < run.end => run,
            _ => {
                let mut end = q;
                while self.holds(end, is_uric) {
                    end += 1;
                }
                if end == q {
                    return None;
                }
                Run {
                    from: q,
                    end,
                    hi: self.hi,
                    best: None,
                    scanned: end + 1,
                }
            }
        };
        if run.best.is_none() && run.scanned > q + 1 {
            // Scan down from the end of the run to `q + 1`, continuing
            // where an earlier query stopped.
            for e in (q + 1..run.scanned).rev() {
                let valid = if e == run.end {
                    self.uri_end(e)
                        .then(|| self.query_and_fragment(e))
                        .flatten()
                } else {
                    // Inside the run, no `?` or `#` can follow.
                    (self.uri_end(e) && self.end_ok(e)).then_some(e)
                };
                if valid.is_some() {
                    run.best = valid;
                    break;
                }
            }
            if run.best.is_none() {
                run.scanned = q + 1;
            }
        }
        self.uri_run = Some(run);
        debug_assert_eq!(run.hi, self.hi);
        run.best.filter(|&b| b > q)
    }

    /// The optional query and fragment after a URI part ending at `e`,
    /// then `end_string_suffix`: the end of the match.
    fn query_and_fragment(&self, e: usize) -> Option<usize> {
        if self.at(e) == Some('?') {
            let q = e + 1;
            let mut run_end = q;
            while self.holds(run_end, is_uric) {
                run_end += 1;
            }
            for e2 in (q + 1..=run_end).rev() {
                if self.uri_end(e2)
                    && let Some(end) = self.fragment(e2)
                {
                    return Some(end);
                }
            }
        }
        self.fragment(e)
    }

    /// The optional fragment at `x`, then `end_string_suffix`.
    fn fragment(&self, x: usize) -> Option<usize> {
        if self.at(x) == Some('#') {
            let q = x + 1;
            let mut run_end = q;
            while self.holds(run_end, is_uric) {
                run_end += 1;
            }
            for e in (q + 1..=run_end).rev() {
                if self.uri_end(e) && self.end_ok(e) {
                    return Some(e);
                }
            }
        }
        self.end_ok(x).then_some(x)
    }

    /// docutils' `email_pattern` at `p`, then `end_string_suffix`:
    /// dot-separated runs of `emailc`, an unescaped `@`, a host of `emailc`
    /// and dots starting with `emailc`, and a `uri_end`.
    fn email(&mut self, p: usize) -> Option<UriMatch> {
        if !self.holds(p, is_emailc) {
            return None;
        }
        let at = if self.name_chain.0 <= p && p < self.name_chain.1 {
            self.name_chain.1
        } else {
            let mut end = p;
            loop {
                while self.holds(end, is_emailc) {
                    end += 1;
                }
                if self.at(end) == Some('.') && self.holds(end + 1, is_emailc) {
                    end += 1;
                } else {
                    break;
                }
            }
            self.name_chain = (p, end);
            end
        };
        if self.at(at) != Some('@') || self.at(at - 1) == Some('\0') {
            return None;
        }
        let h0 = at + 1;
        if !self.holds(h0, is_emailc) {
            return None;
        }
        let mut run = match self.host_run {
            Some(run) if run.from <= h0 && h0 < run.end => run,
            _ => {
                let mut end = h0;
                while self.holds(end, |c| c == '.' || is_emailc(c)) {
                    end += 1;
                }
                Run {
                    from: h0,
                    end,
                    hi: self.hi,
                    best: None,
                    scanned: end + 2,
                }
            }
        };
        // The host is `h0..z - 1`, the `uri_end` character is at `z - 1`.
        if run.best.is_none() && run.scanned > h0 + 2 {
            for z in (h0 + 2..run.scanned).rev() {
                if self.uri_end(z) && self.end_ok(z) {
                    run.best = Some(z);
                    break;
                }
            }
            if run.best.is_none() {
                run.scanned = h0 + 2;
            }
        }
        self.host_run = Some(run);
        let end = run.best.filter(|&z| z >= h0 + 2)?;
        Some(UriMatch {
            start: p,
            end,
            scheme: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search(text: &str) -> Option<(String, bool)> {
        let s: Vec<char> = crate::lines::chars(text);
        let m = UriScanner::new(&s).search(0, s.len())?;
        let found: String = s.get(m.start..m.end).unwrap().iter().collect();
        Some((found, m.scheme.is_some()))
    }

    #[test]
    fn uris() {
        let uri = |s: &str| Some((s.to_owned(), true));
        assert_eq!(
            search("see http://example.org/a."),
            uri("http://example.org/a")
        );
        assert_eq!(search("(http://a.b/c?q=1#f)"), uri("http://a.b/c?q=1#f"));
        assert_eq!(search("<http://a.b/c.>"), uri("http://a.b/c."));
        assert_eq!(search("http://a.b/c++"), uri("http://a.b/c++"));
        assert_eq!(search("a:b"), uri("a:b"));
        assert_eq!(search("x http:"), None);
        assert_eq!(search("xhttp://a"), uri("xhttp://a"));
        assert_eq!(search("a(http://b"), uri("http://b"));
    }

    #[test]
    fn emails() {
        let email = |s: &str| Some((s.to_owned(), false));
        assert_eq!(search("mail jdoe@example.com."), email("jdoe@example.com"));
        assert_eq!(search("a.b@c.d"), email("a.b@c.d"));
        assert_eq!(search("a@b"), None);
        assert_eq!(search("a\0@bc"), None);
    }

    #[test]
    fn whole_emails() {
        assert!(is_email("jdoe@example.com"));
        assert!(is_email("a.b@c.d"));
        assert!(is_email("a@b..c"));
        assert!(is_email("a@bc/"));
        assert!(!is_email("a.b@c."));
        assert!(!is_email("a.b@c"));
        assert!(!is_email("a@.bc"));
        assert!(!is_email(".a@bc"));
        assert!(!is_email("a..b@cd"));
        assert!(!is_email("a@b."));
        assert!(!is_email("http://example.com"));
        assert!(!is_email("a@b@c"));
    }

    #[test]
    fn pre_check_passes_every_match() {
        assert!(!may_match(&crate::lines::chars("Note: a @ b, c:")));
        // Every text of up to five of these characters.
        let alphabet = ['a', ':', '@', '.', '/', ' ', '\0', '>'];
        let mut text = Vec::new();
        for len in 1..=5u32 {
            for mut n in 0..alphabet.len().pow(len) {
                text.clear();
                for _ in 0..len {
                    text.push(alphabet[n % alphabet.len()]);
                    n /= alphabet.len();
                }
                if UriScanner::new(&text).search(0, text.len()).is_some() {
                    assert!(may_match(&text), "{text:?}");
                }
            }
        }
    }

    #[test]
    fn schemes() {
        assert!(is_known_scheme("HTTP"));
        assert!(is_known_scheme("mailto"));
        assert!(!is_known_scheme("example"));
    }
}
