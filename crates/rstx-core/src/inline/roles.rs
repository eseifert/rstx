// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Interpreted text roles (docutils' `roles.py`): the lookup of role names
//! and the standard roles.

use crate::hash::HashMap;

use crate::extension::Extensions;
use crate::languages::{Names, RstLanguage, canonical_name};
use crate::tree::NodeKind;

/// A role implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Role {
    /// docutils' `GenericRole`: the text in a node of this kind.
    Generic(NodeKind),
    /// `pep-reference`.
    Pep,
    /// `rfc-reference`.
    Rfc,
    /// `raw`.
    Raw,
    /// `code`.
    Code,
    /// `math`.
    Math,
    /// docutils' `unimplemented_role`.
    Unimplemented,
    /// docutils' `CustomRole`, defined by the `role` directive: a base role
    /// with options.
    Custom(Box<CustomRole>),
    /// A role the host registered, by its lowercase name.
    Host(String),
    /// The host's role for unknown roles.
    HostFallback,
}

/// A role defined by the `role` directive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CustomRole {
    /// The role it is based on (never custom itself).
    pub(crate) base: Role,
    pub(crate) options: RoleOptions,
}

/// The options of a custom role.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RoleOptions {
    /// `class`, which becomes the nodes' `classes`.
    pub(crate) classes: Option<Vec<String>>,
    /// `format` of `raw`-based roles.
    pub(crate) format: Option<String>,
    /// `language` of `code`-based roles.
    pub(crate) language: Option<String>,
    /// The options a host role takes ([`crate::extension::Role::options`]).
    pub(crate) host: Vec<(String, crate::extension::OptionValue)>,
}

impl Role {
    /// The role and the options it is run with.
    pub(crate) fn resolve(&self) -> (&Role, Option<&RoleOptions>) {
        match self {
            Role::Custom(custom) => (&custom.base, Some(&custom.options)),
            role => (role, None),
        }
    }
}

/// The roles of a document: docutils' `roles._roles`, which caches the
/// roles looked up so far and holds the roles defined by the document.
/// docutils keeps it per process; here every document starts afresh.
#[derive(Debug, Default)]
pub(crate) struct Roles {
    local: HashMap<String, Role>,
}

/// The base URL of PEP references (docutils' `pep_base_url` default).
pub(super) const PEP_BASE_URL: &str = "https://peps.python.org/";
/// The base URL of RFC references (docutils' `rfc_base_url` default).
pub(super) const RFC_BASE_URL: &str = "https://tools.ietf.org/html/";

/// docutils' `_role_registry`: the role with canonical name `name`.
pub(crate) fn registered(name: &str) -> Option<Role> {
    Some(match name {
        "abbreviation" => Role::Generic(NodeKind::Abbreviation),
        "acronym" => Role::Generic(NodeKind::Acronym),
        "emphasis" => Role::Generic(NodeKind::Emphasis),
        "literal" => Role::Generic(NodeKind::Literal),
        "strong" => Role::Generic(NodeKind::Strong),
        "subscript" => Role::Generic(NodeKind::Subscript),
        "superscript" => Role::Generic(NodeKind::Superscript),
        "title-reference" => Role::Generic(NodeKind::TitleReference),
        "pep-reference" => Role::Pep,
        "rfc-reference" => Role::Rfc,
        "raw" => Role::Raw,
        "code" => Role::Code,
        "math" => Role::Math,
        "index"
        | "named-reference"
        | "anonymous-reference"
        | "uri-reference"
        | "footnote-reference"
        | "citation-reference"
        | "substitution-reference"
        | "target"
        | "restructuredtext-unimplemented-role" => Role::Unimplemented,
        _ => return None,
    })
}

/// Whether the role with canonical name `name` is a standard role that
/// does something (docutils registers some it has not implemented).
pub(crate) fn is_standard(name: &str) -> bool {
    registered(name).is_some_and(|role| role != Role::Unimplemented)
}

impl Roles {
    /// docutils' `roles.role()`: the role named `name` (empty: the default
    /// role) in `language` and the text of an info message about the
    /// lookup, if any. Roles the host registered in `extensions` come
    /// before the standard ones, untranslated.
    pub(crate) fn lookup(
        &mut self,
        name: &str,
        language: Option<&RstLanguage>,
        extensions: Option<&Extensions>,
    ) -> (Option<Role>, Option<String>) {
        let normname = name.to_lowercase();
        if let Some(role) = self.local.get(&normname) {
            return (Some(role.clone()), None);
        }
        if !name.is_empty() && extensions.is_some_and(|e| e.role(&normname).is_some()) {
            let role = Role::Host(normname.clone());
            self.local.insert(normname, role.clone());
            return (Some(role), None);
        }
        let (canonical, message) = if name.is_empty() {
            ("title-reference".to_owned(), None)
        } else {
            canonical_name(language, Names::Roles, name)
        };
        let role = registered(&canonical).or_else(|| {
            extensions
                .and_then(Extensions::fallback_role)
                .map(|_| Role::HostFallback)
        });
        if let Some(role) = &role {
            // `register_local_role`
            self.local.insert(normname, role.clone());
        }
        (role, message)
    }

    /// docutils' `register_local_role`: defines role `name`.
    pub(crate) fn register(&mut self, name: &str, role: Role) {
        self.local.insert(name.to_lowercase(), role);
    }

    /// Sets the default role (`roles._roles['']`), or restores docutils'
    /// default (`None`).
    pub(crate) fn set_default(&mut self, role: Option<Role>) {
        match role {
            Some(role) => self.local.insert(String::new(), role),
            None => self.local.remove(""),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup() {
        let mut roles = Roles::default();
        let en = RstLanguage::english();
        assert_eq!(
            roles.lookup("Emphasis", en, None),
            (Some(Role::Generic(NodeKind::Emphasis)), None)
        );
        assert_eq!(
            roles.lookup("", en, None),
            (Some(Role::Generic(NodeKind::TitleReference)), None)
        );
        let (role, message) = roles.lookup("restructuredtext-unimplemented-role", en, None);
        assert_eq!(role, Some(Role::Unimplemented));
        assert!(message.is_some());
        // Found once, the role is cached: no message the second time.
        assert_eq!(
            roles.lookup("restructuredtext-unimplemented-role", en, None),
            (Some(Role::Unimplemented), None)
        );
        let (role, message) = roles.lookup("nonexistent", en, None);
        assert_eq!(role, None);
        assert!(message.is_some());
        let de = crate::languages::get_rst_language("de").0;
        assert_eq!(
            roles.lookup("betonung", de, None),
            (Some(Role::Generic(NodeKind::Emphasis)), None)
        );
        let (role, message) = roles.lookup("sub", de, None);
        assert_eq!(role, Some(Role::Generic(NodeKind::Subscript)));
        assert_eq!(
            message.as_deref(),
            Some(
                "No role entry for \"sub\" in module \"docutils.parsers.rst.languages.de\".\n\
                 Using English fallback for role \"sub\"."
            )
        );
    }
}
