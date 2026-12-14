// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `rstx fmt`: the formatter of `rstx::formatter` on files.

use std::io::{self, Read, Write};
use std::process::ExitCode;

use rstx::formatter::{FormatError, FormatOptions};

/// What `rstx fmt` was asked to do.
struct Fmt<'a> {
    /// Only report the files that would change.
    check: bool,
    dialect: rstx::Dialect,
    default_role: Option<&'a str>,
    root: Option<&'a str>,
    /// The files; `-` is standard input.
    paths: Vec<&'a str>,
}

/// Runs `rstx fmt` with its arguments `args`.
pub(crate) fn main(args: &[String]) -> ExitCode {
    let fmt = match arguments(args) {
        Ok(fmt) => fmt,
        Err(message) => {
            eprintln!("rstx: {message}\n\n{}", crate::USAGE);
            return ExitCode::from(2);
        }
    };
    let files = match fmt.root.map(rstx::fs::DirResolver::new).transpose() {
        Ok(files) => files,
        Err(e) => {
            eprintln!("rstx: --root: {e}");
            return ExitCode::from(2);
        }
    };
    let mut opts = rstx::ParseOptions::default();
    opts.dialect = fmt.dialect;
    opts.default_role = fmt.default_role.map(str::to_owned);
    let mut parser = rstx::Parser::with_options(opts);
    if let Some(files) = &files {
        parser = parser.files(files);
    }
    let mut status = ExitCode::SUCCESS;
    for &path in &fmt.paths {
        match file(&parser, path, fmt.check) {
            Ok(false) => {}
            // A file that --check would change.
            Ok(true) => status = ExitCode::FAILURE,
            Err(e) => {
                eprintln!("rstx: {path}: {e}");
                return ExitCode::from(2);
            }
        }
    }
    status
}

/// The arguments of `rstx fmt`, or the message about the wrong one.
fn arguments(args: &[String]) -> Result<Fmt<'_>, String> {
    let mut fmt = Fmt {
        check: false,
        dialect: rstx::Dialect::SphinxSubset,
        default_role: None,
        root: None,
        paths: Vec::new(),
    };
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--check" => fmt.check = true,
            "--dialect" => {
                fmt.dialect = match rest.next().map(String::as_str) {
                    Some("sphinx") => rstx::Dialect::SphinxSubset,
                    Some("docutils") => rstx::Dialect::Docutils,
                    other => return Err(format!("unknown dialect {other:?}")),
                };
            }
            "--default-role" => {
                fmt.default_role = Some(rest.next().ok_or("--default-role needs a role")?.as_str());
            }
            "--root" => fmt.root = Some(rest.next().ok_or("--root needs a directory")?.as_str()),
            option if option.starts_with("--") => return Err(format!("unknown option '{option}'")),
            path => fmt.paths.push(path),
        }
    }
    if fmt.paths.is_empty() {
        fmt.paths.push("-");
    }
    Ok(fmt)
}

/// Formats the file at `path` (standard input and output for `-`); with
/// `check`, only reports whether it would change. Returns whether `check`
/// reported a change.
fn file(
    parser: &rstx::Parser<'_>,
    path: &str,
    check: bool,
) -> Result<bool, Box<dyn std::error::Error>> {
    let mut text = String::new();
    if path == "-" {
        io::stdin().read_to_string(&mut text)?;
    } else {
        text = std::fs::read_to_string(path)?;
    }
    let formatted = parser
        .format(&text, &FormatOptions::default())
        .map_err(|e| match e {
            FormatError::Changed => {
                "not formatted: the formatted text would parse to another document (a bug of rstx)"
                    .to_owned()
            }
            other => other.to_string(),
        })?;
    let changed = formatted != text;
    if check {
        if changed {
            println!("{path}: would be formatted");
        }
    } else if path == "-" {
        io::stdout().write_all(formatted.as_bytes())?;
    } else if changed {
        std::fs::write(path, formatted)?;
    }
    Ok(changed && check)
}
