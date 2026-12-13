// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Single-document Sphinx subset for [rstx](https://crates.io/crates/rstx).
//!
//! This crate is an implementation detail of the `rstx` crate, released with
//! it in lockstep: its API may change in any release. Depend on `rstx`,
//! which uses it.
//!
//! The directives, roles and transforms of the subset, as an
//! [`Extensions`] registry: the `rstx` crate parses with it when
//! [`rstx_core::Dialect::SphinxSubset`] is chosen. It makes the same
//! document tree as Sphinx 9.2 for a project of one document:
//!
//! - directives: the version directives (`versionadded`, `versionchanged`,
//!   `deprecated`, `versionremoved`), `seealso`, `centered`, `code-block`
//!   (`sourcecode`), `highlight`, `literalinclude` (with `pyobject` and
//!   `diff`), `glossary`, `index`, `only` (with the `tags` option),
//!   `toctree` (other documents through the host's resolver), `hlist`,
//!   `acks`, `tabularcolumns`, `productionlist`, `sectionauthor`,
//!   `moduleauthor`, `codeauthor`, `rst-class` (`cssclass`), and Sphinx's
//!   versions of `math` (numbered equations), `rubric`, `code` and
//!   `figure`;
//! - object descriptions: the standard domain's (`option`, `envvar`,
//!   `confval`, `program`, `describe`), the reStructuredText domain's, the
//!   Python domain's (with Sphinx's signatures and doc fields, `module` and
//!   `currentmodule`) and the C domain's (signatures kept as text, with
//!   namespaces);
//! - roles: cross-references (`ref`, `doc`, `numref`, `term`, `any`,
//!   `option`, `envvar`, `eq`, the domains' roles, ...), resolved within the
//!   document or through the host's resolver; `pep`, `rfc`, `cve`, `cwe`,
//!   `download`, `index`; and the text roles that do not refer to anything
//!   (`abbr`, `kbd`, `samp`, `guilabel`, `menuselection`, `file`,
//!   `command`, `manpage`, ...);
//! - transforms: Sphinx's default substitutions (`|version|`, `|release|`,
//!   `|today|`), languages and ids of code blocks, ids of figures and
//!   tables with captions, and the removal of system messages from the
//!   tree;
//! - the `rstx-docstring` directive, which `rstx::docstring` puts Python
//!   docstrings in, with the Python domain's doc fields.
//!
//! Directives of other extensions are kept as `generic` elements with
//! their name, argument, options and unparsed content, and roles as
//! `inline` elements with their name, with an info diagnostic, instead of
//! the error docutils and Sphinx report.
//!
//! By design it never reads `conf.py` or any other project file and has no
//! notion of a multi-document project.

use std::sync::OnceLock;

mod changes;
mod code;
mod cpp_domain;
mod difflib;
mod docfields;
mod domains;
mod glossary;
mod ids;
mod index;
mod js_domain;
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
        cpp_domain::register(&mut extensions);
        docfields::register(&mut extensions);
        domains::register(&mut extensions);
        glossary::register(&mut extensions);
        index::register(&mut extensions);
        js_domain::register(&mut extensions);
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
