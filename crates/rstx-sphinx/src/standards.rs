// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Sphinx's roles for references to standards (`roles.py`): `pep`, `rfc`,
//! `cve` and `cwe`, each with an index entry. They replace docutils' `pep`
//! and `rfc`, and take an anchor (`8#section`) and a title.

use rstx_core::__private::int;
use rstx_core::extension::{Extensions, Role, RoleContext, RoleError};
use rstx_core::{AttrValue, NodeId, NodeKind};

use crate::index::{Serial, entry_repr};
use crate::text::reference_parts;

/// Registers the roles.
pub(crate) fn register(extensions: &mut Extensions) {
    extensions.add_role("pep", Standard::Pep);
    extensions.add_role("rfc", Standard::Rfc);
    extensions.add_role("cve", Standard::Cve);
    extensions.add_role("cwe", Standard::Cwe);
}

/// Sphinx's default `pep_base_url`.
const PEP_BASE_URL: &str = "https://peps.python.org/";
/// Sphinx's default `rfc_base_url`.
const RFC_BASE_URL: &str = "https://datatracker.ietf.org/doc/html/";

/// The standard a role refers to.
#[derive(Debug, Clone, Copy)]
enum Standard {
    Pep,
    Rfc,
    Cve,
    Cwe,
}

impl Standard {
    fn name(self) -> &'static str {
        match self {
            Standard::Pep => "pep",
            Standard::Rfc => "rfc",
            Standard::Cve => "cve",
            Standard::Cwe => "cwe",
        }
    }

    /// The text of the index entry for `target`.
    fn entry(self, target: &str) -> String {
        match self {
            Standard::Pep => format!("Python Enhancement Proposals; PEP {target}"),
            Standard::Rfc => format!("RFC; {}", format_rfc_target(target)),
            Standard::Cve => format!("Common Vulnerabilities and Exposures; CVE {target}"),
            Standard::Cwe => format!("Common Weakness Enumeration; CWE {target}"),
        }
    }

    /// `build_uri`: the URI of `target`, or `None` where Sphinx's `int()`
    /// fails.
    fn uri(self, target: &str) -> Option<String> {
        let (number, anchor) = match target.split_once('#') {
            Some((number, anchor)) => (number, Some(anchor)),
            None => (target, None),
        };
        let uri = match self {
            Standard::Pep => format!("{PEP_BASE_URL}pep-{:04}/", int(number)?),
            Standard::Rfc => format!("{RFC_BASE_URL}rfc{}.html", int(number)?),
            Standard::Cve => format!("https://www.cve.org/CVERecord?id=CVE-{number}"),
            Standard::Cwe => format!(
                "https://cwe.mitre.org/data/definitions/{}.html",
                int(number)?
            ),
        };
        Some(match anchor {
            Some(anchor) => format!("{uri}#{anchor}"),
            None => uri,
        })
    }

    /// The text of the reference without a title.
    fn title(self, title: &str, target: &str) -> String {
        match self {
            Standard::Pep => format!("PEP {title}"),
            Standard::Rfc => format_rfc_target(target),
            Standard::Cve => format!("CVE {title}"),
            Standard::Cwe => format!("CWE {title}"),
        }
    }
}

impl Role for Standard {
    fn run(&self, cx: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
        let id = format!("index-{}", cx.with_data(Serial::next));
        let parts = reference_parts(cx.source_text());
        let entry = (
            "single".to_owned(),
            self.entry(&parts.target),
            id.clone(),
            "",
            None,
        );
        let (Some(index), Some(target)) = (
            cx.new_element(NodeKind::Index),
            cx.new_element(NodeKind::Target),
        ) else {
            return Ok(Vec::new());
        };
        cx.set_attr(index, "entries", AttrValue::List(vec![entry_repr(&entry)]));
        cx.set_attr(target, "ids", AttrValue::List(vec![id]));
        cx.note_explicit_target(target);
        let Some(uri) = self.uri(&parts.target) else {
            let kind = self.name().to_uppercase();
            return Err(RoleError::error(format!(
                "invalid {kind} number {}",
                parts.target
            )));
        };
        let Some(reference) = cx.new_element(NodeKind::Reference) else {
            return Ok(Vec::new());
        };
        cx.set_attr(reference, "internal", AttrValue::Bool(false));
        cx.set_attr(reference, "refuri", AttrValue::Str(uri));
        cx.add_class(reference, self.name());
        let title = if parts.explicit {
            parts.title
        } else {
            self.title(&parts.title, &parts.target)
        };
        if let Some(strong) = cx.append_element(reference, NodeKind::Strong) {
            cx.append_text(strong, &title);
        }
        Ok(vec![index, target, reference])
    }
}

/// `_format_rfc_target`: `RFC 123`, with the known anchors written out
/// (`RFC 123 Section 2.5`).
fn format_rfc_target(target: &str) -> String {
    let (number, anchor) = target.split_once('#').unwrap_or((target, ""));
    if !anchor.is_empty() {
        let (first, remaining) = anchor.split_once('-').unwrap_or((anchor, ""));
        if matches!(first, "appendix" | "page" | "section") {
            let mut title = String::new();
            let mut chars = first.chars();
            if let Some(c) = chars.next() {
                title.extend(c.to_uppercase());
                title.push_str(chars.as_str());
            }
            return if remaining.is_empty() {
                format!("RFC {number} {title}")
            } else {
                format!("RFC {number} {title} {remaining}")
            };
        }
    }
    format!("RFC {target}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc_titles() {
        assert_eq!(format_rfc_target("2822"), "RFC 2822");
        assert_eq!(
            format_rfc_target("2822#section-3.3"),
            "RFC 2822 Section 3.3"
        );
        assert_eq!(format_rfc_target("2822#page"), "RFC 2822 Page");
        assert_eq!(format_rfc_target("2822#other-1"), "RFC 2822#other-1");
    }

    #[test]
    fn uris() {
        assert_eq!(
            Standard::Pep.uri("8").as_deref(),
            Some("https://peps.python.org/pep-0008/")
        );
        assert_eq!(Standard::Pep.uri("x"), None);
        assert_eq!(
            Standard::Cve.uri("CVE-1#x").as_deref(),
            Some("https://www.cve.org/CVERecord?id=CVE-CVE-1#x")
        );
    }
}
