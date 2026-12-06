// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `rstx-lsp`: the reStructuredText language server, over stdio.

use std::process::ExitCode;

const USAGE: &str = "\
Usage: rstx-lsp [--stdio]

A reStructuredText language server: it speaks the Language Server Protocol
over standard input and output. Configure your editor to start it for
.rst files.

Options:
  --stdio          Use standard input and output (the default)
  -h, --help       Show this help
  -V, --version    Show the version
";

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        None | Some("--stdio") => {}
        Some("-h" | "--help") => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Some("-V" | "--version") => {
            println!("rstx-lsp {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Some(other) => {
            eprintln!("rstx-lsp: unknown argument '{other}'\n\n{USAGE}");
            return ExitCode::from(2);
        }
    }
    let (connection, threads) = lsp_server::Connection::stdio();
    let result = rstx_lsp::run(&connection);
    drop(connection);
    if let Err(e) = result
        .map_err(|e| e.to_string())
        .and_then(|()| threads.join().map_err(|e| e.to_string()))
    {
        eprintln!("rstx-lsp: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
