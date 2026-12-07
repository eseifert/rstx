// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Single-document Sphinx subset for [rstx](https://crates.io/crates/rstx).
//!
//! The directives, roles and transforms of the subset, as an
//! [`Extensions`] registry: the `rstx` crate parses with it when
//! [`rstx_core::Dialect::SphinxSubset`] is chosen. The subset is meant to
//! cover `code-block`, `highlight`, the version directives, `seealso`,
//! `glossary`, `hlist`, `only`, `toctree` (rendered as a list), domain
//! object directives (signatures kept as text), the common text roles, and
//! cross-reference roles that resolve within the document or through a
//! host-supplied resolver; so far it is empty.
//!
//! By design it never reads `conf.py` or any other project file and has no
//! notion of a multi-document project.

use std::sync::OnceLock;

pub use rstx_core::Dialect;
use rstx_core::extension::Extensions;

/// The directives, roles and transforms of the Sphinx subset.
pub fn extensions() -> &'static Extensions {
    static EXTENSIONS: OnceLock<Extensions> = OnceLock::new();
    EXTENSIONS.get_or_init(Extensions::new)
}
