// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Throughput of parsing (with the standard transforms), of the writers,
//! and of parsing and writing HTML together (`convert`), in bytes of
//! reStructuredText per second.
//!
//! The input is every `.rst` file of the conformance corpora (about a
//! thousand small documents from docutils' tests), each parsed on its own,
//! and, if the environment variable `RSTX_BENCH_CORPUS` names a directory,
//! its `.rst` and `.txt` files (for example the `Doc/` directory of `CPython`). Each file is
//! a document of its own, as `scripts/bench_docutils.py` times docutils on
//! the same files.
//!
//! ```sh
//! cargo bench -p rstx --bench parse
//! RSTX_BENCH_CORPUS=~/src/cpython/Doc cargo bench -p rstx --bench parse
//! ```

#![allow(missing_docs, clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::hint::black_box;
use std::path::{Path, PathBuf};

use criterion::{Criterion, Throughput, criterion_group, criterion_main};

fn collect(dir: &Path, extensions: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect(&path, extensions, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| extensions.contains(&e))
        {
            out.push(path);
        }
    }
}

/// The documents of a corpus, as UTF-8 text (other files are skipped).
fn load(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .filter_map(|p| String::from_utf8(fs::read(p).ok()?).ok())
        .collect()
}

fn bench_corpus(c: &mut Criterion, name: &str, docs: &[String]) {
    let bytes: usize = docs.iter().map(String::len).sum();
    let opts = rstx::ParseOptions::default();
    let mut group = c.benchmark_group(name);
    group.throughput(Throughput::Bytes(bytes as u64));
    group.sample_size(20);
    group.bench_function("parse", |b| {
        b.iter(|| {
            for doc in docs {
                black_box(rstx::parse(black_box(doc), &opts).unwrap());
            }
        });
    });
    let parsed: Vec<rstx::Document> = docs
        .iter()
        .map(|d| rstx::parse(d, &opts).unwrap())
        .collect();
    let html = rstx::html::HtmlOptions::default();
    group.bench_function("html", |b| {
        b.iter(|| {
            for doc in &parsed {
                black_box(rstx::html::parts(black_box(doc), &html));
            }
        });
    });
    // Parsing and writing HTML, as docutils' publish_parts does (which
    // scripts/bench_docutils.py times as "html").
    group.bench_function("convert", |b| {
        b.iter(|| {
            for doc in docs {
                let parsed = rstx::parse(black_box(doc), &opts).unwrap();
                black_box(rstx::html::parts(&parsed, &html));
            }
        });
    });
    group.bench_function("json", |b| {
        b.iter(|| {
            for doc in &parsed {
                black_box(rstx::json::to_string(black_box(doc)));
            }
        });
    });
    group.finish();
}

fn benches(c: &mut Criterion) {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus");
    let mut paths = Vec::new();
    collect(&corpus, &["rst"], &mut paths);
    bench_corpus(c, "fixtures", &load(&paths));
    if let Some(dir) = std::env::var_os("RSTX_BENCH_CORPUS") {
        let mut paths = Vec::new();
        collect(Path::new(&dir), &["rst", "txt"], &mut paths);
        assert!(
            !paths.is_empty(),
            "no .rst or .txt files in RSTX_BENCH_CORPUS"
        );
        bench_corpus(c, "corpus", &load(&paths));
    }
}

criterion_group!(group, benches);
criterion_main!(group);
