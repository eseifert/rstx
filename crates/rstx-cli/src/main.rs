// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `rstx`: command-line front end.
//!
//! Commands: `convert` (HTML, JSON, Markdown, text or pseudo-XML), `tree` (pseudo-XML dump),
//! `check` (diagnostics only) and `fmt` (formatting).

use std::io::{self, Read, Write};
use std::process::ExitCode;

mod fmt;

const USAGE: &str = "\
Usage: rstx <command> [OPTIONS] [FILE]
       rstx fmt [--check] [OPTIONS] [FILE...]

Commands:
  convert  Convert the document (to an HTML page by default)
  tree     Print the document tree in docutils' pseudo-XML format
  check    Report diagnostics; exit status 1 if any is a warning or worse
  fmt      Format the files in place (section adornments as long as their
           titles, no trailing whitespace, one line end at the end), where
           the document stays the same; standard input to standard output

FILE defaults to standard input ('-'). The date directive formats the time
in SOURCE_DATE_EPOCH, or else the current time, in UTC.

Options:
  --check          With fmt: change nothing, list the files that formatting
                   would change, and exit with status 1 if there are any
  --dialect NAME   The directives and roles: sphinx (the default; docutils'
                   and a single-document subset of Sphinx's) or docutils
  --docstring STYLE
                   Read FILE as a Python docstring: auto (Google's and
                   NumPy's conventions, as Sphinx's napoleon converts
                   them), google, numpy or rest
  --default-role NAME
                   The role of interpreted text without one, such as
                   literal or py:obj (Sphinx's default_role)
  --flavor NAME    The HTML of convert: docutils (the default) or sphinx
                   (Sphinx's HTML, for its themes; sections start at h1)
  --profile NAME   What renders the HTML of convert: browser (the default)
                   or qt (Qt's rich text, as in QTextBrowser)
  --math FORMAT    Math in the HTML of convert: latex (the default) or
                   mathml
  --embed-images   Embed the images in the HTML of convert, read below the
                   DIR of --root (their paths relative to the working
                   directory)
  --root DIR       Let directives such as include read files below DIR
  --to FORMAT      Output format of convert: html (a whole page, with
                   docutils' stylesheets), html-body (the content of the
                   page's <body>), json (the document tree), markdown
                   (GitHub Flavored Markdown), commonmark, myst (MyST
                   Markdown), text (plain text), man (a manual page),
                   latex (LaTeX for pdfTeX), xetex (LaTeX for XeTeX and
                   LuaTeX), odt (OpenDocument text, with the images below
                   the DIR of --root), typst, docbook (DocBook 5), xml
                   (docutils' XML) or pseudoxml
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
    Xml,
    Man,
    Latex(rstx::latex::Engine),
    Odt,
    Typst,
    DocBook,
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
            let command = match command(cmd, args.get(1..).unwrap_or_default()) {
                Ok(command) => command,
                Err(code) => return code,
            };
            match run(&command) {
                Ok(code) => code,
                Err(e) => {
                    eprintln!("rstx: {}: {e}", command.input.path);
                    ExitCode::from(2)
                }
            }
        }
        Some("fmt") => fmt::main(args.get(1..).unwrap_or_default()),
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
/// The command `cmd` (`convert`, `tree` or `check`) with its arguments
/// `args`, or the exit code after an error about them.
fn command<'a>(cmd: &str, args: &'a [String]) -> Result<Command<'a>, ExitCode> {
    let mut root = None;
    let mut dialect = rstx::Dialect::SphinxSubset;
    let mut default_role = None;
    let mut docstring = None;
    let mut html = rstx::html::HtmlOptions::default();
    let mut path = None;
    let mut format = Format::Html;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--root" => root = rest.next().map(String::as_str),
            "--embed-images" if cmd == "convert" => html.embed_images = true,
            "--flavor" | "--profile" | "--math" if cmd == "convert" => {
                html_option(arg, rest.next(), &mut html)?;
            }
            "--docstring" => {
                use rstx::docstring::DocstringStyle as S;
                let styles = [
                    ("auto", S::Auto),
                    ("google", S::Google),
                    ("numpy", S::Numpy),
                    ("rest", S::Rest),
                ];
                docstring = Some(choice(rest.next(), "docstring style", &styles)?);
            }
            "--default-role" => {
                let Some(name) = rest.next() else {
                    eprintln!("rstx: --default-role needs a role\n\n{USAGE}");
                    return Err(ExitCode::from(2));
                };
                default_role = Some(name.clone());
            }
            "--dialect" => {
                let dialects = [
                    ("sphinx", rstx::Dialect::SphinxSubset),
                    ("docutils", rstx::Dialect::Docutils),
                ];
                dialect = choice(rest.next(), "dialect", &dialects)?;
            }
            "--to" if cmd == "convert" => {
                format = match rest.next().map(String::as_str) {
                    Some("html") => Format::Html,
                    Some("html-body") => Format::HtmlBody,
                    Some("json") => Format::Json,
                    Some("markdown") => Format::Markdown(rstx::markdown::Flavor::Gfm),
                    Some("myst") => Format::Markdown(rstx::markdown::Flavor::Myst),
                    Some("commonmark") => Format::Markdown(rstx::markdown::Flavor::CommonMark),
                    Some("pseudoxml") => Format::PseudoXml,
                    Some("text") => Format::Text,
                    Some("xml") => Format::Xml,
                    Some("man") => Format::Man,
                    Some("latex") => Format::Latex(rstx::latex::Engine::PdfTex),
                    Some("xetex") => Format::Latex(rstx::latex::Engine::XeTex),
                    Some("odt") => Format::Odt,
                    Some("typst") => Format::Typst,
                    Some("docbook") => Format::DocBook,
                    other => {
                        let other = other.unwrap_or_default();
                        eprintln!("rstx: unknown format '{other}'\n\n{USAGE}");
                        return Err(ExitCode::from(2));
                    }
                };
            }
            _ if path.is_none() => path = Some(arg.as_str()),
            _ => {
                eprintln!("rstx: unexpected argument '{arg}'\n\n{USAGE}");
                return Err(ExitCode::from(2));
            }
        }
    }
    let path = path.unwrap_or("-");
    let format = match cmd {
        "tree" => Some(Format::PseudoXml),
        "convert" => Some(format),
        _ => None,
    };
    Ok(Command {
        format,
        input: Input {
            path,
            root,
            docstring,
        },
        dialect,
        default_role,
        html,
    })
}

/// Sets the HTML option `arg` (`--flavor`, `--profile` or `--math`) to
/// `value` in `html`, or returns the exit code after an error about it.
fn html_option(
    arg: &str,
    value: Option<&String>,
    html: &mut rstx::html::HtmlOptions,
) -> Result<(), ExitCode> {
    use rstx::html::{HtmlFlavor, HtmlProfile, MathOutput};
    match arg {
        "--flavor" => {
            let flavors = [
                ("docutils", HtmlFlavor::Docutils),
                ("sphinx", HtmlFlavor::Sphinx),
            ];
            html.flavor = choice(value, "flavor", &flavors)?;
            // Sphinx's sections start at h1.
            html.initial_header_level = if html.flavor == HtmlFlavor::Sphinx {
                1
            } else {
                2
            };
        }
        "--profile" => {
            let profiles = [
                ("browser", HtmlProfile::Browser),
                ("qt", HtmlProfile::QtRichText),
            ];
            html.profile = choice(value, "profile", &profiles)?;
        }
        _ => {
            let mathml = choice(value, "math format", &[("latex", false), ("mathml", true)])?;
            html.math_output = if mathml {
                MathOutput::MathMl
            } else {
                MathOutput::Latex
            };
        }
    }
    Ok(())
}

/// A command to run.
struct Command<'a> {
    format: Option<Format>,
    input: Input<'a>,
    dialect: rstx::Dialect,
    default_role: Option<String>,
    /// The options of the HTML writer.
    html: rstx::html::HtmlOptions,
}

/// The value of `choices` named by `value`, or the exit code after the
/// error about it.
fn choice<T: Copy>(
    value: Option<&String>,
    what: &str,
    choices: &[(&str, T)],
) -> Result<T, ExitCode> {
    let value = value.map_or("", String::as_str);
    choices
        .iter()
        .find(|(name, _)| *name == value)
        .map(|&(_, choice)| choice)
        .ok_or_else(|| {
            eprintln!("rstx: unknown {what} '{value}'\n\n{USAGE}");
            ExitCode::from(2)
        })
}

/// What to parse: the file, the root of the files it may read, and
/// whether it is a docstring.
struct Input<'a> {
    path: &'a str,
    root: Option<&'a str>,
    docstring: Option<rstx::docstring::DocstringStyle>,
}

/// `doc` in `format`, with the problems of the conversion printed.
fn render(
    doc: &rstx::Document,
    format: Format,
    html: &rstx::html::HtmlOptions,
    files: Option<&dyn rstx::FileResolver>,
    source_name: &str,
    date: Option<i64>,
) -> io::Result<Vec<u8>> {
    let text = match format {
        Format::Html => rstx::html::to_string_with(doc, html, files),
        Format::HtmlBody => rstx::html::parts_with(doc, html, files).html_body,
        Format::Json => {
            let mut json = rstx::json::to_string(doc);
            json.push('\n');
            json
        }
        Format::Markdown(flavor) => {
            let mut markdown_opts = rstx::markdown::MarkdownOptions::default();
            markdown_opts.flavor = flavor;
            let markdown = rstx::markdown::convert(doc, &markdown_opts);
            let mut err = io::BufWriter::new(io::stderr().lock());
            for loss in &markdown.losses {
                let line = doc.line_col(loss.span.start).0;
                writeln!(err, "{}:{line}: (markdown) {}", source_name, loss.message)?;
            }
            err.flush()?;
            markdown.text
        }
        Format::PseudoXml => rstx::pseudoxml::to_string(doc),
        Format::Text => rstx::text::to_string(doc),
        Format::Xml => rstx::xml::to_string(doc, &rstx::xml::XmlOptions::default()),
        Format::Man => {
            let page = rstx::man::convert(doc, &rstx::man::ManOptions::default());
            let mut err = io::BufWriter::new(io::stderr().lock());
            for d in &page.diagnostics {
                let line = d.line.unwrap_or_default();
                writeln!(err, "{}:{line}: (man) {}", source_name, d.message)?;
            }
            err.flush()?;
            page.text
        }
        Format::Odt => {
            let mut odt_opts = rstx::odt::OdtOptions::default();
            odt_opts.date = date;
            let package = rstx::odt::convert_with(doc, &odt_opts, files);
            let mut err = io::BufWriter::new(io::stderr().lock());
            for d in &package.diagnostics {
                let line = d.line.unwrap_or_default();
                writeln!(err, "{}:{line}: (odt) {}", source_name, d.message)?;
            }
            err.flush()?;
            return Ok(package.bytes);
        }
        Format::DocBook => {
            let docbook = rstx::docbook::convert(doc, &rstx::docbook::DocBookOptions::default());
            let mut err = io::BufWriter::new(io::stderr().lock());
            for d in &docbook.diagnostics {
                let line = d.line.unwrap_or_default();
                writeln!(err, "{}:{line}: (docbook) {}", source_name, d.message)?;
            }
            err.flush()?;
            docbook.text
        }
        Format::Typst => {
            let typst = rstx::typst::convert(doc, &rstx::typst::TypstOptions::default());
            let mut err = io::BufWriter::new(io::stderr().lock());
            for d in &typst.diagnostics {
                let line = d.line.unwrap_or_default();
                writeln!(err, "{}:{line}: (typst) {}", source_name, d.message)?;
            }
            err.flush()?;
            typst.text
        }
        Format::Latex(engine) => {
            let parts = rstx::latex::parts(doc, &rstx::latex::LatexOptions::for_engine(engine));
            let mut err = io::BufWriter::new(io::stderr().lock());
            for d in &parts.diagnostics {
                let line = d.line.unwrap_or_default();
                writeln!(err, "{}:{line}: (latex) {}", source_name, d.message)?;
            }
            err.flush()?;
            parts.whole
        }
    };
    Ok(text.into_bytes())
}

fn run(command: &Command<'_>) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let Command {
        format,
        input: ref input_spec,
        dialect,
        ref default_role,
        ref html,
    } = *command;
    let mut input = Vec::new();
    let mut opts = rstx::ParseOptions::default();
    opts.dialect = dialect;
    opts.default_role.clone_from(default_role);
    opts.date = Some(date()?);
    if let Some(Format::Latex(_)) = format {
        // The settings docutils' LaTeX writers change.
        opts.toc_by_writer = true;
        opts.trim_footnote_reference_space = true;
    }
    let Input {
        path,
        root,
        docstring,
    } = *input_spec;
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
    let doc = match docstring {
        Some(style) => {
            let text = String::from_utf8(input).map_err(|e| format!("{path}: {e}"))?;
            let mut options = rstx::docstring::DocstringOptions::default();
            options.style = style;
            rstx::docstring::parse_with(&text, &options, &opts, &host)?
        }
        None => rstx::parse_bytes_with(&input, &opts, &host)?,
    };
    if let Some(format) = format {
        let files = files.as_ref().map(|f| f as &dyn rstx::FileResolver);
        let out = render(&doc, format, html, files, &opts.source_name, opts.date)?;
        io::stdout().write_all(&out)?;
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
