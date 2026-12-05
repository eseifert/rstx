// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `rstx-lsp`: reStructuredText language server.
//!
//! **Placeholder (M4).** The server will speak LSP over stdio and offer
//! diagnostics, document outline, folding, go-to-definition, references,
//! hover, completion, semantic tokens, rename and formatting.

use std::process::ExitCode;

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("rstx-lsp {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    eprintln!("rstx-lsp: not implemented yet (planned for milestone M4)");
    ExitCode::FAILURE
}
