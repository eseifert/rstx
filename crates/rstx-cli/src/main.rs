// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `rstx`: command-line front end.
//!
//! Commands: `convert` (HTML, JSON, Markdown, text or pseudo-XML), `tree` (pseudo-XML dump) and
//! `check` (diagnostics only).

use std::io::{self, Read, Write};
use std::process::ExitCode;

const USAGE: &str = "\
Usage: rstx <command> [OPTIONS] [FILE]

Commands:
  convert  Convert the document (to an HTML page by default)
  tree     Print the document tree in docutils' pseudo-XML format
  check    Report diagnostics; exit status 1 if any is a warning or worse

FILE defaults to standard input ('-'). The date directive formats the time
in SOURCE_DATE_EPOCH, or else the current time, in UTC.

Options:
  --dialect NAME   The directives and roles: sphinx (the default; docutils'
                   and a single-document subset of Sphinx's) or docutils
  --default-role NAME
                   The role of interpreted text without one, such as
                   literal or py:obj (Sphinx's default_role)
  --flavor NAME    The HTML of convert: docutils (the default) or sphinx
                   (Sphinx's HTML, for its themes; sections start at h1)
  --root DIR       Let directives such as include read files below DIR
  --to FORMAT      Output format of convert: html (a whole page, with
                   docutils' stylesheets), html-body (the content of the
                   page's <body>), json (the document tree), markdown
                   (GitHub Flavored Markdown), commonmark, myst (MyST
                   Markdown), text (plain text) or pseudoxml
  -h, --help       Show this help
  -V, --version    Show the version
";

/// The output formats of `convert`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Html,
    HtmlBody,
    Json,
    Markdown(rstx::markdown::Flavor),
    PseudoXml,
    Text,
}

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
        Some(cmd @ ("convert" | "tree" | "check")) => {
            let mut root = None;
            let mut dialect = rstx::Dialect::SphinxSubset;
            let mut default_role = None;
            let mut flavor = rstx::html::HtmlFlavor::Docutils;
            let mut path = None;
            let mut format = Format::Html;
            let mut rest = args.iter().skip(1);
            while let Some(arg) = rest.next() {
                match arg.as_str() {
                    "--root" => root = rest.next().map(String::as_str),
                    "--flavor" if cmd == "convert" => {
                        flavor = match rest.next().map(String::as_str) {
                            Some("docutils") => rstx::html::HtmlFlavor::Docutils,
                            Some("sphinx") => rstx::html::HtmlFlavor::Sphinx,
                            other => {
                                let other = other.unwrap_or_default();
                                eprintln!("rstx: unknown flavor '{other}'\n\n{USAGE}");
                                return ExitCode::from(2);
                            }
                        };
                    }
                    "--default-role" => {
                        let Some(name) = rest.next() else {
                            eprintln!("rstx: --default-role needs a role\n\n{USAGE}");
                            return ExitCode::from(2);
                        };
                        default_role = Some(name.clone());
                    }
                    "--dialect" => {
                        dialect = match rest.next().map(String::as_str) {
                            Some("sphinx") => rstx::Dialect::SphinxSubset,
                            Some("docutils") => rstx::Dialect::Docutils,
                            other => {
                                let other = other.unwrap_or_default();
                                eprintln!("rstx: unknown dialect '{other}'\n\n{USAGE}");
                                return ExitCode::from(2);
                            }
                        };
                    }
                    "--to" if cmd == "convert" => {
                        format = match rest.next().map(String::as_str) {
                            Some("html") => Format::Html,
                            Some("html-body") => Format::HtmlBody,
                            Some("json") => Format::Json,
                            Some("markdown") => Format::Markdown(rstx::markdown::Flavor::Gfm),
                            Some("myst") => Format::Markdown(rstx::markdown::Flavor::Myst),
                            Some("commonmark") => {
                                Format::Markdown(rstx::markdown::Flavor::CommonMark)
                            }
                            Some("pseudoxml") => Format::PseudoXml,
                            Some("text") => Format::Text,
                            other => {
                                let other = other.unwrap_or_default();
                                eprintln!("rstx: unknown format '{other}'\n\n{USAGE}");
                                return ExitCode::from(2);
                            }
                        };
                    }
                    _ if path.is_none() => path = Some(arg.as_str()),
                    _ => {
                        eprintln!("rstx: unexpected argument '{arg}'\n\n{USAGE}");
                        return ExitCode::from(2);
                    }
                }
            }
            let path = path.unwrap_or("-");
            let format = match cmd {
                "tree" => Some(Format::PseudoXml),
                "convert" => Some(format),
                _ => None,
            };
            match run(format, path, root, dialect, default_role, flavor) {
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

/// Parses the file at `path` and writes it in `format`, or with no format
/// reports its diagnostics.
fn run(
    format: Option<Format>,
    path: &str,
    root: Option<&str>,
    dialect: rstx::Dialect,
    default_role: Option<String>,
    flavor: rstx::html::HtmlFlavor,
) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let mut input = Vec::new();
    let mut opts = rstx::ParseOptions::default();
    opts.dialect = dialect;
    opts.default_role = default_role;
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
    if let Some(format) = format {
        let mut html = rstx::html::HtmlOptions::default();
        if flavor == rstx::html::HtmlFlavor::Sphinx {
            html.flavor = flavor;
            html.initial_header_level = 1;
        }
        let out = match format {
            Format::Html => rstx::html::to_string(&doc, &html),
            Format::HtmlBody => rstx::html::parts(&doc, &html).html_body,
            Format::Json => {
                let mut json = rstx::json::to_string(&doc);
                json.push('\n');
                json
            }
            Format::Markdown(flavor) => {
                let mut markdown_opts = rstx::markdown::MarkdownOptions::default();
                markdown_opts.flavor = flavor;
                let markdown = rstx::markdown::convert(&doc, &markdown_opts);
                let mut err = io::BufWriter::new(io::stderr().lock());
                for loss in &markdown.losses {
                    let line = doc.line_col(loss.span.start).0;
                    writeln!(
                        err,
                        "{}:{line}: (markdown) {}",
                        opts.source_name, loss.message
                    )?;
                }
                err.flush()?;
                markdown.text
            }
            Format::PseudoXml => rstx::pseudoxml::to_string(&doc),
            Format::Text => rstx::text::to_string(&doc),
        };
        io::stdout().write_all(out.as_bytes())?;
        return Ok(ExitCode::SUCCESS);
    }
    let mut worst = None;
    // Standard error is unbuffered: a write for each diagnostic made
    // reporting many of them take longer than parsing (also above).
    let mut err = io::BufWriter::new(io::stderr().lock());
    for d in doc.diagnostics() {
        let line = d.line.unwrap_or_else(|| doc.line_col(d.span.start).0);
        writeln!(
            err,
            "{}:{line}: ({}/{}) {}",
            d.source.as_deref().unwrap_or(&opts.source_name),
            d.level.as_str(),
            d.level as u8,
            d.message
        )?;
        worst = worst.max(Some(d.level));
    }
    err.flush()?;
    Ok(if worst >= Some(rstx::Level::Warning) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}
