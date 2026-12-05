// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `rstx`: command-line front end.
//!
//! Commands: `tree` (pseudo-XML dump) and `check` (diagnostics only).
//! `convert` (HTML, Markdown, JSON, ...) is not implemented yet.

use std::io::{self, Read, Write};
use std::process::ExitCode;

const USAGE: &str = "\
Usage: rstx <command> [OPTIONS] [FILE]

Commands:
  tree    Print the document tree in docutils' pseudo-XML format
  check   Report diagnostics; exit status 1 if any is a warning or worse

FILE defaults to standard input ('-'). The date directive formats the time
in SOURCE_DATE_EPOCH, or else the current time, in UTC.

Options:
  --root DIR       Let directives such as include read files below DIR
  -h, --help       Show this help
  -V, --version    Show the version
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("-h" | "--help") => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("-V" | "--version") => {
            println!("rstx {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some(cmd @ ("tree" | "check")) => {
            let mut root = None;
            let mut path = None;
            let mut rest = args.iter().skip(1);
            while let Some(arg) = rest.next() {
                match arg.as_str() {
                    "--root" => root = rest.next().map(String::as_str),
                    _ if path.is_none() => path = Some(arg.as_str()),
                    _ => {
                        eprintln!("rstx: unexpected argument '{arg}'\n\n{USAGE}");
                        return ExitCode::from(2);
                    }
                }
            }
            let path = path.unwrap_or("-");
            match run(cmd, path, root) {
                Ok(code) => code,
                Err(e) => {
                    eprintln!("rstx: {path}: {e}");
                    ExitCode::from(2)
                }
            }
        }
        Some(other) => {
            eprintln!("rstx: unknown command '{other}'\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// The time for the `date` directive: `SOURCE_DATE_EPOCH` (for reproducible
/// builds) or the current time.
fn date() -> Result<i64, Box<dyn std::error::Error>> {
    if let Ok(epoch) = std::env::var("SOURCE_DATE_EPOCH") {
        return epoch
            .trim()
            .parse()
            .map_err(|e| format!("SOURCE_DATE_EPOCH: {e}").into());
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    Ok(i64::try_from(now.as_secs())?)
}

fn run(cmd: &str, path: &str, root: Option<&str>) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let mut input = Vec::new();
    let mut opts = rstx::ParseOptions::default();
    opts.date = Some(date()?);
    let files = root
        .map(rstx::fs::DirResolver::new)
        .transpose()
        .map_err(|e| format!("--root: {e}"))?;
    let mut host = rstx::Host::default();
    if let Some(files) = &files {
        host.files = Some(files);
        opts.file_insertion_enabled = true;
    }
    if path == "-" {
        io::stdin().read_to_end(&mut input)?;
    } else {
        input = std::fs::read(path)?;
        path.clone_into(&mut opts.source_name);
    }
    let doc = rstx::parse_bytes_with(&input, &opts, &host)?;
    if cmd == "tree" {
        io::stdout().write_all(rstx::pseudoxml::to_string(&doc).as_bytes())?;
        return Ok(ExitCode::SUCCESS);
    }
    let mut worst = None;
    for d in doc.diagnostics() {
        let line = d.line.unwrap_or_else(|| doc.line_col(d.span.start).0);
        eprintln!(
            "{}:{line}: ({}/{}) {}",
            d.source.as_deref().unwrap_or(&opts.source_name),
            d.level.as_str(),
            d.level as u8,
            d.message
        );
        worst = worst.max(Some(d.level));
    }
    Ok(if worst >= Some(rstx::Level::Warning) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}
