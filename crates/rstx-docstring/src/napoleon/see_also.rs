// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-FileCopyrightText: 2008 Stefan van der Walt, Pauli Virtanen
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! `NumpyDocstring._parse_numpydoc_see_also_section`, which napoleon
//! derived from numpydoc's `_parse_see_also` (BSD-2-Clause).

use super::regex::name_rgx;
use super::types::{py_strip, translate};
use super::{format_admonition, indent};

/// An item of a "See Also" section: its name (`None` where napoleon has
/// `None`), description and role.
type Item = (Option<String>, Vec<String>, Option<String>);

/// `parse_item_name`: ``:role:`name` `` or `name`, `None` for napoleon's
/// `ValueError`.
fn parse_item_name(text: &str) -> Option<(Option<String>, Option<String>)> {
    let m = name_rgx(text)?;
    Some(if m.role.is_none() {
        (m.name2, None)
    } else {
        (m.name, m.role)
    })
}

/// `push_item`: the item `name` with the description `rest` added to
/// `items`, which empties `rest`; `None` for napoleon's `ValueError`.
fn push_item(name: Option<&str>, rest: &mut Vec<String>, items: &mut Vec<Item>) -> Option<()> {
    let Some(name) = name.filter(|n| !n.is_empty()) else {
        return Some(());
    };
    let (name, role) = parse_item_name(name)?;
    items.push((name, std::mem::take(rest), role));
    Some(())
}

/// `translate`: the type aliases applied to an item without a role.
fn translate_item(item: Item, translations: &[(String, String)]) -> Item {
    let (func, description, role) = item;
    if role.is_some() || translations.is_empty() {
        return (func, description, role);
    }
    // napoleon raises `TypeError` on a name of `None`; it stays.
    let Some(func) = func else {
        return (None, description, role);
    };
    let translated = translate(translations, &func).unwrap_or(&func).to_owned();
    match name_rgx(&translated) {
        None => (Some(translated), description, role),
        Some(m) => {
            let new_func = m.name.filter(|n| !n.is_empty()).or(m.name2);
            (new_func, description, m.role)
        }
    }
}

/// The items of the section's `content`, `None` for napoleon's
/// `ValueError`.
fn items(content: &[String]) -> Option<Vec<Item>> {
    let mut items = Vec::new();
    let mut current_func: Option<String> = None;
    let mut rest: Vec<String> = Vec::new();
    for line in content {
        if py_strip(line).is_empty() {
            continue;
        }
        let matched = name_rgx(line)
            .filter(|m| py_strip(line.get(m.end..).unwrap_or_default()).starts_with(':'));
        if let Some(m) = matched {
            push_item(current_func.as_deref(), &mut rest, &mut items)?;
            let (func, tail) = line.split_at_checked(m.end).unwrap_or((line, ""));
            current_func = Some(func.to_owned());
            let description = py_strip(tail.split_once(':').map_or("", |(_, after)| after));
            rest = if description.is_empty() {
                Vec::new()
            } else {
                vec![description.to_owned()]
            };
        } else if !line.starts_with(' ') {
            push_item(current_func.as_deref(), &mut rest, &mut items)?;
            current_func = None;
            if line.contains(',') {
                for func in line.split(',') {
                    if !py_strip(func).is_empty() {
                        push_item(Some(func), &mut Vec::new(), &mut items)?;
                    }
                }
            } else if !py_strip(line).is_empty() {
                current_func = Some(line.clone());
            }
        } else if current_func.is_some() {
            rest.push(py_strip(line).to_owned());
        }
    }
    push_item(current_func.as_deref(), &mut rest, &mut items)?;
    Some(items)
}

/// `_parse_numpydoc_see_also_section`: the functions of a "See Also"
/// section as cross-references in a `seealso` admonition, `None` for
/// napoleon's `ValueError`.
pub(super) fn parse_numpydoc_see_also_section(
    content: &[String],
    translations: &[(String, String)],
) -> Option<Vec<String>> {
    let items = items(content)?;
    if items.is_empty() {
        return Some(Vec::new());
    }
    let mut lines: Vec<String> = Vec::new();
    let mut last_had_desc = true;
    for item in items {
        let (name, desc, role) = translate_item(item, translations);
        let name = name.as_deref().unwrap_or("None");
        let link = match role.filter(|r| !r.is_empty()) {
            Some(role) => format!(":{role}:`{name}`"),
            None => format!(":py:obj:`{name}`"),
        };
        if !desc.is_empty() || last_had_desc {
            lines.push(String::new());
            lines.push(link);
        } else if let Some(last) = lines.last_mut() {
            last.push_str(", ");
            last.push_str(&link);
        }
        if desc.is_empty() {
            last_had_desc = false;
        } else {
            lines.extend(indent(&[desc.join(" ")], 4));
            last_had_desc = true;
        }
    }
    lines.push(String::new());
    Some(format_admonition("seealso", lines))
}
