// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The directives and roles a document can use, by name, for editors that
//! complete or describe them: the standard ones under the names of the
//! document's language and their English names, those of the Sphinx subset
//! if [`ParseOptions::dialect`] asks for it, and the host's own.
//!
//! ```
//! use rstx::{Dialect, Host, ParseOptions};
//!
//! let mut opts = ParseOptions::default();
//! opts.dialect = Dialect::SphinxSubset;
//! let directives = rstx::catalog::directives(&opts, &Host::default());
//! let code = directives.iter().find(|d| d.name == "code-block").unwrap();
//! assert!(code.options.iter().any(|o| o == "linenos"));
//! assert!(rstx::catalog::roles(&opts, &Host::default()).contains(&"ref".to_owned()));
//! ```

use crate::parse::in_dialect;
use rstx_core::{Host, ParseOptions};

pub use rstx_core::catalog::DirectiveInfo;

/// The directives a document parsed with `opts` and `host` can use, sorted
/// by name.
pub fn directives(opts: &ParseOptions, host: &Host<'_>) -> Vec<DirectiveInfo> {
    in_dialect(opts, host, |host| {
        rstx_core::catalog::directives(opts, host)
    })
}

/// The names of the roles a document parsed with `opts` and `host` can use,
/// sorted; roles a document defines with the `role` directive are not among
/// them.
pub fn roles(opts: &ParseOptions, host: &Host<'_>) -> Vec<String> {
    in_dialect(opts, host, |host| rstx_core::catalog::roles(opts, host))
}
