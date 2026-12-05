// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils conformance: every `tests/corpus/docutils/**/NAME.rst` is parsed
//! and rendered as pseudo-XML, and compared byte for byte with `NAME.pxml`,
//! which docutils itself produced (`scripts/gen_expected.py`).
//!
//! Fixtures listed in `EXPECTED_FAILURES` must fail; one that starts passing
//! fails the test too, so the list has to be trimmed as the parser improves.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

fn corpus_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/docutils")
}

fn fixtures(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            fixtures(&path, out);
        } else if path.extension().is_some_and(|e| e == "rst")
            && path.with_extension("pxml").exists()
        {
            out.push(path);
        }
    }
}

fn expected_failures(dir: &Path) -> BTreeSet<String> {
    fs::read_to_string(dir.join("EXPECTED_FAILURES"))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect()
}

#[test]
fn docutils_pseudoxml() {
    let dir = corpus_dir();
    let mut paths = Vec::new();
    fixtures(&dir, &mut paths);
    assert!(!paths.is_empty(), "no fixtures found in {}", dir.display());
    let xfail = expected_failures(&dir);

    let (mut passed, mut problems) = (0, String::new());
    for path in &paths {
        let name = path.strip_prefix(&dir).unwrap().with_extension("");
        let name = name.to_string_lossy().replace('\\', "/");
        let input = fs::read(path).unwrap();
        let expected = String::from_utf8(fs::read(path.with_extension("pxml")).unwrap()).unwrap();
        let actual = rstx::parse_bytes(&input, &rstx::ParseOptions::default()).map_or_else(
            |e| format!("<input error: {e}>\n"),
            |doc| rstx::pseudoxml::to_string(&doc),
        );
        let ok = actual == expected;
        match (ok, xfail.contains(&name)) {
            (true, false) => passed += 1,
            (false, true) => {}
            (true, true) => {
                let _ = writeln!(
                    problems,
                    "{name}: passes now; remove it from EXPECTED_FAILURES"
                );
            }
            (false, false) => {
                let _ = writeln!(
                    problems,
                    "{name}: output differs\n--- expected\n{expected}--- actual\n{actual}"
                );
            }
        }
    }
    eprintln!(
        "docutils conformance: {passed}/{} fixtures pass ({} expected failures)",
        paths.len(),
        xfail.len()
    );
    assert!(problems.is_empty(), "\n{problems}");
}
