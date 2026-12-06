// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! With the `serde` feature, `serde_json` writes a document exactly as the
//! JSON writer does: checked on every fixture of the corpora, with and
//! without the transforms (without, `pending` nodes remain).

#![cfg(feature = "serde")]
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};

fn rst_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rst_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rst") {
            out.push(path);
        }
    }
}

#[test]
fn serde_json_equals_the_json_writer() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus");
    let mut files = Vec::new();
    rst_files(&corpus, &mut files);
    assert!(files.len() > 900, "{} files", files.len());
    for path in files {
        let src = fs::read(&path).unwrap();
        for apply_transforms in [true, false] {
            let mut opts = rstx::ParseOptions::default();
            opts.apply_transforms = apply_transforms;
            let doc = rstx::parse_bytes(&src, &opts).unwrap();
            let json = rstx::json::to_string(&doc);
            let serde = serde_json::to_string(&doc).unwrap();
            assert_eq!(serde, json, "{}", path.display());
        }
    }
}

#[test]
fn diagnostics_and_values_serialize() {
    let doc = rstx::parse("*oops\n", &rstx::ParseOptions::default()).unwrap();
    let diagnostic = serde_json::to_value(&doc.diagnostics()[0]).unwrap();
    assert_eq!(diagnostic["level"], 2);
    assert_eq!(diagnostic["type"], "WARNING");
    assert_eq!(diagnostic["line"], 1);
    assert_eq!(
        serde_json::to_string(&rstx::NodeKind::BulletList).unwrap(),
        "\"bullet_list\""
    );
    assert_eq!(
        serde_json::to_string(&rstx::Span::new(1, 2)).unwrap(),
        "[1,2]"
    );
}
