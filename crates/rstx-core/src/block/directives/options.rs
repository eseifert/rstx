// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Directive options: docutils' option conversion functions
//! (`directives.class_option`, `unchanged`, ...).

use crate::names::make_id;

/// A docutils option conversion function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::block) enum Conv {
    /// `directives.unchanged`: the text, or empty.
    Unchanged,
    /// `directives.class_option`: a list of ids made from the words.
    Class,
}

/// A converted option value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::block) enum OptValue {
    /// A string.
    Str(String),
    /// A list of strings.
    List(Vec<String>),
}

/// The message of docutils' `ValueError` for a missing value.
const REQUIRED: &str = "argument required but none supplied";

impl Conv {
    /// Converts `value` (`None`: the option has no value). `Err` is the
    /// message of the `ValueError` docutils raises.
    pub(in crate::block) fn convert(self, value: Option<&str>) -> Result<OptValue, String> {
        match self {
            Conv::Unchanged => Ok(OptValue::Str(value.unwrap_or_default().to_owned())),
            Conv::Class => {
                let value = value.ok_or_else(|| REQUIRED.to_owned())?;
                crate::py::split(value)
                    .map(|name| {
                        let id = make_id(name);
                        if id.is_empty() {
                            Err(format!("cannot make \"{name}\" into a class name"))
                        } else {
                            Ok(id)
                        }
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .map(OptValue::List)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions() {
        assert_eq!(
            Conv::Unchanged.convert(None),
            Ok(OptValue::Str(String::new()))
        );
        assert_eq!(
            Conv::Class.convert(Some("Foo  bar_Baz")),
            Ok(OptValue::List(vec!["foo".into(), "bar-baz".into()]))
        );
        assert_eq!(
            Conv::Class.convert(Some("a ???")),
            Err("cannot make \"???\" into a class name".into())
        );
    }
}
