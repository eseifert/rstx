// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `rstx fmt` on files and standard input.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn rstx() -> Command {
    Command::new(env!("CARGO_BIN_EXE_rstx"))
}

/// A new directory of its own for a test.
fn directory(name: &str) -> std::io::Result<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fmt-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[test]
fn checks_and_formats_files() {
    let dir = directory("files").unwrap();
    let (messy, tidy) = (dir.join("messy.rst"), dir.join("tidy.rst"));
    std::fs::write(&messy, "Title\n====\n\nText.  \n\n\n").unwrap();
    std::fs::write(&tidy, "Title\n=====\n\nText.\n").unwrap();

    let check = rstx()
        .arg("fmt")
        .arg("--check")
        .arg(&messy)
        .arg(&tidy)
        .output()
        .unwrap();
    assert_eq!(check.status.code(), Some(1));
    let listed = String::from_utf8(check.stdout).unwrap();
    assert_eq!(listed, format!("{}: would be formatted\n", messy.display()));
    assert_eq!(
        std::fs::read_to_string(&messy).unwrap(),
        "Title\n====\n\nText.  \n\n\n"
    );

    let format = rstx().arg("fmt").arg(&messy).arg(&tidy).output().unwrap();
    assert!(format.status.success());
    assert_eq!(
        std::fs::read_to_string(&messy).unwrap(),
        "Title\n=====\n\nText.\n"
    );
    let again = rstx()
        .arg("fmt")
        .arg("--check")
        .arg(&messy)
        .output()
        .unwrap();
    assert_eq!(again.status.code(), Some(0));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn formats_standard_input() {
    let mut child = rstx()
        .arg("fmt")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"Title\n===========\n\nText.  \n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"Title\n=====\n\nText.\n");
}

#[test]
fn refuses_unknown_options() {
    let output = rstx().args(["fmt", "--bogus"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
}
