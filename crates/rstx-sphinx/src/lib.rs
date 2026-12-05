// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Single-document Sphinx subset for [rstx](https://crates.io/crates/rstx).
//!
//! **Placeholder (M5).** This crate will register Sphinx directives and roles
//! with the core registry when [`rstx_core::Dialect::SphinxSubset`] is chosen:
//! `code-block`, `highlight`, the version directives, `seealso`, `glossary`,
//! `hlist`, `only`, `toctree` (rendered as a list), domain object directives
//! (signatures kept as text), the common text roles, and cross-reference
//! roles that resolve within the document or through a host-supplied resolver.
//!
//! By design it never reads `conf.py` or any other project file and has no
//! notion of a multi-document project.

pub use rstx_core::Dialect;
