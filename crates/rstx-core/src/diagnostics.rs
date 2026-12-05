// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Diagnostics, mirroring docutils system message levels.

use crate::tree::Span;

/// Severity of a diagnostic. The numeric values match docutils' levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Level {
    /// Level 0.
    Debug = 0,
    /// Level 1.
    Info = 1,
    /// Level 2.
    Warning = 2,
    /// Level 3.
    Error = 3,
    /// Level 4.
    Severe = 4,
}

impl Level {
    /// The docutils name of the level, e.g. `"WARNING"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warning => "WARNING",
            Level::Error => "ERROR",
            Level::Severe => "SEVERE",
        }
    }
}

/// One problem found while parsing or transforming a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Severity.
    pub level: Level,
    /// Human-readable message.
    pub message: String,
    /// Where in the source the problem is.
    pub span: Span,
}
