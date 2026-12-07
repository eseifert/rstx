// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The directives and roles a document can use, by name, for editors that
//! complete or describe them.
//!
//! The names are those the parser accepts with the same options and host:
//! the standard directives and roles under the names of the document's
//! language ([`ParseOptions::language_code`]) and their English names,
//! which docutils accepts in every language, and those the host registers
//! in [`Host::extensions`], which take precedence.
//!
//! ```
//! use rstx_core::{catalog, Host, ParseOptions};
//!
//! let directives = catalog::directives(&ParseOptions::default(), &Host::default());
//! let image = directives.iter().find(|d| d.name == "image").unwrap();
//! assert!(image.options.iter().any(|o| o == "alt"));
//! assert!(catalog::roles(&ParseOptions::default(), &Host::default()).contains(&"emphasis".to_owned()));
//! ```

use std::collections::BTreeMap;

use crate::extension::DirectiveSpec;
use crate::languages::{RstLanguage, get_rst_language};
use crate::{Host, ParseOptions};

/// What a directive takes: docutils' `required_arguments`,
/// `optional_arguments`, `option_spec` and `has_content`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DirectiveInfo {
    /// The name, lowercase, as a document writes it.
    pub name: String,
    /// The number of required arguments.
    pub required_arguments: usize,
    /// The number of optional arguments.
    pub optional_arguments: usize,
    /// The names of the options, in the order the directive declares them.
    pub options: Vec<String>,
    /// Whether the directive also takes options not in `options`.
    pub any_options: bool,
    /// Whether the directive takes content.
    pub content: bool,
}

impl DirectiveInfo {
    /// The directive `name` with `spec`.
    fn from_spec(name: &str, spec: &DirectiveSpec) -> Self {
        DirectiveInfo {
            name: name.to_owned(),
            required_arguments: spec.required,
            optional_arguments: spec.optional,
            options: spec.options.iter().map(|(n, _)| n.clone()).collect(),
            any_options: spec.any_options,
            content: spec.content,
        }
    }
}

/// The language modules whose names the parser accepts: the document's
/// language and English.
fn languages(opts: &ParseOptions) -> Vec<&'static RstLanguage> {
    let (own, _) = get_rst_language(&opts.language_code);
    let mut out: Vec<&RstLanguage> = own.into_iter().collect();
    if let Some(en) = RstLanguage::english()
        && !out.iter().any(|l| std::ptr::eq(*l, en))
    {
        out.push(en);
    }
    out
}

/// The directives a document parsed with `opts` and `host` can use, sorted
/// by name. A directive the host registers replaces a standard one of the
/// same name, as it does in the parser.
pub fn directives(opts: &ParseOptions, host: &Host<'_>) -> Vec<DirectiveInfo> {
    let mut found: BTreeMap<String, DirectiveInfo> = BTreeMap::new();
    let mut standard = |name: &str, canonical: &str| {
        if let Some(mut info) = crate::block::standard_directive(canonical) {
            name.clone_into(&mut info.name);
            found.insert(name.to_owned(), info);
        }
    };
    for language in languages(opts) {
        for &(name, canonical) in language.directives {
            standard(name, canonical);
            // docutils also accepts the canonical name itself.
            standard(canonical, canonical);
        }
    }
    if let Some(extensions) = host.extensions {
        for (name, canonical) in extensions.directive_aliases() {
            standard(name, canonical);
        }
        for (name, directive) in extensions.directives() {
            let info = DirectiveInfo::from_spec(name, &directive.spec());
            found.insert(name.to_owned(), info);
        }
    }
    found.into_values().collect()
}

/// The names of the roles a document parsed with `opts` and `host` can use
/// in interpreted text (`:name:`), sorted. Roles a document defines with
/// the `role` directive are not among them.
pub fn roles(opts: &ParseOptions, host: &Host<'_>) -> Vec<String> {
    let mut found = std::collections::BTreeSet::new();
    for language in languages(opts) {
        for &(name, canonical) in language.roles {
            if crate::inline::is_standard_role(canonical) {
                found.insert(name.to_owned());
                found.insert(canonical.to_owned());
            }
        }
    }
    if let Some(extensions) = host.extensions {
        found.extend(extensions.role_names().map(str::to_owned));
    }
    found.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extension::{
        Directive, DirectiveContext, DirectiveError, Extensions, OptionKind, Role, RoleContext,
        RoleError,
    };
    use crate::tree::NodeId;

    struct Custom;

    impl Role for Custom {
        fn run(&self, _: &mut RoleContext<'_>) -> Result<Vec<NodeId>, RoleError> {
            Ok(Vec::new())
        }
    }

    impl Directive for Custom {
        fn spec(&self) -> DirectiveSpec {
            DirectiveSpec::new()
                .arguments(1, 0)
                .option("flag", OptionKind::Flag)
                .content(true)
        }

        fn run(&self, _: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
            Ok(Vec::new())
        }
    }

    fn find<'a>(directives: &'a [DirectiveInfo], name: &str) -> Option<&'a DirectiveInfo> {
        directives.iter().find(|d| d.name == name)
    }

    #[test]
    fn lists_the_standard_directives() {
        let directives = directives(&ParseOptions::default(), &Host::default());
        let image = find(&directives, "image").unwrap();
        assert_eq!(image.required_arguments, 1);
        assert!(!image.content);
        assert!(image.options.contains(&"target".to_owned()));
        // English aliases of `code`.
        assert!(find(&directives, "code-block").is_some());
        assert!(find(&directives, "sourcecode").is_some());
        let names: Vec<&str> = directives.iter().map(|d| d.name.as_str()).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        assert_eq!(names, sorted);
    }

    #[test]
    fn lists_localised_and_english_names() {
        let opts = ParseOptions {
            language_code: "de".to_owned(),
            ..ParseOptions::default()
        };
        let directives = directives(&opts, &Host::default());
        assert!(find(&directives, "bild").is_some());
        assert!(find(&directives, "image").is_some());
        let roles = roles(&opts, &Host::default());
        assert!(roles.contains(&"betonung".to_owned()));
        assert!(roles.contains(&"emphasis".to_owned()));
    }

    #[test]
    fn host_directives_come_first() {
        let mut extensions = Extensions::new();
        extensions.add_directive("image", Custom);
        extensions.add_directive("custom", Custom);
        extensions.add_directive_alias("rst-class", "class");
        extensions.add_role("kbd", Custom);
        let host = Host {
            extensions: Some(&extensions),
            ..Host::default()
        };
        let directives = directives(&ParseOptions::default(), &host);
        assert_eq!(find(&directives, "image").unwrap().options, ["flag"]);
        assert!(find(&directives, "custom").unwrap().content);
        assert_eq!(
            find(&directives, "rst-class").unwrap().required_arguments,
            1
        );
        assert!(roles(&ParseOptions::default(), &host).contains(&"kbd".to_owned()));
    }

    #[test]
    fn omits_unimplemented_roles() {
        let roles = roles(&ParseOptions::default(), &Host::default());
        assert!(roles.contains(&"pep".to_owned()));
        assert!(!roles.contains(&"index".to_owned()));
        assert!(!roles.contains(&"target".to_owned()));
    }
}
