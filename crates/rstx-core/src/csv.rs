// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A port of the reader of Python's `csv` module (its C part, `_csv.c`) for
//! the `csv-table` directive, with docutils' quoting (`QUOTE_MINIMAL`).
//! Rows, fields and error messages are the same as Python's.

/// Python's limit on the length of one field (`csv.field_size_limit()`).
const FIELD_LIMIT: usize = 131_072;

/// The parts of a `csv.Dialect` that affect reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Dialect {
    pub(crate) delimiter: char,
    pub(crate) quotechar: char,
    pub(crate) escapechar: Option<char>,
    /// A quote character in a quoted field is written twice.
    pub(crate) doublequote: bool,
    /// Spaces at the start of a field are ignored.
    pub(crate) skipinitialspace: bool,
    /// Malformed input is an error.
    pub(crate) strict: bool,
}

impl Dialect {
    /// The checks `csv.Dialect` makes of the special characters (with
    /// `lineterminator` `"\n"`); `Err` is the message of the `ValueError`.
    pub(crate) fn validate(&self) -> Result<(), String> {
        let newline = |c: char| c == '\n' || c == '\r';
        if newline(self.delimiter) {
            return Err("bad delimiter value".into());
        }
        if newline(self.quotechar) {
            return Err("bad quotechar value".into());
        }
        if self.escapechar.is_some_and(newline) {
            return Err("bad escapechar value".into());
        }
        if self.delimiter == self.quotechar {
            return Err("bad delimiter or quotechar value".into());
        }
        if self.escapechar == Some(self.delimiter) {
            return Err("bad delimiter or escapechar value".into());
        }
        if self.escapechar == Some(self.quotechar) {
            return Err("bad escapechar or quotechar value".into());
        }
        Ok(())
    }
}

/// A field of a row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Field {
    pub(crate) text: String,
    /// Where the field is in the lines read: the index of a line and a
    /// byte offset in it for its start and its end (quotes included).
    pub(crate) source: Option<((usize, usize), (usize, usize))>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    StartRecord,
    StartField,
    EscapedChar,
    InField,
    InQuotedField,
    EscapeInQuotedField,
    QuoteInQuotedField,
    EatCrnl,
    AfterEscapedCrnl,
}

struct Reader<'d> {
    dialect: &'d Dialect,
    state: State,
    field: String,
    field_len: usize,
    fields: Vec<Field>,
    /// The line and byte offset of the character being read.
    pos: (usize, usize),
    /// Where the current field started.
    field_start: Option<(usize, usize)>,
}

impl Reader<'_> {
    fn save_field(&mut self) {
        let start = self.field_start.take().unwrap_or(self.pos);
        self.fields.push(Field {
            text: std::mem::take(&mut self.field),
            source: Some((start, self.pos)),
        });
        self.field_len = 0;
    }

    fn add_char(&mut self, c: char) -> Result<(), String> {
        if self.field_len >= FIELD_LIMIT {
            return Err(format!("field larger than field limit ({FIELD_LIMIT})"));
        }
        self.field.push(c);
        self.field_len += 1;
        Ok(())
    }

    /// `parse_process_char` for a character (`None`: the end of a line).
    fn process(&mut self, c: Option<char>) -> Result<(), String> {
        let newline = matches!(c, Some('\n' | '\r'));
        match self.state {
            // At the start of a record, an empty line: an empty row.
            State::StartRecord | State::AfterEscapedCrnl if c.is_none() => {}
            State::StartRecord if newline => self.state = State::EatCrnl,
            State::StartRecord | State::StartField => self.start_field(c)?,
            State::EscapedChar => {
                self.add_char(c.unwrap_or('\n'))?;
                self.state = if newline {
                    State::AfterEscapedCrnl
                } else {
                    State::InField
                };
            }
            State::AfterEscapedCrnl | State::InField => self.in_field(c)?,
            State::InQuotedField => self.in_quoted_field(c)?,
            State::EscapeInQuotedField => {
                self.add_char(c.unwrap_or('\n'))?;
                self.state = State::InQuotedField;
            }
            State::QuoteInQuotedField => self.quote_in_quoted_field(c)?,
            State::EatCrnl => {
                if c.is_none() {
                    self.state = State::StartRecord;
                } else if !newline {
                    return Err(
                        "new-line character seen in unquoted field - do you need to \
                                open the file with newline=''?"
                            .into(),
                    );
                }
            }
        }
        Ok(())
    }

    /// Saves the field at a line end, `None` being the end of a line.
    fn end_line(&mut self, c: Option<char>) {
        self.save_field();
        self.state = if c.is_none() {
            State::StartRecord
        } else {
            State::EatCrnl
        };
    }

    fn start_field(&mut self, c: Option<char>) -> Result<(), String> {
        let d = self.dialect;
        if c.is_some_and(|c| c != d.delimiter && !(c == ' ' && d.skipinitialspace)) {
            self.field_start = Some(self.pos);
        }
        match c {
            None | Some('\n' | '\r') => self.end_line(c),
            Some(c) if c == d.quotechar => self.state = State::InQuotedField,
            Some(c) if Some(c) == d.escapechar => self.state = State::EscapedChar,
            Some(' ') if d.skipinitialspace => self.state = State::StartField,
            Some(c) if c == d.delimiter => {
                self.save_field();
                self.state = State::StartField;
            }
            Some(c) => {
                self.add_char(c)?;
                self.state = State::InField;
            }
        }
        Ok(())
    }

    fn in_field(&mut self, c: Option<char>) -> Result<(), String> {
        let d = self.dialect;
        match c {
            None | Some('\n' | '\r') => self.end_line(c),
            Some(c) if Some(c) == d.escapechar => self.state = State::EscapedChar,
            Some(c) if c == d.delimiter => {
                self.save_field();
                self.state = State::StartField;
            }
            Some(c) => {
                self.add_char(c)?;
                self.state = State::InField;
            }
        }
        Ok(())
    }

    fn in_quoted_field(&mut self, c: Option<char>) -> Result<(), String> {
        let d = self.dialect;
        match c {
            None => {}
            Some(c) if Some(c) == d.escapechar => self.state = State::EscapeInQuotedField,
            Some(c) if c == d.quotechar => {
                self.state = if d.doublequote {
                    State::QuoteInQuotedField
                } else {
                    State::InField
                };
            }
            Some(c) => self.add_char(c)?,
        }
        Ok(())
    }

    fn quote_in_quoted_field(&mut self, c: Option<char>) -> Result<(), String> {
        let d = self.dialect;
        match c {
            Some(c) if c == d.quotechar => {
                self.add_char(c)?;
                self.state = State::InQuotedField;
            }
            Some(c) if c == d.delimiter => {
                self.save_field();
                self.state = State::StartField;
            }
            None | Some('\n' | '\r') => self.end_line(c),
            Some(c) if !d.strict => {
                self.add_char(c)?;
                self.state = State::InField;
            }
            Some(_) => {
                return Err(format!(
                    "'{}' expected after '{}'",
                    d.delimiter, d.quotechar
                ));
            }
        }
        Ok(())
    }
}

/// Reads the rows of `lines` (each without its line end; a `"\n"` is added
/// to each, as docutils does) like `csv.reader`. `Err` is the message of
/// the `csv.Error`.
pub(crate) fn read<'a>(
    lines: impl IntoIterator<Item = &'a str>,
    dialect: &Dialect,
) -> Result<Vec<Vec<Field>>, String> {
    let mut reader = Reader {
        dialect,
        state: State::StartRecord,
        field: String::new(),
        field_len: 0,
        fields: Vec::new(),
        pos: (0, 0),
        field_start: None,
    };
    let mut rows = Vec::new();
    for (i, line) in lines.into_iter().enumerate() {
        for (offset, c) in line
            .char_indices()
            .chain(std::iter::once((line.len(), '\n')))
        {
            reader.pos = (i, offset);
            reader.process(Some(c))?;
        }
        reader.pos = (i, line.len());
        reader.process(None)?;
        if reader.state == State::StartRecord {
            rows.push(std::mem::take(&mut reader.fields));
        }
    }
    if reader.field_len != 0 || reader.state == State::InQuotedField {
        if dialect.strict {
            return Err("unexpected end of data".into());
        }
        reader.save_field();
        rows.push(reader.fields);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCUTILS: Dialect = Dialect {
        delimiter: ',',
        quotechar: '"',
        escapechar: None,
        doublequote: true,
        skipinitialspace: true,
        strict: true,
    };

    fn rows(lines: &[&str], dialect: &Dialect) -> Result<Vec<Vec<String>>, String> {
        read(lines.iter().copied(), dialect).map(|rows| {
            rows.into_iter()
                .map(|row| row.into_iter().map(|f| f.text).collect())
                .collect()
        })
    }

    #[test]
    fn sources() {
        let lines = ["a, b,\"c, d\"", "", "\"multi", "line\",,\u{e4}"];
        let got: Vec<Vec<_>> = read(lines, &DOCUTILS)
            .unwrap()
            .into_iter()
            .map(|row| row.into_iter().map(|f| f.source.unwrap()).collect())
            .collect();
        let expected = vec![
            vec![((0, 0), (0, 1)), ((0, 3), (0, 4)), ((0, 5), (0, 11))],
            Vec::new(),
            vec![((2, 0), (3, 5)), ((3, 6), (3, 6)), ((3, 7), (3, 9))],
        ];
        assert_eq!(got, expected);
    }

    #[test]
    fn fields() {
        let got = rows(
            &["a, b,\"c, d\"", "", "\"e \"\"f\"\"\",", "\"multi", "line\""],
            &DOCUTILS,
        );
        // A blank line is an empty row.
        let expected: Vec<Vec<String>> = vec![
            vec!["a".into(), "b".into(), "c, d".into()],
            Vec::new(),
            vec!["e \"f\"".into(), String::new()],
            vec!["multi\nline".into()],
        ];
        assert_eq!(got, Ok(expected));
    }

    #[test]
    fn escapes() {
        let dialect = Dialect {
            escapechar: Some('\\'),
            doublequote: false,
            ..DOCUTILS
        };
        // An escaped line end continues the field on the next line.
        let got = rows(&["a\\,b,\"c\\\"d\",e\\", "f"], &dialect);
        let expected: Vec<Vec<String>> = vec![vec!["a,b".into(), "c\"d".into(), "e\nf".into()]];
        assert_eq!(got, Ok(expected));
    }

    #[test]
    fn errors() {
        assert_eq!(
            rows(&["a,\"b\"x"], &DOCUTILS),
            Err("',' expected after '\"'".into())
        );
        assert_eq!(
            rows(&["\"abc"], &DOCUTILS),
            Err("unexpected end of data".into())
        );
        assert!(
            rows(&["a\rb"], &DOCUTILS)
                .unwrap_err()
                .starts_with("new-line character")
        );
        let long = "x".repeat(FIELD_LIMIT + 1);
        assert_eq!(
            rows(&[&long], &DOCUTILS),
            Err("field larger than field limit (131072)".into())
        );
        let lax = Dialect {
            strict: false,
            ..DOCUTILS
        };
        let expected: Vec<Vec<String>> = vec![vec!["bx".into()], vec!["abc\n".into()]];
        assert_eq!(rows(&["\"b\"x", "\"abc"], &lax), Ok(expected));
    }

    #[test]
    fn validation() {
        assert_eq!(DOCUTILS.validate(), Ok(()));
        let bad = Dialect {
            delimiter: '"',
            ..DOCUTILS
        };
        assert_eq!(
            bad.validate(),
            Err("bad delimiter or quotechar value".into())
        );
    }
}
