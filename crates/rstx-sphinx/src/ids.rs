// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Sphinx's `make_id` (`util/nodes.py`), the ids of the objects that
//! directives describe.

use std::collections::HashMap;

use rstx_core::__private::sphinx_make_id;
use rstx_core::extension::DirectiveContext;

/// The next number of an id made from it, by prefix (Sphinx's
/// `env.new_serialno`).
#[derive(Default)]
struct Serials(HashMap<String, u32>);

/// Sphinx's `make_id(env, document, prefix, term)`: `PREFIX-TERM` made an
/// id, else `PREFIX-N` with the next number for the prefix, so that no
/// element of the document has it yet.
pub(crate) fn make_id(cx: &mut DirectiveContext<'_>, prefix: &str, term: &str) -> String {
    let mut id = Some(sphinx_make_id(&format!("{prefix}-{term}"))).filter(|id| id != prefix);
    loop {
        if let Some(id) = id.filter(|id| cx.document().element_with_id(id).is_none()) {
            return id;
        }
        let serial = cx.with_data(|serials: &mut Serials| {
            let serial = serials.0.entry(prefix.to_owned()).or_default();
            *serial += 1;
            *serial - 1
        });
        id = Some(format!("{prefix}-{serial}"));
    }
}

/// Sphinx's `make_id(env, document, '', term)`: `term` made an id, else
/// `idN` with the next number.
pub(crate) fn make_plain_id(cx: &mut DirectiveContext<'_>, term: &str) -> String {
    let mut id = Some(sphinx_make_id(term)).filter(|id| !id.is_empty());
    loop {
        if let Some(id) = id.filter(|id| cx.document().element_with_id(id).is_none()) {
            return id;
        }
        let serial = cx.with_data(|serials: &mut Serials| {
            let serial = serials.0.entry(String::new()).or_default();
            *serial += 1;
            *serial - 1
        });
        id = Some(format!("id{serial}"));
    }
}
