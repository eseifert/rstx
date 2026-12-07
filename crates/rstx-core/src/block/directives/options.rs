// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Directive options: docutils' option conversion functions
//! (`directives.class_option`, `unchanged`, ...).

use crate::escape::{escape2null, split_escaped_whitespace, unescape};
use crate::names::make_id;

/// A docutils option conversion function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::block) enum Conv {
    /// `directives.unchanged`: the text, or empty.
    Unchanged,
    /// `directives.unchanged_required`: the text, which must be given.
    UnchangedRequired,
    /// `directives.flag`: no value.
    Flag,
    /// `directives.path`: the lines joined, each stripped.
    Path,
    /// `directives.uri`: whitespace removed unless escaped.
    Uri,
    /// `directives.encoding`: the name of a codec Python knows.
    Encoding,
    /// `directives.single_char_or_unicode`: one character, or the code of
    /// one.
    SingleChar,
    /// `directives.single_char_or_whitespace_or_unicode`: also `tab` and
    /// `space`.
    SingleCharOrWhitespace,
    /// `directives.parser_name`: no value, or the name of a parser. rstx
    /// only has the reStructuredText parser (and accepts docutils' null
    /// parser, which produces nothing).
    ParserName,
    /// `directives.class_option`: a list of ids made from the words.
    Class,
    /// `directives.length_or_unitless`: a CSS length or a number.
    LengthOrUnitless,
    /// `directives.length_or_percentage_or_unitless`.
    LengthOrPercentageOrUnitless,
    /// The `figwidth` option of `figure`: `image`, or a length or
    /// percentage; unitless numbers get the unit `px`.
    FigWidth,
    /// `directives.percentage`: a non-negative integer, optionally with `%`.
    Percentage,
    /// `directives.choice`: one of the values (any case).
    Choice(&'static [&'static str]),
    /// Python's `int`: an integer, which must be given.
    Int,
    /// `directives.value_or((None,), int)`: no value, or an integer.
    OptionalInt,
    /// `directives.nonnegative_int`.
    NonnegativeInt,
    /// `directives.positive_int`.
    PositiveInt,
    /// No value, or a non-negative integer (Sphinx's `optional_int`).
    OptionalNonnegativeInt,
    /// `directives.value_or(values, directives.positive_int_list)`.
    ValueOrPositiveIntList(&'static [&'static str]),
}

/// A converted option value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::block) enum OptValue {
    /// A string.
    Str(String),
    /// A list of strings.
    List(Vec<String>),
    /// An integer.
    Int(i64),
    /// No value (docutils: `None`).
    None,
    /// A list of integers.
    IntList(Vec<i64>),
}

/// docutils' `CSS3_LENGTH_UNITS`.
const CSS3_LENGTH_UNITS: &[&str] = &[
    "em", "ex", "ch", "rem", "vw", "vh", "vmin", "vmax", "cm", "mm", "Q", "in", "pt", "pc", "px",
];

/// The message of docutils' `ValueError` for a missing value.
const REQUIRED: &str = "argument required but none supplied";

impl Conv {
    /// Converts `value` (`None`: the option has no value). `Err` is the
    /// message of the `ValueError` docutils raises.
    pub(in crate::block) fn convert(self, value: Option<&str>) -> Result<OptValue, String> {
        match self {
            Conv::Unchanged => Ok(OptValue::Str(value.unwrap_or_default().to_owned())),
            Conv::UnchangedRequired => value
                .map(|v| OptValue::Str(v.to_owned()))
                .ok_or_else(|| REQUIRED.to_owned()),
            Conv::Flag => match value {
                Some(v) if !crate::lines::py_strip(v).is_empty() => {
                    Err(format!("no argument is allowed; \"{v}\" supplied"))
                }
                _ => Ok(OptValue::None),
            },
            Conv::Path => {
                let value = value.ok_or_else(|| REQUIRED.to_owned())?;
                let lines = crate::py::splitlines(value);
                Ok(OptValue::Str(
                    lines.into_iter().map(crate::lines::py_strip).collect(),
                ))
            }
            Conv::Uri => Ok(OptValue::Str(
                uri(value.ok_or_else(|| REQUIRED.to_owned())?),
            )),
            Conv::Encoding => {
                let value =
                    value.ok_or_else(|| "lookup() argument must be str, not None".to_owned())?;
                if crate::py::codec_exists(value) {
                    Ok(OptValue::Str(value.to_owned()))
                } else {
                    Err(format!("unknown encoding: \"{value}\""))
                }
            }
            Conv::ParserName => parser_name(value),
            Conv::SingleChar => single_char(value).map(OptValue::Str),
            Conv::SingleCharOrWhitespace => match value {
                Some("tab") => Ok(OptValue::Str("\t".into())),
                Some("space") => Ok(OptValue::Str(" ".into())),
                _ => single_char(value).map(OptValue::Str),
            },
            Conv::LengthOrUnitless => {
                let value = value.ok_or_else(not_a_string)?;
                get_measure(value, &[CSS3_LENGTH_UNITS, &[""]].concat()).map(OptValue::Str)
            }
            Conv::LengthOrPercentageOrUnitless => {
                let value = value.ok_or_else(not_a_string)?;
                get_measure(value, &[CSS3_LENGTH_UNITS, &["%"]].concat())
                    .or_else(|error| get_measure(value, &[""]).map_err(|_| error))
                    .map(OptValue::Str)
            }
            Conv::FigWidth => {
                let value =
                    value.ok_or_else(|| "'NoneType' object has no attribute 'lower'".to_owned())?;
                if value.to_lowercase() == "image" {
                    return Ok(OptValue::Str("image".into()));
                }
                get_measure(value, &[CSS3_LENGTH_UNITS, &["%"]].concat())
                    .or_else(|error| {
                        get_measure(value, &[""])
                            .map(|number| number + "px")
                            .map_err(|_| error)
                    })
                    .map(OptValue::Str)
            }
            Conv::Percentage => {
                let value = value.ok_or_else(int_of_none)?;
                let number = int(value.trim_end_matches([' ', '%']))?;
                if number < 0 {
                    return Err("negative value; must be positive or zero".into());
                }
                Ok(OptValue::Int(number))
            }
            Conv::Int => int(value.ok_or_else(int_of_none)?).map(OptValue::Int),
            Conv::OptionalInt => value.map_or(Ok(OptValue::None), |v| int(v).map(OptValue::Int)),
            Conv::NonnegativeInt => {
                let value = value.ok_or_else(int_of_none)?;
                let number = int(value)?;
                if number < 0 {
                    return Err("negative value; must be positive or zero".into());
                }
                Ok(OptValue::Int(number))
            }
            Conv::PositiveInt => {
                let number = int(value.ok_or_else(int_of_none)?)?;
                if number < 1 {
                    return Err("negative or zero value; must be positive".into());
                }
                Ok(OptValue::Int(number))
            }
            Conv::OptionalNonnegativeInt => match value {
                None => Ok(OptValue::None),
                Some(value) => {
                    let number = int(value)?;
                    if number < 0 {
                        return Err("negative value; must be positive or zero".into());
                    }
                    Ok(OptValue::Int(number))
                }
            },
            Conv::ValueOrPositiveIntList(values) => value_or_positive_int_list(value, values),
            Conv::Choice(values) => choice(value, values),
            Conv::Class => class_option(value),
        }
    }
}

/// `directives.parser_name` (docutils' `parsers.get_parser_class`): the
/// normalised module name, or `None` without a name.
fn parser_name(value: Option<&str>) -> Result<OptValue, String> {
    const RST: &str = "docutils.parsers.rst";
    const NULL: &str = "docutils.parsers.null";
    let Some(name) = value.filter(|v| !v.is_empty()) else {
        return Ok(OptValue::None);
    };
    match name.to_lowercase().as_str() {
        "rst" | "restructuredtext" | "rest" | "restx" | "rtxt" | RST => {
            Ok(OptValue::Str(RST.into()))
        }
        "null" | NULL => Ok(OptValue::Str(NULL.into())),
        _ => Err(format!(
            "Parser \"{name}\" not found. rstx has no parser for it."
        )),
    }
}

/// docutils' `directives.unicode_code`: the character with a decimal or
/// hexadecimal code (`0x`, `x`, `\x`, `U+`, `U`, `\u` or `&#x...;`), or the
/// code itself if it is neither. `Err` is the message of the `ValueError`.
/// Python's `chr()` accepts surrogates, Rust's `char` does not: they become
/// U+FFFD.
pub(in crate::block) fn unicode_code(code: &str) -> Result<String, String> {
    const RANGE: &str = "chr() arg not in range(0x110000)";
    let to_char = |value: Option<u32>| match value {
        Some(0xD800..=0xDFFF) => Ok('\u{fffd}'.to_string()),
        value => value
            .and_then(char::from_u32)
            .map(String::from)
            .ok_or_else(|| RANGE.to_owned()),
    };
    if !code.is_empty() && code.chars().all(crate::unicode::is_digit) {
        if !code.chars().all(|c| crate::unicode::decimal(c).is_some()) {
            let code = crate::py::repr(code);
            return Err(format!("invalid literal for int() with base 10: {code}"));
        }
        // `None`: beyond `i128`, and so beyond Unicode.
        let value = crate::py::int(code).and_then(|v| u32::try_from(v).ok());
        return to_char(value);
    }
    let Some(hex) = unicode_hex(code) else {
        return Ok(code.to_owned());
    };
    let value = if hex.trim_start_matches('0').len() > 8 {
        None
    } else {
        u32::from_str_radix(hex, 16).ok()
    };
    to_char(value)
}

/// The hexadecimal digits of docutils' `unicode_pattern`,
/// `(?:0x|x|\\x|U\+?|\\u)([0-9a-f]+)$|&#x([0-9a-f]+);$` (any case).
fn unicode_hex(code: &str) -> Option<&str> {
    let is_hex = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit());
    let lower = code.to_ascii_lowercase();
    for prefix in ["0x", "x", "\\x", "u+", "u", "\\u"] {
        if lower.starts_with(prefix) {
            let rest = code.get(prefix.len()..)?;
            if is_hex(rest) {
                return Some(rest);
            }
        }
    }
    let inner = lower
        .strip_prefix("&#x")
        .and_then(|rest| rest.strip_suffix(';'))?;
    let rest = code.get(3..3 + inner.len())?;
    is_hex(rest).then_some(rest)
}

/// `directives.single_char_or_unicode`.
fn single_char(value: Option<&str>) -> Result<String, String> {
    let value = value.ok_or_else(|| "'NoneType' object has no attribute 'isdigit'".to_owned())?;
    let decoded = unicode_code(value)?;
    if decoded.chars().count() > 1 {
        return Err(format!(
            "{} invalid; must be a single character or a Unicode code",
            crate::py::repr(&decoded)
        ));
    }
    Ok(decoded)
}

/// `directives.class_option`: ids made from the words.
fn class_option(value: Option<&str>) -> Result<OptValue, String> {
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

/// docutils' `directives.uri`: whitespace removed unless escaped.
pub(in crate::block) fn uri(argument: &str) -> String {
    let escaped = escape2null(argument);
    let parts: Vec<String> = split_escaped_whitespace(&escaped)
        .into_iter()
        .map(|part| crate::py::split(&unescape(part)).collect())
        .collect();
    parts.join(" ")
}

/// `directives.value_or(values, directives.positive_int_list)`.
fn value_or_positive_int_list(value: Option<&str>, values: &[&str]) -> Result<OptValue, String> {
    match value {
        Some(v) if values.contains(&v) => Ok(OptValue::Str(v.to_owned())),
        Some(v) => {
            let entries: Vec<&str> = if v.contains(',') {
                v.split(',').collect()
            } else {
                crate::py::split(v).collect()
            };
            entries
                .into_iter()
                .map(|entry| {
                    let n = int(entry)?;
                    if n < 1 {
                        Err("negative or zero value; must be positive".to_owned())
                    } else {
                        Ok(n)
                    }
                })
                .collect::<Result<Vec<_>, _>>()
                .map(OptValue::IntList)
        }
        None => Err("argument of type 'NoneType' is not iterable".into()),
    }
}

/// `directives.choice`.
pub(in crate::block) fn choice(value: Option<&str>, values: &[&str]) -> Result<OptValue, String> {
    let Some(value) = value else {
        return Err(format!(
            "must supply an argument; choose from {}",
            format_values(values)
        ));
    };
    let lower = crate::lines::py_strip(&value.to_lowercase()).to_owned();
    if values.contains(&lower.as_str()) {
        Ok(OptValue::Str(lower))
    } else {
        Err(format!(
            "\"{value}\" unknown; choose from {}",
            format_values(values)
        ))
    }
}

/// Python's `int()` with its error message.
fn int(value: &str) -> Result<i64, String> {
    crate::py::int(value)
        .and_then(|n| i64::try_from(n).ok())
        .ok_or_else(|| {
            format!(
                "invalid literal for int() with base 10: {}",
                crate::py::repr(value)
            )
        })
}

/// The `TypeError` of `int(None)`.
fn int_of_none() -> String {
    "int() argument must be a string, a bytes-like object or a real number, not 'NoneType'".into()
}

/// The `TypeError` of a regular expression given `None`.
fn not_a_string() -> String {
    "expected string or bytes-like object, got 'NoneType'".into()
}

/// docutils' `format_values`: `"a", "b", or "c"`.
fn format_values(values: &[&str]) -> String {
    let (last, rest) = values.split_last().unwrap_or((&"", &[]));
    let rest: Vec<String> = rest.iter().map(|v| format!("\"{v}\"")).collect();
    format!("{}, or \"{last}\"", rest.join(", "))
}

/// docutils' `nodes.parse_measure`: `(-?[0-9.]+) *([a-zA-Zµ]*|%?)`, the
/// number as Python prints it (an `int` if possible, else a `float`) and
/// whether it is negative.
fn parse_measure(measure: &str) -> Option<(String, bool, &str)> {
    let number_len = measure
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || (i == 0 && c == '-')))
        .map_or(measure.len(), |(i, _)| i);
    let (number, rest) = measure.split_at(number_len);
    let unit = rest.trim_start_matches(' ');
    let unit_ok = unit
        .chars()
        .all(|c| c.is_ascii_alphabetic() || c == '\u{b5}')
        || unit == "%";
    if number.trim_start_matches('-').is_empty() || !unit_ok {
        return None;
    }
    let digits = number.trim_start_matches('-');
    let negative_sign = number.starts_with('-');
    if digits.bytes().all(|b| b.is_ascii_digit()) {
        // `int()`: no leading zeros, no negative zero.
        let trimmed = digits.trim_start_matches('0');
        let digits = if trimmed.is_empty() { "0" } else { trimmed };
        let negative = negative_sign && digits != "0";
        let sign = if negative { "-" } else { "" };
        return Some((format!("{sign}{digits}"), negative, unit));
    }
    let value: f64 = number.parse().ok()?;
    Some((crate::py::float_repr(value), value < 0.0, unit))
}

/// docutils' `directives.length_or_percentage_or_unitless`: a length or
/// percentage, normalised, or a number with unit `default`.
pub(crate) fn length_or_percentage_or_unitless(argument: &str, default: &str) -> Option<String> {
    get_measure(argument, &[CSS3_LENGTH_UNITS, &["%"]].concat())
        .or_else(|_| get_measure(argument, &[""]).map(|m| m + default))
        .ok()
}

/// docutils' `directives.get_measure`: a non-negative measure in one of
/// `units`, normalised.
fn get_measure(argument: &str, units: &[&str]) -> Result<String, String> {
    let (value, negative, unit) =
        parse_measure(argument).ok_or_else(|| format!("\"{argument}\" is no valid measure."))?;
    if negative || !units.contains(&unit) {
        let names: Vec<&str> = units.iter().copied().filter(|u| !u.is_empty()).collect();
        return Err(format!(
            "not a positive number or measure of one of the following units:\n{}",
            names.join(", ")
        ));
    }
    Ok(format!("{value}{unit}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_chars() {
        let conv = |c: Conv, v| c.convert(Some(v));
        assert_eq!(
            conv(Conv::SingleChar, "0x5c"),
            Ok(OptValue::Str("\\".into()))
        );
        assert_eq!(conv(Conv::SingleChar, ";"), Ok(OptValue::Str(";".into())));
        assert_eq!(
            conv(Conv::SingleChar, "ab"),
            Err("'ab' invalid; must be a single character or a Unicode code".into())
        );
        assert_eq!(
            conv(Conv::SingleCharOrWhitespace, "tab"),
            Ok(OptValue::Str("\t".into()))
        );
        assert_eq!(
            conv(Conv::SingleCharOrWhitespace, "space"),
            Ok(OptValue::Str(" ".into()))
        );
    }

    #[test]
    fn unicode_codes() {
        assert_eq!(unicode_code("0x02014"), Ok("\u{2014}".into()));
        assert_eq!(unicode_code("\\u00A9"), Ok("©".into()));
        assert_eq!(unicode_code("&#x000A0;"), Ok("\u{a0}".into()));
        assert_eq!(unicode_code("U0003D"), Ok("=".into()));
        assert_eq!(unicode_code("U+003A9"), Ok("Ω".into()));
        assert_eq!(unicode_code("X41"), Ok("A".into()));
        assert_eq!(unicode_code("65"), Ok("A".into()));
        assert_eq!(unicode_code("\u{663}"), Ok("\u{3}".into()));
        assert_eq!(unicode_code("0xHEX"), Ok("0xHEX".into()));
        assert_eq!(unicode_code("UABCX"), Ok("UABCX".into()));
        assert_eq!(unicode_code("&#x41"), Ok("&#x41".into()));
        let range = Err("chr() arg not in range(0x110000)".into());
        assert_eq!(unicode_code("0x110000"), range);
        assert_eq!(unicode_code("0x0000000000041"), Ok("A".into()));
        assert_eq!(
            unicode_code("99999999999999999999999999999999999999999"),
            range
        );
        assert_eq!(
            unicode_code("\u{b2}"),
            Err("invalid literal for int() with base 10: '\u{b2}'".into())
        );
    }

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
            Conv::LengthOrUnitless.convert(Some("2.50 em")),
            Ok(OptValue::Str("2.5em".into()))
        );
        assert_eq!(
            Conv::LengthOrPercentageOrUnitless.convert(Some("007")),
            Ok(OptValue::Str("7".into()))
        );
        assert_eq!(
            Conv::LengthOrPercentageOrUnitless.convert(Some("50 %")),
            Ok(OptValue::Str("50%".into()))
        );
        assert!(Conv::LengthOrUnitless.convert(Some("-1px")).is_err());
        assert_eq!(
            Conv::LengthOrUnitless.convert(Some("1x")),
            Err(
                "not a positive number or measure of one of the following units:\n\
                 em, ex, ch, rem, vw, vh, vmin, vmax, cm, mm, Q, in, pt, pc, px"
                    .into()
            )
        );
        assert_eq!(
            Conv::Percentage.convert(Some("50 %")),
            Ok(OptValue::Int(50))
        );
        assert_eq!(
            Conv::Percentage.convert(Some("x")),
            Err("invalid literal for int() with base 10: 'x'".into())
        );
        let choice = Conv::Choice(&["top", "middle", "bottom"]);
        assert_eq!(
            choice.convert(Some(" TOP ")),
            Ok(OptValue::Str("top".into()))
        );
        assert_eq!(
            choice.convert(Some("up")),
            Err("\"up\" unknown; choose from \"top\", \"middle\", or \"bottom\"".into())
        );
        assert_eq!(uri("a b\\ c"), "ab c");
        assert_eq!(
            Conv::Class.convert(Some("a ???")),
            Err("cannot make \"???\" into a class name".into())
        );
    }
}
