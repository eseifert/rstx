// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils' helpers for math in LaTeX (`docutils.utils.math`), which the
//! HTML and LaTeX writers share.

/// `code.translate(uni2tex_table)`: Unicode symbols become LaTeX.
pub(crate) fn translate_uni2tex(code: &str) -> String {
    let table = crate::html::uni2tex::UNI2TEX;
    let mut out = String::with_capacity(code.len());
    for c in code.chars() {
        match table.binary_search_by_key(&c, |&(k, _)| k) {
            Ok(i) => out.push_str(table.get(i).map_or("", |&(_, tex)| tex)),
            Err(_) => out.push(c),
        }
    }
    out
}

/// docutils' `pick_math_environment(code)`: `align*` if the code has line
/// breaks outside environments, else `equation*`.
pub(crate) fn pick_math_environment(code: &str) -> &'static str {
    // `toplevel_code`: the code without environments.
    let toplevel: Vec<&str> = code
        .split("\\begin{")
        .map(|chunk| chunk.rsplit("\\end{").next().unwrap_or_default())
        .collect();
    if toplevel.join("\\begin{").contains("\\\\") {
        "align*"
    } else {
        "equation*"
    }
}

/// docutils' `wrap_math_code(code, as_block=True)`: displayed math in the
/// environment [`pick_math_environment`] picks.
pub(crate) fn wrap_math_code(code: &str) -> String {
    let env = pick_math_environment(code);
    format!("\\begin{{{env}}}\n{code}\n\\end{{{env}}}")
}
