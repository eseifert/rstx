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
//! host-supplied resolver. So far it has the version directives
//! (`versionadded`, `versionchanged`, `deprecated`, `versionremoved`),
//! `seealso`, `centered`, `code-block` (`sourcecode`), `highlight` and
//! `glossary`, `index`, `only`, `toctree`, `hlist`, `acks`,
//! `tabularcolumns`, `productionlist` and `literalinclude`, the object
//! directives of the standard domain (`option`, `envvar`, `confval`,
//! `program`, `describe`) and of the reStructuredText domain, the
//! object directives of the Python domain (with Sphinx's signatures) and
//! of the C domain,
//! cross-references, and
//! the text roles that do not refer to anything (`abbr`, `kbd`, `samp`,
//! `guilabel`, `menuselection`, `file`, `command`, `manpage`, ...).
//!
//! Directives of other extensions are kept as `generic` elements with
//! their name, argument, options and unparsed content, with an info
//! diagnostic, instead of the error docutils and Sphinx report.
//!
//! By design it never reads `conf.py` or any other project file and has no
//! notion of a multi-document project.

use std::sync::OnceLock;

mod changes;
mod code;
mod difflib;
mod docfields;
mod domains;
mod glossary;
mod ids;
mod index;
mod literalinclude;
mod objects;
mod only;
mod other;
mod patches;
mod productions;
mod py_domain;
mod pycode;
mod pyexpr;
mod pytokens;
mod roles;
mod rst_domain;
mod standards;
mod std_domain;
mod text;
mod toctree;
mod transforms;
mod unknown;
mod xref;

pub use rstx_core::Dialect;
use rstx_core::extension::Extensions;

/// The directives, roles and transforms of the Sphinx subset.
pub fn extensions() -> &'static Extensions {
    static EXTENSIONS: OnceLock<Extensions> = OnceLock::new();
    EXTENSIONS.get_or_init(|| {
        let mut extensions = Extensions::new();
        changes::register(&mut extensions);
        code::register(&mut extensions);
        docfields::register(&mut extensions);
        domains::register(&mut extensions);
        glossary::register(&mut extensions);
        index::register(&mut extensions);
        literalinclude::register(&mut extensions);
        only::register(&mut extensions);
        other::register(&mut extensions);
        patches::register(&mut extensions);
        productions::register(&mut extensions);
        py_domain::register(&mut extensions);
        roles::register(&mut extensions);
        rst_domain::register(&mut extensions);
        standards::register(&mut extensions);
        std_domain::register(&mut extensions);
        toctree::register(&mut extensions);
        transforms::register(&mut extensions);
        unknown::register(&mut extensions);
        xref::register(&mut extensions);
        extensions
    })
}
