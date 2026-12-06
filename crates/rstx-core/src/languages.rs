// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! docutils' language modules: the localised labels, bibliographic field
//! names and author separators (`docutils.languages`) and the localised
//! directive and role names (`docutils.parsers.rst.languages`), selected by
//! the `language_code` setting. The tables are in `language_tables.rs`,
//! which `scripts/import_languages.py` generates.

use crate::diagnostics::Level;
use crate::language_tables::{LANGUAGES, RST_LANGUAGES};

/// A docutils language module (`docutils.languages.NAME`).
#[derive(Debug)]
pub(crate) struct Language {
    /// The module's name, such as `de` or `pt_br`.
    pub(crate) name: &'static str,
    /// Label texts by node class name, sorted.
    pub(crate) labels: &'static [(&'static str, &'static str)],
    /// Canonical bibliographic field names by lowercased local name, sorted.
    pub(crate) bibliographic_fields: &'static [(&'static str, &'static str)],
    /// Separators of the authors field, tried in order.
    pub(crate) author_separators: &'static [&'static str],
}

/// A docutils reStructuredText language module
/// (`docutils.parsers.rst.languages.NAME`).
#[derive(Debug)]
pub(crate) struct RstLanguage {
    /// The module's name, such as `de` or `pt_br`.
    pub(crate) name: &'static str,
    /// Canonical directive names by local name, sorted.
    pub(crate) directives: &'static [(&'static str, &'static str)],
    /// Canonical role names by local name, sorted.
    pub(crate) roles: &'static [(&'static str, &'static str)],
}

/// The value for `key` in a table sorted by key.
fn find(table: &'static [(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    let i = table.binary_search_by(|&(k, _)| k.cmp(key)).ok()?;
    table.get(i).map(|&(_, v)| v)
}

/// The English modules, the fallbacks.
fn english() -> Option<&'static Language> {
    LANGUAGES.iter().find(|l| l.name == "en")
}

impl Language {
    /// `labels[key]`. Every module has all of English's labels, but should
    /// one lack it, the English label is used (docutils fails).
    pub(crate) fn label(&self, key: &str) -> &'static str {
        find(self.labels, key)
            .or_else(|| english().and_then(|en| find(en.labels, key)))
            .unwrap_or("")
    }

    /// `bibliographic_fields[name]`: the canonical name of the bibliographic
    /// field with lowercased name `name`.
    pub(crate) fn bibliographic_field(&self, name: &str) -> Option<&'static str> {
        find(self.bibliographic_fields, name)
    }
}

impl RstLanguage {
    /// The module's `__name__`.
    pub(crate) fn module_name(&self) -> String {
        format!("docutils.parsers.rst.languages.{}", self.name)
    }

    /// `directives[name]`: the canonical name of local directive name `name`.
    pub(crate) fn directive(&self, name: &str) -> Option<&'static str> {
        find(self.directives, name)
    }

    /// `roles[name]`: the canonical name of local role name `name`.
    pub(crate) fn role(&self, name: &str) -> Option<&'static str> {
        find(self.roles, name)
    }

    /// The English module, the fallback for directive and role names.
    pub(crate) fn english() -> Option<&'static RstLanguage> {
        RST_LANGUAGES.iter().find(|l| l.name == "en")
    }
}

/// Directives or roles, the names [`canonical_name`] looks up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Names {
    Directives,
    Roles,
}

/// docutils' lookup of a local directive or role name (`directives.directive()`,
/// `roles.role()`): the canonical name for `name` in `language`, then in
/// English, and the text of the info message about the lookup, if any.
/// The name itself is the canonical name if neither has it.
pub(crate) fn canonical_name(
    language: Option<&RstLanguage>,
    names: Names,
    name: &str,
) -> (String, Option<String>) {
    let what = match names {
        Names::Directives => "directive",
        Names::Roles => "role",
    };
    let lookup = |l: &RstLanguage, normname: &str| match names {
        Names::Directives => l.directive(normname),
        Names::Roles => l.role(normname),
    };
    let normname = name.to_lowercase();
    let mut text = Vec::new();
    let canonical = match language {
        None => {
            text.push(format!(
                "Problem retrieving {what} entry from language module None: \
                 'NoneType' object has no attribute '{what}s'."
            ));
            None
        }
        Some(language) => {
            let found = lookup(language, &normname);
            if found.is_none() {
                let module = language.module_name();
                text.push(format!(
                    "No {what} entry for \"{name}\" in module \"{module}\"."
                ));
            }
            found
        }
    };
    let canonical = if let Some(canonical) = canonical {
        canonical.to_owned()
    } else if let Some(canonical) = RstLanguage::english().and_then(|en| lookup(en, &normname)) {
        text.push(format!("Using English fallback for {what} \"{name}\"."));
        canonical.to_owned()
    } else {
        text.push(format!("Trying \"{name}\" as canonical {what} name."));
        normname
    };
    let message = (!text.is_empty()).then(|| text.join("\n"));
    (canonical, message)
}

/// The most subtags of a language tag whose combinations
/// [`normalize_language_tag`] lists; docutils lists them for all, which
/// grows exponentially.
const MAX_SUBTAGS: usize = 8;

/// docutils' `utils.normalize_language_tag`: the combinations of the
/// subtags of BCP 47 tag `tag` to try, most specific first, such as
/// `de-at-1901`, `de-at`, `de-1901`, `de` for `de_AT-1901`.
pub(crate) fn normalize_language_tag(tag: &str) -> Vec<String> {
    let tag = tag.to_lowercase().replace('-', "_");
    // re.sub(r'_([a-zA-Z0-9])_', r'_\1-', tag): a singleton marks the
    // following subtag as non-standard.
    let bytes = tag.as_bytes();
    let mut joined = String::with_capacity(tag.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let next = bytes.get(i + 1).copied();
        if b == b'_'
            && next.is_some_and(|c| c.is_ascii_alphanumeric())
            && bytes.get(i + 2) == Some(&b'_')
        {
            joined.push('_');
            joined.extend(next.map(char::from));
            joined.push('-');
            i += 3;
            continue;
        }
        // Copy the whole character (a multi-byte one is never `_`).
        let len = tag
            .get(i..)
            .and_then(|s| s.chars().next())
            .map_or(1, char::len_utf8);
        joined.push_str(tag.get(i..i + len).unwrap_or_default());
        i += len;
    }
    let mut subtags = joined.split('_');
    let base = subtags.next().unwrap_or_default();
    let subtags: Vec<&str> = subtags.take(MAX_SUBTAGS).collect();
    let mut tags = Vec::new();
    for n in (1..=subtags.len()).rev() {
        // itertools.combinations(subtags, n), in lexicographic index order.
        let mut idx: Vec<usize> = (0..n).collect();
        loop {
            let mut t = base.to_owned();
            for &j in &idx {
                t.push('-');
                t.push_str(subtags.get(j).copied().unwrap_or_default());
            }
            tags.push(t);
            // Advance to the next combination.
            let Some(k) = (0..n)
                .rev()
                .find(|&k| idx.get(k).is_some_and(|&v| v != k + subtags.len() - n))
            else {
                break;
            };
            let start = idx.get(k).map_or(0, |&v| v + 1);
            for (off, slot) in idx.iter_mut().skip(k).enumerate() {
                *slot = start + off;
            }
        }
    }
    tags.push(base.to_owned());
    tags
}

/// A system message of a language lookup: its level and text.
pub(crate) type Message = (Level, String);

/// Tries the tags of `language_code` in `names` (`LanguageImporter.__call__`
/// up to the fallback): the module name found, and the messages about the
/// tags tried before it.
fn import<'a, T>(
    modules: &'a [T],
    name: impl Fn(&T) -> &str,
    package: &str,
    language_code: &str,
    messages: &mut Vec<Message>,
) -> Option<&'a T> {
    for tag in normalize_language_tag(language_code) {
        let tag = tag.replace('-', "_");
        if let Some(module) = modules.iter().find(|m| name(m) == tag) {
            return Some(module);
        }
        // `import_from_packages` tries docutils' package, then the
        // top-level module of that name.
        messages.push((Level::Info, format!("Module \"{package}{tag}\" not found.")));
        messages.push((Level::Info, format!("Module \"{tag}\" not found.")));
    }
    None
}

/// docutils' `languages.get_language(language_code, reporter)`: the
/// language module for `language_code` (English if there is none) and the
/// messages docutils' reporter gets, except the last: `Using <module ...>
/// for language "..."`, an info with the module's file path, which rstx
/// cannot reproduce.
pub(crate) fn get_language(language_code: &str) -> (&'static Language, Vec<Message>) {
    let mut messages = Vec::new();
    let found = import(
        LANGUAGES,
        |l| l.name,
        "docutils.languages.",
        language_code,
        &mut messages,
    );
    if found.is_none() {
        messages.push((
            Level::Warning,
            format!(
                "Language \"{language_code}\" not supported: Docutils-generated text will be in English."
            ),
        ));
    }
    (found.or_else(english).unwrap_or(&EMPTY), messages)
}

/// A module without entries, should the tables lack English.
static EMPTY: Language = Language {
    name: "en",
    labels: &[],
    bibliographic_fields: &[],
    author_separators: &[";", ","],
};

/// docutils' `parsers.rst.languages.get_language(language_code, reporter)`:
/// the reStructuredText language module for `language_code`, if any (there
/// is no fallback), and the messages docutils' reporter gets, except the
/// last (see [`get_language`]).
pub(crate) fn get_rst_language(
    language_code: &str,
) -> (Option<&'static RstLanguage>, Vec<Message>) {
    let mut messages = Vec::new();
    let found = import(
        RST_LANGUAGES,
        |l| l.name,
        "docutils.parsers.rst.languages.",
        language_code,
        &mut messages,
    );
    if found.is_none() {
        messages.push((
            Level::Warning,
            format!("rST localisation for language \"{language_code}\" not found."),
        ));
    }
    (found, messages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_language_tags_like_docutils() {
        assert_eq!(
            normalize_language_tag("de_AT-1901"),
            ["de-at-1901", "de-at", "de-1901", "de"]
        );
        assert_eq!(
            normalize_language_tag("de-CH-x_altquot"),
            ["de-ch-x-altquot", "de-ch", "de-x-altquot", "de"]
        );
        assert_eq!(normalize_language_tag("en"), ["en"]);
        assert_eq!(
            normalize_language_tag("a-b-c-d"),
            ["a-b-c-d", "a-b-c", "a-d", "a"]
        );
        assert_eq!(
            normalize_language_tag("zh-Hant-TW"),
            ["zh-hant-tw", "zh-hant", "zh-tw", "zh"]
        );
        // docutils lists all 2^n combinations; rstx stops at 2^8.
        assert_eq!(normalize_language_tag(&"ab-".repeat(1000)).len(), 256);
    }

    #[test]
    fn tables_are_sorted() {
        for l in LANGUAGES {
            for table in [l.labels, l.bibliographic_fields] {
                assert!(table.windows(2).all(|w| w[0].0 < w[1].0), "{}", l.name);
            }
        }
        for l in RST_LANGUAGES {
            for table in [l.directives, l.roles] {
                assert!(table.windows(2).all(|w| w[0].0 < w[1].0), "{}", l.name);
            }
        }
    }

    #[test]
    fn finds_regional_variants_and_falls_back() {
        let (de, messages) = get_language("de-CH");
        assert_eq!(de.name, "de");
        assert_eq!(de.label("contents"), "Inhalt");
        assert_eq!(messages.len(), 2);
        let (xx, messages) = get_language("xx");
        assert_eq!(xx.name, "en");
        assert_eq!(messages.iter().filter(|m| m.0 == Level::Warning).count(), 1);
        let (rst, messages) = get_rst_language("xx");
        assert!(rst.is_none());
        assert_eq!(
            messages.last().map(|m| m.1.as_str()),
            Some("rST localisation for language \"xx\" not found.")
        );
        let (_, messages) = get_rst_language("en");
        assert!(messages.is_empty());
    }
}
