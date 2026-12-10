// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2016 David Goodger, Günter Milde
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! docutils' `HTMLTranslator` of the `html5_polyglot` writer.
//!
//! docutils' translator mutates the tree in a few places (it moves the
//! classes of a field to its name, for example); this one keeps such
//! changes to itself. It collects the output in the same lists docutils
//! does, as the title and bibliographic information move to their own
//! parts once they are complete.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::hash::{BuildHasherDefault, Hasher};

use rstx_core::__private::{is_py_word, length_or_percentage_or_unitless, sphinx_highlight, strip};
use rstx_core::{
    AttrValue, Document, FileRequest, FileResolver, Node, NodeId, NodeKind, SyntaxHighlight,
};

use super::pygments;
use super::svg::Prepare;
use super::{
    Attribution, HtmlFlavor, HtmlOptions, MathOutput, Parts, SAFE_URL_SCHEMES, Stylesheet,
};

/// What happens after a node is visited (docutils' `SkipNode` and
/// `SkipChildren` exceptions).
enum Flow {
    Continue,
    SkipChildren,
    SkipNode,
}

/// A piece of output in docutils' lists of strings (`body`, `head`, ...):
/// most are literal tags, which need no allocation.
type Piece = Cow<'static, str>;

/// docutils' `body` list: its pieces written one after the other into a
/// single string, with the end of each, so that pieces made at run time
/// are not allocated one by one and the body is not joined at the end.
#[derive(Default)]
struct Pieces {
    text: String,
    ends: Vec<usize>,
}

impl Pieces {
    fn push(&mut self, piece: &str) {
        self.text.push_str(piece);
        self.ends.push(self.text.len());
    }

    /// The number of pieces.
    fn len(&self) -> usize {
        self.ends.len()
    }

    /// Where piece `i` starts in the text.
    fn start(&self, i: usize) -> usize {
        i.checked_sub(1)
            .and_then(|i| self.ends.get(i))
            .copied()
            .unwrap_or(0)
    }

    fn last(&self) -> Option<&str> {
        let n = self.len().checked_sub(1)?;
        self.text.get(self.start(n)..)
    }

    fn pop(&mut self) {
        if let Some(n) = self.len().checked_sub(1) {
            self.truncate(n);
        }
    }

    /// Keeps the first `n` pieces.
    fn truncate(&mut self, n: usize) {
        if n < self.len() {
            self.text.truncate(self.start(n));
            self.ends.truncate(n);
        }
    }

    fn clear(&mut self) {
        self.truncate(0);
    }

    /// Copies of the pieces `start..end`.
    fn to_vec(&self, start: usize, end: usize) -> Vec<Piece> {
        (start..end.min(self.len()))
            .filter_map(|i| {
                let end = *self.ends.get(i)?;
                self.text.get(self.start(i)..end)
            })
            .map(|piece| Piece::Owned(piece.to_owned()))
            .collect()
    }

    /// Removes the pieces from `at` on and returns them.
    fn split_off(&mut self, at: usize) -> Vec<Piece> {
        let tail = self.to_vec(at, self.len());
        self.truncate(at);
        tail
    }
}

/// An entry of docutils' heterogeneous `context` stack.
enum Ctx {
    Text(Piece),
    Index(usize),
    Compact(bool),
}

/// Sphinx's state of a parameter list being written
/// (`_visit_sig_parameter_list`), on one line.
struct ParamList {
    /// Whether no parameter was written yet.
    first: bool,
    /// The depth of optional parameters.
    optional: usize,
    /// How many required parameters are left.
    required_left: usize,
    /// Whether each group (a required parameter or contiguous optional
    /// ones) is a required parameter.
    required: Vec<bool>,
    /// The group being written.
    group: usize,
}

/// The keyword arguments of docutils' `starttag`.
#[derive(Default)]
struct Tag<'t> {
    /// `classes`: classes before the node's.
    classes: Vec<Cow<'t, str>>,
    /// `CLASS`: classes after the node's.
    class: Cow<'t, str>,
    /// `ids`: ids after the node's.
    ids: Vec<Cow<'t, str>>,
    /// Other attributes.
    atts: Vec<(Cow<'t, str>, Cow<'t, str>)>,
}

impl<'t> Tag<'t> {
    fn class(class: impl Into<Cow<'t, str>>) -> Self {
        Tag {
            class: class.into(),
            ..Tag::default()
        }
    }

    fn classes<C: Into<Cow<'t, str>>>(classes: impl IntoIterator<Item = C>) -> Self {
        Tag {
            classes: classes.into_iter().map(Into::into).collect(),
            ..Tag::default()
        }
    }

    fn att(mut self, name: impl Into<Cow<'t, str>>, value: impl Into<Cow<'t, str>>) -> Self {
        self.atts.push((name.into(), value.into()));
        self
    }
}

/// The value of an attribute [`Translator::write_starttag`] adds.
#[derive(Clone, Copy)]
enum Extra<'s> {
    /// The classes, separated by spaces.
    Class,
    Value(&'s str),
}

/// A short list of borrowed strings, kept on the stack unless it grows
/// long: the classes of a start tag.
#[derive(Default)]
struct Few<'s> {
    head: [&'s str; 8],
    len: usize,
    tail: Vec<&'s str>,
}

impl<'s> Few<'s> {
    fn push(&mut self, s: &'s str) {
        match self.head.get_mut(self.len) {
            Some(slot) => *slot = s,
            None => self.tail.push(s),
        }
        self.len += 1;
    }

    fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn iter(&self) -> impl Iterator<Item = &'s str> + '_ {
        self.head
            .iter()
            .take(self.len)
            .copied()
            .chain(self.tail.iter().copied())
    }

    fn contains(&self, s: &str) -> bool {
        self.iter().any(|c| c == s)
    }

    fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        let kept: Few<'s> = self.iter().filter(|s| keep(s)).collect();
        *self = kept;
    }
}

impl<'s> FromIterator<&'s str> for Few<'s> {
    fn from_iter<I: IntoIterator<Item = &'s str>>(iter: I) -> Self {
        let mut few = Few::default();
        for s in iter {
            few.push(s);
        }
        few
    }
}

/// Whether docutils' node class is a `TextElement`.
fn is_text_element(kind: NodeKind) -> bool {
    use NodeKind as K;
    matches!(
        kind,
        K::Abbreviation
            | K::Acronym
            | K::Address
            | K::Attribution
            | K::Centered
            | K::CompactParagraph
            | K::Production
            | K::DescName
            | K::DescAddname
            | K::DescAnnotation
            | K::DescInline
            | K::DescParameterlist
            | K::DescParameter
            | K::DescOptional
            | K::DescReturns
            | K::DescTypeParameterList
            | K::DescTypeParameter
            | K::DescSigSpace
            | K::DescSigName
            | K::DescSigOperator
            | K::DescSigPunctuation
            | K::DescSigKeyword
            | K::DescSigKeywordType
            | K::DescSigLiteralNumber
            | K::DescSigLiteralString
            | K::DescSigLiteralChar
            | K::DescSignature
            | K::VersionModified
            | K::Author
            | K::Caption
            | K::CitationReference
            | K::Classifier
            | K::Comment
            | K::Contact
            | K::Copyright
            | K::Date
            | K::DoctestBlock
            | K::Emphasis
            | K::LiteralEmphasis
            | K::LiteralStrong
            | K::Manpage
            | K::PendingXref
            | K::DownloadReference
            | K::FieldName
            | K::FootnoteReference
            | K::Generated
            | K::Inline
            | K::Label
            | K::Line
            | K::Literal
            | K::LiteralBlock
            | K::Math
            | K::MathBlock
            | K::OptionArgument
            | K::OptionString
            | K::Organization
            | K::Paragraph
            | K::Problematic
            | K::Raw
            | K::Reference
            | K::Revision
            | K::Rubric
            | K::Status
            | K::Strong
            | K::Subscript
            | K::SubstitutionDefinition
            | K::SubstitutionReference
            | K::Subtitle
            | K::Superscript
            | K::Target
            | K::Term
            | K::Title
            | K::TitleReference
            | K::Version
    )
}

/// The specific admonitions, which docutils' `Admonitions` transform turns
/// into generic ones with a title before the HTML writer sees them.
fn specific_admonition(kind: NodeKind) -> Option<&'static str> {
    use NodeKind as K;
    Some(match kind {
        K::Attention => "attention",
        K::Caution => "caution",
        K::Danger => "danger",
        K::Error => "error",
        K::Hint => "hint",
        K::Important => "important",
        K::Note => "note",
        K::Tip => "tip",
        K::Warning => "warning",
        _ => return None,
    })
}

/// docutils' `Invisible` nodes.
fn is_invisible(kind: NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Comment
            | NodeKind::Pending
            | NodeKind::SubstitutionDefinition
            | NodeKind::Target
            | NodeKind::Index
    )
}

/// The HTML5 text-level tags a class can select
/// (`supported_inline_tags`).
const INLINE_TAGS: &[&str] = &[
    "code", "kbd", "dfn", "samp", "var", "bdi", "del", "ins", "mark", "small", "b", "i", "q", "s",
    "u",
];

/// docutils' `encode`: escapes the characters with a special meaning in
/// HTML, and `@`.
pub(super) fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    push_encoded(&mut out, text);
    out
}

/// Appends [`encode`]'s result for `text` to `out`.
fn push_encoded(out: &mut String, text: &str) {
    let mut rest = text;
    // The characters to replace are ASCII, so the text between them is
    // copied in one piece.
    while let Some(i) = find_special(rest.as_bytes()) {
        let (before, after) = rest.split_at(i);
        out.push_str(before);
        let mut chars = after.chars();
        out.push_str(match chars.next() {
            Some('&') => "&amp;",
            Some('<') => "&lt;",
            Some('"') => "&quot;",
            Some('>') => "&gt;",
            _ => "&#64;",
        });
        rest = chars.as_str();
    }
    out.push_str(rest);
}

/// The position of the first byte that [`encode`] replaces, looked for
/// eight bytes at a time.
fn find_special(bytes: &[u8]) -> Option<usize> {
    const LOW7: u64 = 0x7f7f_7f7f_7f7f_7f7f;
    const LOW: u64 = 0x0101_0101_0101_0101;
    // The high bit of each byte of the result is clear where `word` has
    // the byte `b` (adding 0x7f to the low seven bits of a byte that is
    // not 0 carries into its high bit, never into the next byte).
    let differs = |word: u64, b: u8| {
        let x = word ^ (LOW * u64::from(b));
        ((x & LOW7) + LOW7) | x
    };
    let (words, rest) = bytes.as_chunks::<8>();
    for (n, &word) in words.iter().enumerate() {
        let word = u64::from_le_bytes(word);
        let found = !(differs(word, b'&')
            & differs(word, b'<')
            & differs(word, b'"')
            & differs(word, b'>')
            & differs(word, b'@'))
            & !LOW7;
        if found != 0 {
            return Some(n * 8 + (found.trailing_zeros() / 8) as usize);
        }
    }
    rest.iter()
        .position(|b| matches!(b, b'&' | b'<' | b'"' | b'>' | b'@'))
        .map(|i| words.len() * 8 + i)
}

/// Python's `'{:g}'.format(value)`.
fn format_g(value: f64) -> String {
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_owned();
    }
    if !value.is_finite() {
        return format!("{value}").to_lowercase();
    }
    let sci = format!("{value:.5e}");
    let exp: i32 = sci
        .split_once('e')
        .and_then(|(_, e)| e.parse().ok())
        .unwrap_or(0);
    let strip = |s: &str| -> String {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            s.to_owned()
        }
    };
    if (-4..6).contains(&exp) {
        let decimals = usize::try_from(5 - exp).unwrap_or(0);
        strip(&format!("{value:.decimals$}"))
    } else {
        let (mantissa, _) = sci.split_once('e').unwrap_or((&sci, ""));
        let sign = if exp < 0 { '-' } else { '+' };
        format!("{}e{sign}{:02}", strip(mantissa), exp.abs())
    }
}

/// docutils' `nodes.parse_measure`: the value and unit of a measure such
/// as `2.5em`.
fn parse_measure(measure: &str) -> Option<(f64, &str)> {
    let len = measure
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || (i == 0 && c == '-')))
        .map_or(measure.len(), |(i, _)| i);
    let (number, rest) = measure.split_at(len);
    let unit = rest.trim_start_matches(' ');
    let unit_ok = unit.chars().all(|c| c.is_ascii_alphabetic() || c == 'µ') || unit == "%";
    if !unit_ok || number.trim_start_matches('-').is_empty() {
        return None;
    }
    Some((number.parse().ok()?, unit))
}

/// The MIME type Python's `mimetypes.guess_type` gives `uri` (from its
/// own table of images, audio and video, without the system's).
fn mime_type(uri: &str) -> Option<&'static str> {
    let path = uri.split(['?', '#']).next().unwrap_or_default();
    let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
    MIME_TYPES
        .iter()
        .find(|(e, _)| *e == ext)
        .map(|(_, mime)| *mime)
}

/// Python's default MIME types of images, audio and video.
const MIME_TYPES: &[(&str, &str)] = &[
    ("3gp", "audio/3gpp"),
    ("3gpp", "audio/3gpp"),
    ("3g2", "audio/3gpp2"),
    ("3gpp2", "audio/3gpp2"),
    ("aac", "audio/aac"),
    ("adts", "audio/aac"),
    ("loas", "audio/aac"),
    ("ass", "audio/aac"),
    ("au", "audio/basic"),
    ("snd", "audio/basic"),
    ("flac", "audio/flac"),
    ("mka", "audio/matroska"),
    ("m4a", "audio/mp4"),
    ("mp3", "audio/mpeg"),
    ("mp2", "audio/mpeg"),
    ("ogg", "audio/ogg"),
    ("opus", "audio/opus"),
    ("aif", "audio/x-aiff"),
    ("aifc", "audio/x-aiff"),
    ("aiff", "audio/x-aiff"),
    ("ra", "audio/x-pn-realaudio"),
    ("wav", "audio/vnd.wave"),
    ("weba", "audio/webm"),
    ("avif", "image/avif"),
    ("bmp", "image/bmp"),
    ("emf", "image/emf"),
    ("fits", "image/fits"),
    ("g3", "image/g3fax"),
    ("gif", "image/gif"),
    ("ief", "image/ief"),
    ("jp2", "image/jp2"),
    ("jpg", "image/jpeg"),
    ("jpe", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("jpm", "image/jpm"),
    ("jpx", "image/jpx"),
    ("heic", "image/heic"),
    ("heif", "image/heif"),
    ("png", "image/png"),
    ("svg", "image/svg+xml"),
    ("t38", "image/t38"),
    ("tiff", "image/tiff"),
    ("tif", "image/tiff"),
    ("tfx", "image/tiff-fx"),
    ("ico", "image/vnd.microsoft.icon"),
    ("webp", "image/webp"),
    ("wmf", "image/wmf"),
    ("ras", "image/x-cmu-raster"),
    ("pnm", "image/x-portable-anymap"),
    ("pbm", "image/x-portable-bitmap"),
    ("pgm", "image/x-portable-graymap"),
    ("ppm", "image/x-portable-pixmap"),
    ("rgb", "image/x-rgb"),
    ("xbm", "image/x-xbitmap"),
    ("xpm", "image/x-xpixmap"),
    ("xwd", "image/x-xwindowdump"),
    ("mkv", "video/matroska"),
    ("mk3d", "video/matroska-3d"),
    ("mp4", "video/mp4"),
    ("mpeg", "video/mpeg"),
    ("m1v", "video/mpeg"),
    ("mpa", "video/mpeg"),
    ("mpe", "video/mpeg"),
    ("mpg", "video/mpeg"),
    ("ogv", "video/ogg"),
    ("mov", "video/quicktime"),
    ("qt", "video/quicktime"),
    ("webm", "video/webm"),
    ("avi", "video/vnd.avi"),
    ("m4v", "video/x-m4v"),
    ("wmv", "video/x-ms-wmv"),
    ("movie", "video/x-sgi-movie"),
];

/// docutils' `videotypes`: the videos its HTML writer shows with `<video>`.
fn is_video(mime: Option<&str>) -> bool {
    matches!(mime, Some("video/mp4" | "video/webm" | "video/ogg"))
}

/// An image to embed: an SVG image's text, or other bytes.
enum Image {
    Svg(String),
    Data(Vec<u8>),
}

/// What embedding an image gives: nothing, an `<svg>` element as it is
/// written, or a `data:` URL.
enum Embedded {
    Not,
    Svg(String),
    Uri(String),
}

/// docutils' `uri2path` (without `root_prefix` and `output_path`): the
/// path of the file a URI reference refers to, unquoted, or the message of
/// Python's `ValueError`.
fn uri_to_path(uri: &str) -> Result<String, String> {
    if let Some(rest) = uri.strip_prefix("file:") {
        // `Path.from_uri`.
        let path = match rest.strip_prefix("//") {
            Some(authority) => {
                let start = authority.find('/').unwrap_or(authority.len());
                let host = authority.get(..start).unwrap_or_default();
                let path = authority.get(start..).unwrap_or_default();
                if host.is_empty() || host == "localhost" {
                    path.to_owned()
                } else {
                    format!("//{host}{path}")
                }
            }
            None => rest.to_owned(),
        };
        let path = percent_decode(&path);
        if !path.starts_with('/') {
            return Err(format!(
                "URI is not absolute: {}",
                rstx_core::__private::repr(uri)
            ));
        }
        if cfg!(windows)
            && let Some(path) = without_slash_before_drive(&path)
        {
            return Ok(path.to_owned());
        }
        return Ok(path);
    }
    // `urllib.parse.urlsplit`.
    let mut rest = uri;
    if let Some(colon) = uri.find(':')
        && colon > 0
        && uri.get(..colon).is_some_and(|scheme| {
            scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        })
    {
        return Err(format!("Cannot get file path corresponding to {uri}."));
    }
    if let Some(after) = rest.strip_prefix("//") {
        rest = after
            .find(['/', '?', '#'])
            .and_then(|i| after.get(i..))
            .unwrap_or("");
    }
    let path = rest.split(['?', '#']).next().unwrap_or_default();
    Ok(percent_decode(path))
}

/// The path of a `file:` URI as Python's `WindowsPath.from_uri` makes
/// it, if it has a drive letter (`/C:/x` becomes `C:/x`): Windows does not
/// accept the slash in front of the drive.
fn without_slash_before_drive(path: &str) -> Option<&str> {
    let rest = path.strip_prefix('/')?;
    let mut chars = rest.chars();
    let drive = chars.next()?.is_ascii_alphabetic() && chars.next() == Some(':');
    let after = chars.next();
    (drive && matches!(after, None | Some('/' | '\\'))).then_some(rest)
}

/// `urllib.parse.unquote`: `%XX` escapes decoded as UTF-8 (invalid
/// sequences become U+FFFD).
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit()))
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        if let (b'%', Some(value)) = (b, hex) {
            out.push(value);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether `url` is relative or has one of the safe schemes (for images,
/// also a `data:` URL of a raster image). Browsers ignore tabs and
/// newlines in URLs and leading control characters and spaces, so these
/// do not hide a scheme.
fn is_safe_url(url: &str, image: bool) -> bool {
    let url: String = url
        .trim_start_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let Some(colon) = url.find(':') else {
        return true;
    };
    let scheme = url.get(..colon).unwrap_or_default();
    let is_scheme = scheme
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    if !is_scheme {
        // A colon after a path, query or fragment: a relative URL.
        return true;
    }
    let scheme = scheme.to_ascii_lowercase();
    if SAFE_URL_SCHEMES.contains(&scheme.as_str()) {
        return true;
    }
    let rest = url
        .get(colon + 1..)
        .unwrap_or_default()
        .to_ascii_lowercase();
    image
        && scheme == "data"
        && ["image/png", "image/gif", "image/jpeg", "image/webp"]
            .iter()
            .any(|t| rest.starts_with(&format!("{t};")) || rest.starts_with(&format!("{t},")))
}

/// docutils' `in_word_wrap_point` (`.+\W\W.+|[-?].+`) searched in a token
/// of a literal: whether it could break badly.
fn has_wrap_point(token: &[char]) -> bool {
    let n = token.len();
    let non_word = |c: char| !is_py_word(c);
    let pair = (1..n.saturating_sub(2)).any(|i| {
        token.get(i).is_some_and(|&c| non_word(c)) && token.get(i + 1).is_some_and(|&c| non_word(c))
    });
    pair || token
        .iter()
        .take(n.saturating_sub(1))
        .any(|&c| c == '-' || c == '?')
}

pub(super) struct Translator<'a> {
    doc: &'a Document,
    opts: &'a HtmlOptions,
    body: Pieces,
    body_prefix: Vec<Piece>,
    body_pre_docinfo: Vec<Piece>,
    body_suffix: Vec<Piece>,
    docinfo: Vec<Piece>,
    footer: Vec<Piece>,
    header: Vec<Piece>,
    html_title: Vec<Piece>,
    html_subtitle: Vec<Piece>,
    title: Vec<Piece>,
    subtitle: Vec<Piece>,
    meta: Vec<Piece>,
    head: Vec<Piece>,
    /// The script element of `MathJax`, once math needs it.
    math_header: Option<String>,
    /// The writer's messages not written yet (docutils' `messages`): the
    /// node each is about, its level (2 or 3) and its text.
    messages: Vec<(NodeId, u8, String)>,
    /// Reads the images to embed.
    files: Option<&'a dyn FileResolver>,
    context: Vec<Ctx>,
    section_level: usize,
    compact_simple: bool,
    in_document_title: usize,
    in_mailto: bool,
    /// Sphinx's `protect_literal_text`: the depth of literals whose words
    /// are kept from breaking.
    protect_literal: usize,
    /// The open parameter lists of signatures.
    params: Vec<ParamList>,
    /// Sphinx's `_table_row_indices`: the rows of the open tables.
    table_rows: Vec<usize>,
    colspecs: Vec<NodeId>,
    /// The `stub` flags of the columns of each table group.
    stubs: IdMap<Vec<bool>>,
    /// The current column of each table row.
    columns: IdMap<usize>,
    /// The tag of elements whose tag the visit chose (docutils'
    /// `node.html5tagname`).
    tagnames: IdMap<String>,
    /// Classes docutils' translator changed.
    classes: IdMap<Vec<String>>,
    /// Ids docutils' translator added (a field's ids go to its name).
    extra_ids: IdMap<Vec<String>>,
}

/// A map from node ids, which are looked up for every node.
// Node ids are not chosen by the document, so they need no seeded hashes.
#[allow(clippy::disallowed_types)]
type IdMap<V> = std::collections::HashMap<NodeId, V, BuildHasherDefault<IdHasher>>;

/// A hasher for node ids. They are numbers the parser gives the nodes one
/// after the other, which the input cannot choose, so they need none of
/// the protection of the standard hasher against colliding keys, and
/// multiplying spreads them over the table.
#[derive(Default)]
struct IdHasher(u64);

impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64((self.0 << 8) | u64::from(b));
        }
    }

    fn write_u32(&mut self, n: u32) {
        self.write_u64(u64::from(n));
    }

    fn write_u64(&mut self, n: u64) {
        // 2^64 divided by the golden ratio.
        self.0 = (self.0 ^ n).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
}

impl<'a> Translator<'a> {
    /// Lets the translator read images to embed through `files`.
    pub(super) fn with_files(mut self, files: Option<&'a dyn FileResolver>) -> Self {
        self.files = files;
        self
    }

    pub(super) fn new(doc: &'a Document, opts: &'a HtmlOptions) -> Self {
        Translator {
            doc,
            opts,
            body: Pieces::default(),
            body_prefix: vec!["</head>\n<body>\n".into()],
            body_pre_docinfo: Vec::new(),
            body_suffix: vec!["</body>\n</html>\n".into()],
            docinfo: Vec::new(),
            footer: Vec::new(),
            header: Vec::new(),
            html_title: Vec::new(),
            html_subtitle: Vec::new(),
            title: Vec::new(),
            subtitle: Vec::new(),
            meta: vec![
                "<meta charset=\"utf-8\" />\n".into(),
                format!(
                    "<meta name=\"generator\" content=\"rstx {}: {}\" />\n",
                    env!("CARGO_PKG_VERSION"),
                    env!("CARGO_PKG_REPOSITORY")
                )
                .into(),
                "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\" />\n"
                    .into(),
            ],
            head: Vec::new(),
            math_header: None,
            messages: Vec::new(),
            files: None,
            context: Vec::new(),
            section_level: 0,
            compact_simple: false,
            in_document_title: 0,
            in_mailto: false,
            protect_literal: 0,
            params: Vec::new(),
            table_rows: Vec::new(),
            colspecs: Vec::new(),
            stubs: IdMap::default(),
            columns: IdMap::default(),
            tagnames: IdMap::default(),
            classes: IdMap::default(),
            extra_ids: IdMap::default(),
        }
    }

    /// Walks the tree (docutils' `walkabout`, with an explicit stack) and
    /// assembles the parts (`depart_document`).
    pub(super) fn run(mut self) -> Parts {
        let root = self.doc.root();
        self.walk(root);
        self.assemble(root)
    }

    /// The HTML of node `id` and its descendants alone, as docutils'
    /// translator writes them into the body.
    pub(super) fn run_node(mut self, id: NodeId) -> String {
        self.walk(id);
        self.body.text
    }

    /// docutils' `walkabout` from `start`, with an explicit stack.
    fn walk(&mut self, start: NodeId) {
        let mut stack = vec![(start, false)];
        while let Some((id, leaving)) = stack.pop() {
            if leaving {
                self.depart(id);
                continue;
            }
            match self.visit(id) {
                Flow::Continue => {
                    stack.push((id, true));
                    // The children, last first, so that the first is visited
                    // first.
                    let mut child = self.node(id).and_then(Node::last_child);
                    while let Some(c) = child {
                        stack.push((c, false));
                        child = self.node(c).and_then(Node::prev_sibling);
                    }
                }
                Flow::SkipChildren => stack.push((id, true)),
                Flow::SkipNode => {}
            }
        }
    }

    /// `depart_document` and the template: the parts of the document.
    fn assemble(mut self, root: NodeId) -> Parts {
        let main = self.starttag(Some(root), "main", "\n", false, Tag::default());
        self.body_prefix.push(main.into());
        self.body_suffix.insert(0, "</main>\n".into());
        // `depart_document` and the template.
        let mut head_prefix: Vec<Piece> = Vec::new();
        if self.opts.xml_declaration {
            head_prefix.push("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n".into());
        }
        let lang = self.doc.language_code();
        head_prefix.push("<!DOCTYPE html>\n".into());
        head_prefix.push(
            format!(
                "<html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"{lang}\" lang=\"{lang}\">\n<head>\n"
            )
            .into(),
        );
        let mut head = self.meta.clone();
        head.append(&mut self.head);
        if self.meta.iter().any(|m| m.contains("name=\"dcterms.")) {
            head.push("<link rel=\"schema.dcterms\" href=\"http://purl.org/dc/terms/\"/>".into());
        }
        head.extend(self.math_header.take().map(Piece::from));
        let stylesheet: Vec<Piece> = self
            .opts
            .stylesheets
            .iter()
            .map(|s| match s {
                Stylesheet::Link(url) => {
                    format!(
                        "<link rel=\"stylesheet\" href=\"{}\" type=\"text/css\" />\n",
                        encode(url)
                    )
                }
                Stylesheet::Embed(css) => format!("<style type=\"text/css\">\n\n{css}\n</style>\n"),
            })
            .map(Piece::from)
            .collect();
        // Each part is joined once, and copied into the whole page and
        // `html_body` (the body is usually most of the page, and an
        // embedded stylesheet a large part of the rest).
        let head_prefix = head_prefix.concat();
        let head = head.concat();
        let stylesheet = stylesheet.concat();
        let body_prefix = self.body_prefix.concat();
        let body_pre_docinfo = self.body_pre_docinfo.concat();
        let docinfo = self.docinfo.concat();
        let body = std::mem::take(&mut self.body.text);
        let body_suffix = self.body_suffix.concat();
        let template = [
            &head_prefix,
            &head,
            &stylesheet,
            &body_prefix,
            &body_pre_docinfo,
            &docinfo,
            &body,
            &body_suffix,
        ];
        let mut whole = String::with_capacity(template.iter().map(|p| p.len() + 1).sum());
        for part in template {
            whole.push_str(part.trim_end_matches('\n'));
            whole.push('\n');
        }
        // `html_body` lacks the first piece of `body_prefix` (`</head>` and
        // `<body>`) and the last of `body_suffix` (`</body>` and `</html>`).
        let first = self.body_prefix.first().map_or(0, |p| p.len());
        let last = self.body_suffix.last().map_or(0, |p| p.len());
        let html_body = [
            body_prefix.get(first..).unwrap_or_default(),
            &body_pre_docinfo,
            &docinfo,
            &body,
            body_suffix
                .get(..body_suffix.len().saturating_sub(last))
                .unwrap_or_default(),
        ]
        .concat();
        Parts {
            whole,
            head_prefix,
            head,
            stylesheet,
            body_prefix,
            body_pre_docinfo,
            body_suffix,
            html_body,
            body,
            html_title: self.html_title.concat(),
            html_subtitle: self.html_subtitle.concat(),
            title: self.title.concat(),
            subtitle: self.subtitle.concat(),
            docinfo,
            header: self.header.concat(),
            footer: self.footer.concat(),
            meta: self.meta.concat(),
        }
    }

    // ---- tree access ----

    fn node(&self, id: NodeId) -> Option<&'a Node> {
        self.doc.get(id)
    }

    fn kind(&self, id: Option<NodeId>) -> Option<NodeKind> {
        id.and_then(|id| self.doc.get(id)).map(Node::kind)
    }

    fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).and_then(Node::parent)
    }

    fn list(&self, id: NodeId, name: &str) -> &'a [String] {
        match self.node(id).and_then(|n| n.attr(name)) {
            Some(AttrValue::List(items)) => items,
            _ => &[],
        }
    }

    /// The node's classes, as docutils' translator left them.
    fn classes_of(&self, id: NodeId) -> &[String] {
        match self.classes.get(&id) {
            Some(classes) => classes,
            None => self.list(id, "classes"),
        }
    }

    /// A copy of [`Translator::classes_of`], to change.
    fn node_classes(&self, id: NodeId) -> Vec<String> {
        self.classes_of(id).to_vec()
    }

    fn has_class(&self, id: Option<NodeId>, class: &str) -> bool {
        id.is_some_and(|id| self.classes_of(id).iter().any(|c| c == class))
    }

    /// `str()` of an attribute's value, if it has one.
    fn attr(&self, id: NodeId, name: &str) -> Option<String> {
        Some(match self.node(id)?.attr(name)? {
            AttrValue::Str(s) => s.clone(),
            AttrValue::Int(n) => n.to_string(),
            AttrValue::Bool(b) => if *b { "True" } else { "False" }.to_owned(),
            AttrValue::List(items) => format!("{items:?}"),
            _ => return None,
        })
    }

    fn has_attr(&self, id: NodeId, name: &str) -> bool {
        self.node(id).and_then(|n| n.attr(name)).is_some()
    }

    fn children(&self, id: NodeId) -> Vec<NodeId> {
        self.doc.children(id).collect()
    }

    fn previous_sibling(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).and_then(Node::prev_sibling)
    }

    fn next_sibling(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).and_then(Node::next_sibling)
    }

    /// docutils' `astext()`.
    fn astext(&self, id: NodeId) -> String {
        let Some(node) = self.node(id) else {
            return String::new();
        };
        match node.kind() {
            NodeKind::Text => node.text().unwrap_or_default().to_owned(),
            NodeKind::Image => self.attr(id, "alt").unwrap_or_default(),
            kind => {
                let sep = if is_text_element(kind) { "" } else { "\n\n" };
                let texts: Vec<String> = self.doc.children(id).map(|c| self.astext(c)).collect();
                texts.join(sep)
            }
        }
    }

    // ---- output helpers ----

    fn push(&mut self, s: impl AsRef<str>) {
        self.body.push(s.as_ref());
    }

    /// docutils' `attval`.
    fn attval(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        self.push_attval(&mut out, text);
        out
    }

    /// Appends docutils' `attval` of `text` to `out`.
    fn push_attval(&self, out: &mut String, text: &str) {
        let whitespace = ['\n', '\r', '\t', '\u{b}', '\u{c}'];
        let cloak = self.in_mailto && self.opts.cloak_email_addresses;
        if cloak || text.bytes().any(|b| matches!(b, b'\t'..=b'\r')) {
            let encoded = encode(&text.replace(whitespace, " "));
            if cloak {
                out.push_str(
                    &encoded
                        .replace("%40", "&#37;&#52;&#48;")
                        .replace('.', "&#46;"),
                );
            } else {
                out.push_str(&encoded);
            }
        } else {
            push_encoded(out, text);
        }
    }

    /// docutils' `starttag` (with `empty` for `emptytag`). `node` gives
    /// the ids and classes; `None` stands for a new node without them.
    fn starttag(
        &self,
        node: Option<NodeId>,
        tagname: &str,
        suffix: &str,
        empty: bool,
        tag: Tag,
    ) -> String {
        // Room for most tags, so that the string rarely grows.
        let mut out = String::with_capacity(64 + tagname.len() + suffix.len());
        self.write_starttag(&mut out, node, tagname, suffix, empty, tag);
        out
    }

    /// Appends [`Translator::starttag`]'s tag to `out`.
    ///
    /// Writers make a start tag for most nodes, so the tag is written
    /// directly from the node's and `tag`'s names, classes and ids, without
    /// collecting them first.
    fn write_starttag(
        &self,
        out: &mut String,
        node: Option<NodeId>,
        tagname: &str,
        suffix: &str,
        empty: bool,
        mut tag: Tag,
    ) {
        let kind = self.kind(node);
        // The classes before the node's are taken as they are; the node's
        // and those after it only once, without `language-` ones (the
        // first gives the `lang` attribute) and empty ones.
        let mut classes: Few<'_> = tag.classes.iter().map(|c| &**c).collect();
        let mut language = None;
        let node_classes = node.map_or(&[][..], |id| self.classes_of(id));
        let later = node_classes
            .iter()
            .map(String::as_str)
            .chain(tag.class.split_whitespace());
        for class in later {
            if let Some(lang) = class.strip_prefix("language-") {
                language = language.or(Some(lang));
            } else if !class.trim().is_empty() && !classes.contains(class) {
                classes.push(class);
            }
        }
        // docutils' writer drops the classes that choose a table's column
        // widths.
        if kind == Some(NodeKind::Table) {
            classes
                .retain(|c| !matches!(c, "colwidths-auto" | "colwidths-given" | "colwidths-grid"));
        }
        let node_ids = node.map_or(&[][..], |id| self.list(id, "ids"));
        let extra_ids = node
            .and_then(|id| self.extra_ids.get(&id))
            .map_or(&[][..], Vec::as_slice);
        let mut ids = node_ids
            .iter()
            .map(String::as_str)
            .chain(extra_ids.iter().map(String::as_str))
            .chain(tag.ids.iter().map(|id| &**id));
        let first_id = ids.next();
        // The other ids become empty spans.
        let spans = |out: &mut String, ids: &mut dyn Iterator<Item = &str>| {
            for id in ids {
                out.push_str("<span id=\"");
                out.push_str(id);
                out.push_str("\"></span>");
            }
        };
        let before = empty
            || matches!(
                kind,
                Some(
                    NodeKind::BulletList
                        | NodeKind::DefinitionList
                        | NodeKind::EnumeratedList
                        | NodeKind::FieldList
                        | NodeKind::OptionList
                        | NodeKind::Docinfo
                        | NodeKind::Table
                )
            );
        if before {
            spans(out, &mut ids);
        }
        out.push('<');
        out.push_str(tagname);
        // The attributes sorted by name, as docutils sorts them; the
        // tag's own come before `class`, `id` and `lang` of the same name.
        tag.atts.sort_by(|a, b| a.0.cmp(&b.0));
        let class = (!classes.is_empty()).then_some(Extra::Class);
        let id = first_id.map(Extra::Value);
        let lang = language.map(Extra::Value);
        let mut extras = [("class", class), ("id", id), ("lang", lang)]
            .into_iter()
            .filter_map(|(name, value)| Some((name, value?)))
            .peekable();
        let write_extra = |out: &mut String, (name, value): (&str, Extra<'_>)| {
            out.push(' ');
            out.push_str(name);
            out.push_str("=\"");
            match value {
                Extra::Class => {
                    for (i, class) in classes.iter().enumerate() {
                        if i > 0 {
                            out.push(' ');
                        }
                        self.push_attval(out, class);
                    }
                }
                Extra::Value(value) => self.push_attval(out, value),
            }
            out.push('"');
        };
        for (name, value) in &tag.atts {
            while let Some(extra) = extras.next_if(|&(extra, _)| extra < &**name) {
                write_extra(out, extra);
            }
            out.push(' ');
            out.push_str(name);
            out.push_str("=\"");
            self.push_attval(out, value);
            out.push('"');
        }
        for extra in extras {
            write_extra(out, extra);
        }
        if empty {
            out.push_str(" /");
        }
        out.push('>');
        out.push_str(suffix);
        if !before {
            spans(out, &mut ids);
        }
    }

    // Taking the tag by value lets the many callers build it in the call.
    #[allow(clippy::needless_pass_by_value)]
    fn start(&self, id: NodeId, tagname: &str, suffix: &str, tag: Tag) -> String {
        self.starttag(Some(id), tagname, suffix, false, tag)
    }

    /// `url`, or an empty URL if it is not safe and the output must be.
    fn url(&self, url: String, image: bool) -> String {
        if self.opts.safe && !is_safe_url(&url, image) {
            String::new()
        } else {
            url
        }
    }

    fn label(&self, key: &str) -> String {
        self.doc.label(key).unwrap_or(key).to_owned()
    }

    // ---- compact lists ----

    /// docutils' `is_compactable`.
    fn is_compactable(&self, id: NodeId) -> bool {
        if self.has_class(Some(id), "compact") {
            return true;
        }
        if self.has_class(Some(id), "open") {
            return false;
        }
        let kind = self.kind(Some(id));
        if matches!(kind, Some(NodeKind::FieldList | NodeKind::DefinitionList))
            && !self.opts.compact_field_lists
        {
            return false;
        }
        if matches!(kind, Some(NodeKind::EnumeratedList | NodeKind::BulletList))
            && !self.opts.compact_lists
        {
            return false;
        }
        if self.has_class(self.parent(id), "contents") {
            return true;
        }
        self.is_simple_list(id)
    }

    /// docutils' `SimpleListChecker`: whether the list's items contain
    /// nothing but a paragraph, a simple list, or a paragraph and a
    /// simple list.
    fn is_simple_list(&self, id: NodeId) -> bool {
        use NodeKind as K;
        let mut stack = vec![id];
        while let Some(node) = stack.pop() {
            let Some(kind) = self.kind(Some(node)) else {
                continue;
            };
            // Whether to look at the children; `None`: not a simple list.
            let descend = match kind {
                K::Text
                | K::Paragraph
                | K::Author
                | K::Copyright
                | K::Date
                | K::Organization
                | K::Status
                | K::Term
                | K::FieldName
                | K::Comment
                | K::SubstitutionDefinition
                | K::Target
                | K::Pending => Some(false),
                K::BulletList
                | K::EnumeratedList
                | K::Docinfo
                | K::Contact
                | K::DefinitionList
                | K::DefinitionListItem
                | K::Classifier
                | K::FieldList
                | K::Field => Some(true),
                K::ListItem
                | K::Authors
                | K::Address
                | K::Version
                | K::Definition
                | K::FieldBody => {
                    let mut children: Vec<NodeId> = self
                        .children(node)
                        .into_iter()
                        .filter(|&c| !self.kind(Some(c)).is_some_and(is_invisible))
                        .collect();
                    let first_paragraph =
                        self.kind(children.first().copied()) == Some(K::Paragraph);
                    let last_list = matches!(
                        self.kind(children.last().copied()),
                        Some(K::BulletList | K::EnumeratedList | K::FieldList)
                    );
                    if first_paragraph && last_list {
                        children.pop();
                    }
                    // An item holds at most one block (besides that list).
                    (children.len() <= 1).then_some(true)
                }
                _ => None,
            };
            let Some(descend) = descend else {
                return false;
            };
            if descend {
                let children = self.children(node);
                stack.extend(children.into_iter().rev());
            }
        }
        true
    }

    // ---- docinfo ----

    /// docutils' `visit_docinfo_item`.
    fn docinfo_item(&mut self, id: NodeId, name: &str, meta: bool) {
        if meta {
            let content = self.attval(&self.astext(id));
            self.meta
                .push(format!("<meta name=\"{name}\" content=\"{content}\" />\n").into());
        }
        let label = self.label(name);
        self.push(format!(
            "<dt class=\"{name}\">{label}<span class=\"colon\">:</span></dt>\n"
        ));
        let tag = self.start(id, "dd", "", Tag::class(name));
        self.push(tag);
    }

    // ---- visitor ----

    #[allow(clippy::too_many_lines)]
    fn visit(&mut self, id: NodeId) -> Flow {
        use NodeKind as K;
        let Some(kind) = self.kind(Some(id)) else {
            return Flow::SkipNode;
        };
        if kind == K::Document {
            let source = self.attr(id, "source").unwrap_or_default();
            let basename = source.rsplit('/').next().unwrap_or_default().to_owned();
            let title = self
                .attr(id, "title")
                .filter(|t| !t.is_empty())
                .or(Some(basename).filter(|b| !b.is_empty()))
                .unwrap_or_else(|| "untitled Docutils document".to_owned());
            self.head
                .push(format!("<title>{}</title>\n", encode(&title)).into());
            return Flow::Continue;
        }
        let parent = self.parent(id);
        let parent_kind = self.kind(parent);
        if let Some(name) = specific_admonition(kind) {
            // As after docutils' `Admonitions` transform: a generic
            // admonition with the name as class and the label as title.
            let mut classes = self.node_classes(id);
            classes.push(name.to_owned());
            self.classes.insert(id, classes);
            let tagname = if self.sphinx() { "div" } else { "aside" };
            let tag = self.start(id, tagname, "\n", Tag::classes(["admonition"]));
            let label = encode(&self.label(name));
            self.push(tag);
            self.push(format!("<p class=\"admonition-title\">{label}</p>\n"));
            return Flow::Continue;
        }
        match kind {
            K::Text if self.protect_literal > 0 => {
                let encoded = encode(self.node(id).and_then(Node::text).unwrap_or_default());
                self.push(protect_literal_text(&encoded));
            }
            K::Text => {
                let mut encoded = encode(self.node(id).and_then(Node::text).unwrap_or_default());
                if self.in_mailto && self.opts.cloak_email_addresses {
                    encoded = encoded
                        .replace("&#64;", "<span>&#64;</span>")
                        .replace('.', "<span>&#46;</span>");
                }
                self.push(encoded);
            }
            K::Abbreviation | K::Acronym => {
                // Sphinx's `abbr` role gives the explanation.
                let mut tag = Tag::default();
                if let Some(explanation) = self.attr(id, "explanation") {
                    tag = tag.att("title", explanation);
                }
                let tag = self.start(id, "abbr", "", tag);
                self.push(tag);
            }
            K::Address => {
                self.docinfo_item(id, "address", false);
                let tag = self.start(id, "pre", "", Tag::class("address"));
                self.push(tag);
            }
            K::Admonition => {
                let tagname = if self.sphinx() { "div" } else { "aside" };
                let tag = self.start(id, tagname, "\n", Tag::classes(["admonition"]));
                self.push(tag);
            }
            K::Attribution => {
                let (prefix, suffix) = match self.opts.attribution {
                    Attribution::Dash => ("\u{2014}", ""),
                    Attribution::Parentheses => ("(", ")"),
                    Attribution::None => ("", ""),
                };
                self.context.push(Ctx::Text(suffix.into()));
                let tag = self.start(id, "p", prefix, Tag::class("attribution"));
                self.push(tag);
            }
            K::Author => {
                if parent_kind != Some(K::Authors) {
                    self.docinfo_item(id, "author", true);
                }
                self.push("<p>");
            }
            K::Authors => {
                self.docinfo_item(id, "authors", false);
                for author in self.children(id) {
                    let content = self.attval(&self.astext(author));
                    self.meta
                        .push(format!("<meta name=\"author\" content=\"{content}\" />\n").into());
                }
            }
            K::BlockQuote => {
                let tag = self.start(id, "blockquote", "\n", Tag::default());
                self.push(tag);
                if self.sphinx() {
                    self.push("<div>");
                }
            }
            K::BulletList => {
                let old = self.compact_simple;
                self.context.push(Ctx::Compact(old));
                self.compact_simple = self.is_compactable(id);
                let class = if self.compact_simple && !old {
                    "simple"
                } else {
                    ""
                };
                let tag = self.start(id, "ul", "\n", Tag::class(class));
                self.push(tag);
            }
            K::Caption if self.is_code_wrapper(parent) => {
                self.push("<div class=\"code-block-caption\">");
                let tag = self.start(id, "span", "", Tag::class("caption-text"));
                self.push(tag);
            }
            K::Caption => {
                if parent_kind == Some(K::Figure) {
                    let tag = self.start(id, "figcaption", "\n", Tag::default());
                    self.push(tag);
                }
                self.push("<p>");
                if self.sphinx() && parent_kind == Some(K::Figure) {
                    self.push("<span class=\"caption-text\">");
                }
            }
            K::Citation => {
                if self.kind(self.previous_sibling(id)) != Some(K::Citation) {
                    self.push("<div role=\"list\" class=\"citation-list\">\n");
                }
                let tag = self.start(
                    id,
                    "div",
                    "\n",
                    Tag::classes(["citation"]).att("role", "doc-biblioentry"),
                );
                self.push(tag);
            }
            K::CitationReference => {
                let href = format!("#{}", self.attr(id, "refid").unwrap_or_default());
                let tag = Tag::classes(["citation-reference"])
                    .att("href", href)
                    .att("role", "doc-biblioref");
                let tag = self.start(id, "a", "[", tag);
                self.push(tag);
            }
            K::Classifier => {
                let tag = self.start(id, "span", "", Tag::class("classifier"));
                self.push(tag);
            }
            K::Colspec => {
                self.colspecs.push(id);
                let stub = self
                    .node(id)
                    .and_then(|n| n.attr("stub"))
                    .is_some_and(|v| match v {
                        AttrValue::Int(n) => *n != 0,
                        AttrValue::Bool(b) => *b,
                        AttrValue::Str(s) => !s.is_empty(),
                        _ => false,
                    });
                if let Some(tgroup) = parent {
                    self.stubs.entry(tgroup).or_default().push(stub);
                }
            }
            K::Comment if self.sphinx() => return Flow::SkipNode,
            K::Comment => {
                let text = self.astext(id);
                let mut escaped = String::with_capacity(text.len());
                let mut chars = text.chars().peekable();
                while let Some(c) = chars.next() {
                    escaped.push(c);
                    if c == '-' && chars.peek() == Some(&'-') {
                        escaped.push(' ');
                    }
                }
                self.push(format!("<!-- {escaped} -->\n"));
                return Flow::SkipNode;
            }
            K::Compound => {
                let tag = self.start(id, "div", "\n", Tag::class("compound"));
                self.push(tag);
            }
            // Sphinx's elements, as its `HTML5Translator` writes them.
            K::VersionModified => {
                let class = self.attr(id, "type").unwrap_or_default();
                let tag = self.start(id, "div", "\n", Tag::class(&class));
                self.push(tag);
            }
            K::Seealso => {
                let tag = self.start(id, "div", "\n", Tag::class("admonition seealso"));
                self.push(tag);
                self.push("<p class=\"admonition-title\">See also</p>\n");
            }
            K::Centered => {
                let tag = self.start(id, "p", "\n", Tag::class("centered"));
                self.push(tag);
                self.push("<strong>");
            }
            K::Container => {
                let mut classes = self.node_classes(id);
                let tags: Vec<String> = classes
                    .iter()
                    .filter(|c| *c == "ins" || *c == "del")
                    .cloned()
                    .collect();
                let tagname = if let [tagname] = tags.as_slice() {
                    if let Some(i) = classes.iter().position(|c| c == tagname) {
                        classes.remove(i);
                    }
                    self.classes.insert(id, classes);
                    tagname.clone()
                } else {
                    "div".to_owned()
                };
                let tag = self.start(id, &tagname, "\n", Tag::class("docutils container"));
                self.push(tag);
                self.tagnames.insert(id, tagname);
            }
            K::Contact => self.docinfo_item(id, "contact", false),
            K::Copyright | K::Date => {
                let (name, meta) = if kind == K::Copyright {
                    ("copyright", "dcterms.rights")
                } else {
                    ("date", "dcterms.date")
                };
                self.docinfo_item(id, name, false);
                let content = self.attval(&self.astext(id));
                self.meta
                    .push(format!("<meta name=\"{meta}\" content=\"{content}\" />\n").into());
            }
            K::Definition => {
                if !self.has_class(parent.and_then(|p| self.parent(p)), "details") {
                    let tag = self.start(id, "dd", "", Tag::default());
                    self.push(tag);
                }
            }
            K::DefinitionList => {
                let tag = if self.has_class(Some(id), "details") {
                    self.start(id, "div", "\n", Tag::default())
                } else {
                    let classes: &[&str] = if self.is_compactable(id) {
                        &["simple"]
                    } else {
                        &[]
                    };
                    self.start(id, "dl", "\n", Tag::classes(classes.iter().copied()))
                };
                self.push(tag);
            }
            K::DefinitionListItem => {
                if self.has_class(parent, "details") {
                    let mut tag = Tag::default();
                    if self.has_class(parent, "open") {
                        tag = tag.att("open", "open");
                    }
                    let tag = self.start(id, "details", "\n", tag);
                    self.push(tag);
                }
            }
            K::Description | K::DescContent => {
                let tag = self.start(id, "dd", "", Tag::default());
                self.push(tag);
            }
            K::Docinfo => {
                self.context.push(Ctx::Index(self.body.len()));
                let mut classes = vec!["docinfo"];
                if self.is_compactable(id) {
                    classes.push("simple");
                }
                let tag = self.start(id, "dl", "\n", Tag::classes(classes));
                self.push(tag);
            }
            K::DoctestBlock => {
                let tag = self.start(id, "pre", "", Tag::classes(["code", "python", "doctest"]));
                self.push(tag);
            }
            // Sphinx writes its literal emphasis and manual pages as
            // emphasis, its literal strong as strong.
            K::Emphasis | K::LiteralEmphasis | K::Manpage => {
                let tag = self.start(id, "em", "", Tag::default());
                self.push(tag);
            }
            K::Entry => {
                let row = parent;
                let section = row.and_then(|r| self.parent(r));
                let tgroup = section.and_then(|s| self.parent(s));
                let mut classes = Vec::new();
                if self.kind(section) == Some(K::Thead) {
                    classes.push("head");
                }
                let column = row.and_then(|r| self.columns.get(&r).copied()).unwrap_or(0);
                let stub = tgroup
                    .and_then(|t| self.stubs.get(&t))
                    .and_then(|s| s.get(column).copied())
                    .unwrap_or(false);
                if stub {
                    classes.push("stub");
                }
                let tagname = if classes.is_empty() { "td" } else { "th" };
                let mut tag = Tag::classes(classes);
                let mut next_column = column + 1;
                if let Some(rows) = self.int(id, "morerows") {
                    tag = tag.att("rowspan", (rows + 1).to_string());
                }
                if let Some(cols) = self.int(id, "morecols") {
                    tag = tag.att("colspan", (cols + 1).to_string());
                    next_column += usize::try_from(cols).unwrap_or(0);
                }
                if let Some(row) = row {
                    self.columns.insert(row, next_column);
                }
                let tag = self.start(id, tagname, "", tag);
                self.push(tag);
                self.context
                    .push(Ctx::Text(format!("</{tagname}>\n").into()));
            }
            K::EnumeratedList => {
                let mut tag = Tag::default();
                if let Some(enumtype) = self.attr(id, "enumtype") {
                    tag.classes.push(enumtype.into());
                }
                if self.is_compactable(id) {
                    tag.classes.push("simple".into());
                }
                if let Some(start) = self.attr(id, "start") {
                    tag = tag.att("start", start);
                }
                let tag = self.start(id, "ol", "\n", tag);
                self.push(tag);
            }
            K::FieldList => {
                let mut classes = self.node_classes(id);
                let mut tag = Tag::default();
                if let Some(i) = classes.iter().position(|c| c.starts_with("field-indent-")) {
                    let value = classes
                        .get(i)
                        .and_then(|c| c.strip_prefix("field-indent-"))
                        .unwrap_or_default();
                    if let Some(indent) = length_or_percentage_or_unitless(value, "px") {
                        tag = tag.att("style", format!("--field-indent: {indent};"));
                        classes.remove(i);
                    }
                }
                classes.push("field-list".to_owned());
                self.classes.insert(id, classes);
                if self.is_compactable(id)
                    && let Some(classes) = self.classes.get_mut(&id)
                {
                    classes.push("simple".to_owned());
                }
                let tag = self.start(id, "dl", "\n", tag);
                self.push(tag);
            }
            K::Field => {
                let ids = self.list(id, "ids").to_vec();
                for child in self.children(id) {
                    if self.kind(Some(child)) == Some(K::FieldName) {
                        self.extra_ids
                            .entry(child)
                            .or_default()
                            .extend(ids.iter().cloned());
                    }
                }
            }
            K::FieldName | K::FieldBody => {
                // docutils passes the field's classes, which `starttag`
                // extends with the element's own.
                let mut field_classes = parent.map(|p| self.node_classes(p)).unwrap_or_default();
                // Sphinx numbers the fields of a field list.
                if self.sphinx()
                    && let Some(field) = parent
                    && self.kind(self.parent(field)) == Some(K::FieldList)
                {
                    let mut number = 1;
                    let mut sibling = self.previous_sibling(field);
                    while let Some(s) = sibling {
                        if self.kind(Some(s)) == Some(K::Field) {
                            number += 1;
                        }
                        sibling = self.previous_sibling(s);
                    }
                    let class = if number % 2 == 0 {
                        "field-even"
                    } else {
                        "field-odd"
                    };
                    if !field_classes.iter().any(|c| c == class) {
                        field_classes.push(class.to_owned());
                    }
                }
                for class in self.node_classes(id) {
                    if class.starts_with("language-")
                        || class.trim().is_empty()
                        || field_classes.contains(&class)
                    {
                        continue;
                    }
                    field_classes.push(class);
                }
                let tag = Tag {
                    classes: field_classes.iter().map(|c| c.clone().into()).collect(),
                    ..Tag::default()
                };
                let tagname = if kind == K::FieldName { "dt" } else { "dd" };
                let tag = self.start(id, tagname, "", tag);
                if let Some(p) = parent {
                    self.classes.insert(p, field_classes);
                }
                self.push(tag);
                if kind == K::FieldBody && self.doc.children(id).next().is_none() {
                    self.push("<p></p>");
                }
            }
            K::Figure => {
                let mut tag = Tag::default();
                if let Some(width) = self.attr(id, "width") {
                    tag = tag.att("style", format!("width: {width}"));
                }
                let align = self.attr(id, "align").filter(|a| !a.is_empty());
                let align = align.or_else(|| self.sphinx().then(|| "default".to_owned()));
                if let Some(align) = align {
                    tag.class = format!("align-{align}").into();
                }
                let tag = self.start(id, "figure", "\n", tag);
                self.push(tag);
            }
            K::Footer | K::Header => self.context.push(Ctx::Index(self.body.len())),
            K::Footnote => {
                let style = self.opts.footnote_references.name();
                if self.kind(self.previous_sibling(id)) != Some(K::Footnote) {
                    self.push(format!("<aside class=\"footnote-list {style}\">\n"));
                }
                let tag = Tag::classes(["footnote", style]).att("role", "doc-footnote");
                let tag = self.start(id, "aside", "\n", tag);
                self.push(tag);
            }
            K::FootnoteReference => {
                let href = format!("#{}", self.attr(id, "refid").unwrap_or_default());
                let style = self.opts.footnote_references.name();
                let tag = Tag::classes([style])
                    .att("role", "doc-noteref")
                    .att("href", href);
                let tag = self.start(id, "a", "", tag);
                self.push(tag);
                self.push("<span class=\"fn-bracket\">[</span>");
            }
            K::Generated => {
                if self.has_class(Some(id), "sectnum") {
                    let text = self.astext(id);
                    let sectnum = encode(text.trim_end_matches('\u{a0}'));
                    self.push(format!("<span class=\"sectnum\">{sectnum} </span>"));
                    return Flow::SkipNode;
                }
            }
            K::Image => self.visit_image(id, parent),
            K::Inline => self.visit_inline(id, parent),
            K::Label => {
                self.push("<span class=\"label\">");
                self.push("<span class=\"fn-bracket\">[</span>");
                let backrefs = self.backrefs(parent);
                if let [backref] = backrefs.as_slice() {
                    self.push(format!("<a role=\"doc-backlink\" href=\"#{backref}\">"));
                }
            }
            K::Legend => {
                if self.kind(self.previous_sibling(id)) != Some(K::Caption) {
                    self.push("<figcaption>\n");
                }
                let tag = self.start(id, "div", "\n", Tag::class("legend"));
                self.push(tag);
            }
            K::Line => {
                let tag = self.start(id, "div", "", Tag::class("line"));
                self.push(tag);
                if self.doc.children(id).next().is_none() {
                    self.push("<br />");
                }
            }
            K::LineBlock => {
                let tag = self.start(id, "div", "\n", Tag::class("line-block"));
                self.push(tag);
            }
            K::ListItem => {
                let tag = self.start(id, "li", "", Tag::default());
                self.push(tag);
            }
            // Sphinx's code roles with a language, highlighted.
            K::Literal
                if self.sphinx()
                    && self.doc.syntax_highlight() != SyntaxHighlight::None
                    && !self.has_class(Some(id), "kbd")
                    && self.has_class(Some(id), "code")
                    && self.attr(id, "language").is_some_and(|l| !l.is_empty()) =>
            {
                self.visit_highlighted_literal(id);
                return Flow::SkipNode;
            }
            K::Literal if self.sphinx() => {
                let kbd = self.has_class(Some(id), "kbd");
                let tagname = if kbd { "kbd" } else { "code" };
                let tag = self.start(id, tagname, "", Tag::class("docutils literal notranslate"));
                self.push(tag);
                if !kbd {
                    self.protect_literal += 1;
                }
            }
            K::Literal => return self.visit_literal(id, parent_kind),
            // Sphinx's code blocks (with a language) as its writer makes
            // them, without highlighting; parsed literals as docutils'.
            K::LiteralBlock
                if self.has_attr(id, "language")
                    && self
                        .children(id)
                        .iter()
                        .all(|&c| self.kind(Some(c)) == Some(K::Text)) =>
            {
                self.visit_code_block(id);
                return Flow::SkipNode;
            }
            K::LiteralBlock => {
                let tag = self.start(id, "pre", "", Tag::class("literal-block"));
                self.push(tag);
                if self.has_class(Some(id), "code") {
                    self.push("<code>");
                }
            }
            K::Math | K::MathBlock if self.sphinx() => {
                self.visit_sphinx_math(id, kind == K::MathBlock);
                return Flow::SkipChildren;
            }
            K::Math | K::MathBlock => {
                self.visit_math(id, kind == K::MathBlock);
                return Flow::SkipChildren;
            }
            K::Meta => {
                if self.opts.safe && self.has_attr(id, "http-equiv") {
                    return Flow::SkipNode;
                }
                let mut atts: Vec<(Cow<'_, str>, Cow<'_, str>)> = Vec::new();
                if let Some(node) = self.node(id) {
                    for attr in node.attrs() {
                        if matches!(
                            attr.name.as_str(),
                            "ids" | "classes" | "names" | "dupnames" | "backrefs"
                        ) {
                            continue;
                        }
                        if let Some(value) = self.attr(id, &attr.name) {
                            atts.push((attr.name.as_str().into(), value.into()));
                        }
                    }
                }
                if let Some(lang) = self.attr(id, "lang") {
                    atts.push(("xml:lang".into(), lang.into()));
                }
                let tag = Tag {
                    atts,
                    ..Tag::default()
                };
                let tag = self.starttag(Some(id), "meta", "\n", true, tag);
                self.meta.push(tag.into());
            }
            K::Option => {
                let tag = self.start(id, "span", "", Tag::class("option"));
                self.push(tag);
            }
            K::OptionArgument => {
                let delimiter = self.attr(id, "delimiter").unwrap_or_else(|| " ".to_owned());
                self.push(delimiter);
                let tag = self.start(id, "var", "", Tag::default());
                self.push(tag);
            }
            K::OptionGroup => {
                let tag = self.start(id, "dt", "", Tag::default());
                self.push(tag);
                self.push("<kbd>");
            }
            K::OptionList => {
                let tag = self.start(id, "dl", "\n", Tag::class("option-list"));
                self.push(tag);
            }
            K::Organization => self.docinfo_item(id, "organization", false),
            K::Revision => self.docinfo_item(id, "revision", false),
            K::Status => self.docinfo_item(id, "status", false),
            K::Version => self.docinfo_item(id, "version", false),
            K::Paragraph => {
                let tag = self.start(id, "p", "", Tag::default());
                self.push(tag);
            }
            K::Problematic => {
                if let Some(refid) = self.attr(id, "refid") {
                    self.push(format!("<a href=\"#{refid}\">"));
                    self.context.push(Ctx::Text("</a>".into()));
                } else {
                    self.context.push(Ctx::Text(Piece::Borrowed("")));
                }
                let tag = self.start(id, "span", "", Tag::class("problematic"));
                self.push(tag);
            }
            K::Raw => {
                let format = self.attr(id, "format").unwrap_or_default();
                if format.split_whitespace().any(|f| f == "html") {
                    let tagname = if parent_kind.is_some_and(is_text_element) {
                        "span"
                    } else {
                        "div"
                    };
                    let classes = !self.classes_of(id).is_empty();
                    if classes {
                        let tag = self.start(id, tagname, "", Tag::default());
                        self.push(tag);
                    }
                    let text = self.astext(id);
                    self.push(text);
                    if classes {
                        self.push(format!("</{tagname}>"));
                    }
                }
                return Flow::SkipNode;
            }
            // Sphinx's references (with `internal`), as its writer makes
            // them: the classes after the node's, `#` for an empty URI.
            K::Reference if self.node(id).and_then(|n| n.attr("internal")).is_some() => {
                let internal = matches!(
                    self.node(id).and_then(|n| n.attr("internal")),
                    Some(AttrValue::Bool(true))
                ) || !self.has_attr(id, "refuri");
                let class = if internal {
                    "reference internal"
                } else {
                    "reference external"
                };
                let href = match self.attr(id, "refuri") {
                    Some(uri) if uri.is_empty() => "#".to_owned(),
                    Some(uri) => self.url(uri, false),
                    None => format!("#{}", self.attr(id, "refid").unwrap_or_default()),
                };
                let mut tag = Tag::class(class).att("href", href);
                if let Some(title) = self.attr(id, "reftitle") {
                    tag = tag.att("title", title);
                }
                let suffix = if parent_kind.is_some_and(is_text_element) {
                    ""
                } else {
                    "\n"
                };
                let tag = self.start(id, "a", suffix, tag);
                self.push(tag);
            }
            K::Reference => {
                let mut tag = Tag::classes(["reference"]);
                if let Some(mut uri) = self.attr(id, "refuri").map(|u| self.url(u, false)) {
                    if self.opts.cloak_email_addresses && uri.starts_with("mailto:") {
                        uri = uri.replace('@', "%40");
                        self.in_mailto = true;
                    }
                    tag = tag.att("href", uri);
                    tag.classes.push("external".into());
                } else {
                    let href = format!("#{}", self.attr(id, "refid").unwrap_or_default());
                    tag = tag.att("href", href);
                    tag.classes.push("internal".into());
                }
                let children = self.children(id);
                if let [only] = children.as_slice()
                    && self.kind(Some(*only)) == Some(K::Image)
                {
                    tag.classes.push("image-reference".into());
                }
                let suffix = if parent_kind.is_some_and(is_text_element) {
                    ""
                } else {
                    "\n"
                };
                let tag = self.start(id, "a", suffix, tag);
                self.push(tag);
            }
            K::Row => {
                let mut tag = Tag::default();
                if self.sphinx()
                    && let Some(rows) = self.table_rows.last_mut()
                {
                    *rows += 1;
                    tag = Tag::class(if *rows % 2 == 0 {
                        "row-even"
                    } else {
                        "row-odd"
                    });
                }
                let tag = self.start(id, "tr", "", tag);
                self.push(tag);
                self.columns.insert(id, 0);
            }
            K::Rubric => {
                // Sphinx's rubrics may be headings.
                let tagname = match self.int(id, "heading-level") {
                    Some(level @ 1..=6) if self.sphinx() => format!("h{level}"),
                    _ => "p".to_owned(),
                };
                let tag = self.start(id, &tagname, "", Tag::class("rubric"));
                self.push(tag);
            }
            K::Section => {
                self.section_level += 1;
                let tag = self.start(id, "section", "\n", Tag::default());
                self.push(tag);
            }
            K::Sidebar => {
                let tag = self.start(id, "aside", "\n", Tag::class("sidebar"));
                self.push(tag);
            }
            K::Strong | K::LiteralStrong => {
                let tag = self.start(id, "strong", "", Tag::default());
                self.push(tag);
            }
            K::Subscript => {
                let tag = self.start(id, "sub", "", Tag::default());
                self.push(tag);
            }
            K::Superscript => {
                let tag = self.start(id, "sup", "", Tag::default());
                self.push(tag);
            }
            // Sphinx's index entries are not shown.
            K::SubstitutionDefinition | K::Pending | K::Index | K::TabularColSpec | K::Toctree => {
                return Flow::SkipNode;
            }
            K::Hlist => self.push("<table class=\"hlist\"><tr>"),
            // Sphinx's object descriptions, with the signature as text.
            K::Desc => {
                let tag = self.start(id, "dl", "\n", Tag::default());
                self.push(tag);
            }
            K::DescSignature => {
                let tag = self.start(id, "dt", "\n", Tag::default());
                self.push(tag);
                if self.sphinx() {
                    self.protect_literal += 1;
                }
            }

            K::Hlistcol => self.push("<td>"),
            K::Productionlist => {
                let tag = self.start(id, "pre", "\n", Tag::default());
                self.push(tag);
            }
            K::DescParameterlist | K::DescTypeParameterList => {
                let (parameter, open) = if kind == K::DescParameterlist {
                    (K::DescParameter, "(")
                } else {
                    (K::DescTypeParameter, "[")
                };
                let required: Vec<bool> = self
                    .children(id)
                    .into_iter()
                    .map(|c| self.kind(Some(c)) == Some(parameter))
                    .collect();
                self.params.push(ParamList {
                    first: true,
                    optional: 0,
                    required_left: required.iter().filter(|&&r| r).count(),
                    required,
                    group: 0,
                });
                self.push(format!("<span class=\"sig-paren\">{open}</span>"));
            }
            K::DescParameter | K::DescTypeParameter => {
                let mut separator = false;
                if let Some(list) = self.params.last_mut() {
                    if list.first {
                        list.first = false;
                    } else if list.required_left == 0 {
                        separator = true;
                    }
                    if list.optional == 0 {
                        list.required_left = list.required_left.saturating_sub(1);
                    }
                }
                if separator {
                    self.push(", ");
                }
                if !self.has_attr(id, "noemph") {
                    self.push("<em class=\"sig-param\">");
                }
            }
            K::DescOptional => {
                if let Some(list) = self.params.last_mut() {
                    list.optional += 1;
                }
                self.push("<span class=\"optional\">[</span>");
            }
            K::DescReturns => self.push(
                " <span class=\"sig-return\"><span class=\"sig-return-icon\">&#x2192;</span> \
                 <span class=\"sig-return-typehint\">",
            ),
            K::DescName
            | K::DescAddname
            | K::DescInline
            | K::DescSigSpace
            | K::DescSigName
            | K::DescSigOperator
            | K::DescSigPunctuation
            | K::DescSigKeyword
            | K::DescSigKeywordType
            | K::DescSigLiteralNumber
            | K::DescSigLiteralString
            | K::DescSigLiteralChar => {
                let tag = self.start(id, "span", "", Tag::default());
                self.push(tag);
            }
            K::DescAnnotation => {
                let tag = self.start(id, "span", "", Tag::class("property"));
                self.push(tag);
            }
            K::Subtitle => {
                let class = match parent_kind {
                    Some(K::Sidebar) => "sidebar-subtitle",
                    Some(K::Document) => {
                        self.in_document_title = self.body.len() + 1;
                        "subtitle"
                    }
                    _ => "section-subtitle",
                };
                let tag = self.start(id, "p", "", Tag::classes([class]));
                self.push(tag);
            }
            K::SystemMessage => self.visit_system_message(id),
            K::Table => {
                let classes = self
                    .opts
                    .table_style
                    .iter()
                    .flat_map(|s| {
                        s.replace(',', " ")
                            .split_whitespace()
                            .map(|c| Cow::Owned(c.to_owned()))
                            .collect::<Vec<_>>()
                    })
                    .collect();
                let mut tag = Tag {
                    classes,
                    ..Tag::default()
                };
                if self.sphinx() {
                    tag.classes.insert(0, "docutils".into());
                    let align = self
                        .attr(id, "align")
                        .unwrap_or_else(|| "default".to_owned());
                    tag.classes.push(format!("align-{align}").into());
                    self.table_rows.push(0);
                } else if let Some(align) = self.attr(id, "align") {
                    tag.classes.push(format!("align-{align}").into());
                }
                if let Some(mut width) = self.attr(id, "width") {
                    if width
                        .chars()
                        .last()
                        .is_some_and(|c| c.is_ascii_digit() || c == '.')
                    {
                        width.push_str("px");
                    }
                    tag = tag.att("style", format!("width: {width};"));
                }
                let tag = self.start(id, "table", "\n", tag);
                self.push(tag);
            }
            K::Target => {
                if ["refuri", "refid", "refname"]
                    .iter()
                    .all(|a| !self.has_attr(id, a))
                {
                    let tag = self.start(id, "span", "", Tag::class("target"));
                    self.push(tag);
                    self.context.push(Ctx::Text("</span>".into()));
                } else {
                    self.context.push(Ctx::Text(Piece::Borrowed("")));
                }
            }
            K::Tbody | K::Thead => {
                let tagname = if kind == K::Tbody { "tbody" } else { "thead" };
                let tag = self.start(id, tagname, "\n", Tag::default());
                self.push(tag);
            }
            K::Term => {
                let dli = parent;
                let tag = if self.has_class(dli.and_then(|d| self.parent(d)), "details") {
                    self.start(id, "summary", "", Tag::default())
                } else {
                    let tag = Tag {
                        classes: dli.map_or_else(Vec::new, |d| {
                            self.classes_of(d)
                                .iter()
                                .map(|c| c.as_str().into())
                                .collect()
                        }),
                        ids: dli.map_or_else(Vec::new, |d| {
                            self.list(d, "ids")
                                .iter()
                                .map(|c| c.as_str().into())
                                .collect()
                        }),
                        ..Tag::default()
                    };
                    self.start(id, "dt", "", tag)
                };
                self.push(tag);
            }
            K::Tgroup => {
                self.colspecs.clear();
                self.stubs.insert(id, Vec::new());
            }
            K::Title => self.visit_title(id, parent, parent_kind),
            K::TitleReference => {
                let tag = self.start(id, "cite", "", Tag::default());
                self.push(tag);
            }
            K::Topic => {
                let mut tag = Tag::classes(["topic"]);
                let tagname = if self.has_class(Some(id), "contents") {
                    tag.classes.clear();
                    if parent_kind == Some(K::Document) {
                        tag = tag.att("role", "doc-toc");
                        if let Some(first) = self.body_prefix.first_mut() {
                            *first = Piece::Borrowed("</head>\n<body class=\"with-toc\">\n");
                        }
                    }
                    "nav"
                } else if self.has_class(Some(id), "abstract") {
                    tag = tag.att("role", "doc-abstract");
                    "div"
                } else if self.has_class(Some(id), "dedication") {
                    tag = tag.att("role", "doc-dedication");
                    "div"
                } else {
                    "aside"
                };
                let tag = self.start(id, tagname, "\n", tag);
                self.push(tag);
                self.tagnames.insert(id, tagname.to_owned());
            }
            K::Transition => {
                let tag = self.starttag(Some(id), "hr", "\n", true, Tag::class("docutils"));
                self.push(tag);
            }
            // Elements without markup of their own (the document, its
            // decoration, option list items and strings, generic nodes)
            // show their content, as do substitution references, which are
            // gone after the transforms.
            _ => {}
        }
        Flow::Continue
    }

    /// Whether the writer writes Sphinx's HTML.
    fn sphinx(&self) -> bool {
        self.opts.flavor == HtmlFlavor::Sphinx
    }

    /// Sphinx's `add_permalink_ref`: a link to the first id of `node`, if it
    /// has one.
    fn permalink(&self, node: Option<NodeId>, title: &str) -> String {
        node.and_then(|n| self.list(n, "ids").first())
            .map(|id| {
                let href = self.attval(id);
                format!("<a class=\"headerlink\" href=\"#{href}\" title=\"{title}\">\u{b6}</a>")
            })
            .unwrap_or_default()
    }

    /// Whether `id` is the container of a Sphinx code block with a
    /// caption.
    fn is_code_wrapper(&self, id: Option<NodeId>) -> bool {
        id.is_some_and(|id| {
            self.kind(Some(id)) == Some(NodeKind::Container)
                && matches!(
                    self.node(id).and_then(|n| n.attr("literal_block")),
                    Some(AttrValue::Bool(true))
                )
        })
    }

    /// A Sphinx code block: the code as Pygments writes it, with line
    /// numbers and emphasised lines, in Sphinx's `highlight-LANGUAGE`
    /// container. With the document's `syntax_highlight` on, the code is
    /// highlighted as Sphinx highlights it (always with Pygments' short
    /// classes, which Sphinx's style sheets use); else it is written as
    /// for a lexer without tokens.
    fn visit_code_block(&mut self, id: NodeId) {
        let language = self.attr(id, "language").unwrap_or_default();
        let class = format!("highlight-{language} notranslate");
        let mut out = self.start(id, "div", "", Tag::class(&class));
        out.push_str("<div class=\"highlight\"><pre><span></span>");
        let text = self.astext(id);
        let args = self.attr(id, "highlight_args").unwrap_or_default();
        let hl_lines: Vec<i64> = python_list_after(&args, "'hl_lines': [");
        let start = python_int_after(&args, "'linenostart': ").unwrap_or(1);
        let linenos = matches!(
            self.node(id).and_then(|n| n.attr("linenos")),
            Some(AttrValue::Bool(true))
        );
        if self.doc.syntax_highlight() != SyntaxHighlight::None {
            let force = matches!(
                self.node(id).and_then(|n| n.attr("force")),
                Some(AttrValue::Bool(true))
            );
            let (tokens, _) = sphinx_highlight(&text, &language, force);
            let lines = pygments::format_lines(&tokens);
            out.push_str(&pygments::number_and_emphasise(
                lines, linenos, start, &hl_lines,
            ));
            out.push_str("</pre></div>\n</div>\n");
            self.push(out);
            return;
        }
        // Pygments' lexers strip leading and trailing newlines, except
        // those Sphinx makes itself (`lexer_classes`, with `stripnl`
        // off), which only end the last line.
        let keeps_newlines = matches!(
            language.as_str(),
            "py" | "python"
                | "py3"
                | "python3"
                | "default"
                | "pycon"
                | "pycon3"
                | "none"
                | "rest"
                | "c"
        );
        let code = if keeps_newlines {
            text.strip_suffix('\n').unwrap_or(&text)
        } else {
            text.trim_matches('\n')
        };
        let lines: Vec<&str> = code.split('\n').collect();
        let count = i64::try_from(lines.len()).unwrap_or(i64::MAX);
        let width = start.saturating_add(count - 1).to_string().len();
        let emphasis = pygments::emphasised(&hl_lines, lines.len());
        for ((number, line), emphasised) in (1_i64..).zip(&lines).zip(emphasis) {
            let mut html = String::new();
            if linenos {
                let lineno = start.saturating_add(number - 1);
                let _ = write!(html, "<span class=\"linenos\">{lineno:>width$}</span>");
            }
            push_pygments_escaped(&mut html, line);
            html.push('\n');
            if emphasised {
                html = format!("<span class=\"hll\">{html}</span>");
            }
            out.push_str(&html);
        }
        out.push_str("</pre></div>\n</div>\n");
        self.push(out);
    }

    /// A Sphinx code role with a language, highlighted as Sphinx's
    /// `visit_literal` highlights it: Pygments' lines without a `<pre>`,
    /// stripped of whitespace at the start and the end.
    fn visit_highlighted_literal(&mut self, id: NodeId) {
        let language = self.attr(id, "language").unwrap_or_default();
        let class = format!("docutils literal highlight highlight-{language}");
        let mut out = self.start(id, "code", "", Tag::class(&class));
        let (tokens, _) = sphinx_highlight(&self.astext(id), &language, false);
        let html: String = pygments::format_lines(&tokens).concat();
        out.push_str(strip(&html));
        out.push_str("</code>");
        self.push(out);
    }

    fn int(&self, id: NodeId, name: &str) -> Option<i64> {
        match self.node(id)?.attr(name)? {
            AttrValue::Int(n) => Some(*n),
            AttrValue::Str(s) => s.parse().ok(),
            _ => None,
        }
    }

    /// The backrefs of a footnote or citation, if backlinks are on.
    fn backrefs(&self, id: Option<NodeId>) -> Vec<String> {
        if !self.opts.footnote_backlinks {
            return Vec::new();
        }
        id.map(|id| self.list(id, "backrefs").to_vec())
            .unwrap_or_default()
    }

    fn visit_image(&mut self, id: NodeId, parent: Option<NodeId>) {
        let node_uri = self.attr(id, "uri").unwrap_or_default();
        let alt = self.attr(id, "alt").unwrap_or_else(|| node_uri.clone());
        let mut uri = self.url(node_uri.clone(), true);
        let mime = mime_type(&node_uri);
        let mut tag = Tag::default();
        let (size, declarations) = self.image_size(id, &node_uri, mime);
        for (dimension, value) in ["width", "height"].into_iter().zip(&size) {
            if let Some(value) = value {
                tag = tag.att(dimension, value.clone());
            }
        }
        let style = (!declarations.is_empty()).then(|| declarations.join(" "));
        if let Some(style) = &style {
            tag = tag.att("style", style.clone());
        }
        let align = self.attr(id, "align").map(|a| format!("align-{a}"));
        if let Some(align) = &align {
            tag.classes.push(align.clone().into());
        }
        let video = is_video(mime);
        let loading = if video {
            "link"
        } else if self.opts.embed_images {
            "embed"
        } else if self.opts.lazy_images {
            "lazy"
        } else {
            "link"
        };
        let loading = self
            .attr(id, "loading")
            .unwrap_or_else(|| loading.to_owned());
        // An embedded SVG image, as it is written.
        let mut svg = None;
        if loading == "lazy" {
            tag = tag.att("loading", "lazy");
        } else if loading == "embed" {
            let size = Prepare {
                style: style.as_deref(),
                width: size[0].as_deref(),
                height: size[1].as_deref(),
                classes: align.map(|a| vec![a]),
                alt: None,
            };
            match self.embed_image(id, &node_uri, mime, size) {
                Embedded::Not => {}
                Embedded::Svg(text) => svg = Some(text),
                Embedded::Uri(data) => uri = data,
            }
        }
        let parent_kind = self.kind(parent);
        let grandparent_kind = self.kind(parent.and_then(|p| self.parent(p)));
        let block = !parent_kind.is_some_and(is_text_element)
            || (parent_kind == Some(NodeKind::Reference)
                && !grandparent_kind.is_some_and(is_text_element));
        let suffix = if block { "\n" } else { "" };
        let element = if video {
            tag = tag.att("title", alt.clone());
            let mut classes = self.node_classes(id);
            if let Some(i) = classes.iter().position(|c| c == "controls") {
                classes.remove(i);
                self.classes.insert(id, classes);
                tag = tag.att("controls", "controls");
            }
            let start = self.start(id, "video", suffix, tag.att("src", uri));
            // docutils writes the URI and text of the fallback link as
            // they are, which lets them inject markup.
            let link = self.url(node_uri, true);
            let (link, alt) = (self.attval(&link), encode(&alt));
            format!("{start}<a href=\"{link}\">{alt}</a>{suffix}</video>{suffix}")
        } else if let Some(svg) = svg {
            format!("{svg}{suffix}")
        } else {
            let tag = tag.att("alt", alt).att("src", uri);
            self.starttag(Some(id), "img", suffix, true, tag)
        };
        self.push(element);
        if block {
            self.report_messages(id);
        }
    }

    /// The embedded image `id` at `uri`: an SVG image as `<svg>`, with the
    /// attributes of `image` (whose `classes` are those of its alignment)
    /// and the node's, else a `data:` URL; or nothing, with an error.
    fn embed_image(
        &mut self,
        id: NodeId,
        uri: &str,
        mime: Option<&str>,
        image: Prepare<'_>,
    ) -> Embedded {
        match self.read_image(uri, mime) {
            Err(message) => {
                let message = format!("Cannot embed image \"{uri}\":\n  {message}");
                self.messages.push((id, 3, message));
                Embedded::Not
            }
            Ok(Image::Svg(text)) if !self.opts.safe => {
                let classes = self.node_classes(id);
                let alt = self.attr(id, "alt");
                let prepare = Prepare {
                    classes: (image.classes.is_some() || !classes.is_empty()).then(|| {
                        classes
                            .into_iter()
                            .chain(image.classes.into_iter().flatten())
                            .collect()
                    }),
                    alt: alt.as_deref(),
                    ..image
                };
                match super::svg::parse(&text) {
                    Ok(mut svg) => {
                        svg.prepare(&prepare);
                        Embedded::Svg(svg.to_xml())
                    }
                    Err(error) => {
                        let message = format!("Cannot parse SVG image \"{uri}\":\n  {error}");
                        self.messages.push((id, 3, message));
                        Embedded::Svg(text)
                    }
                }
            }
            // Safe output keeps the scripts an SVG image may have from
            // running: browsers do not run those of an `<img>`.
            Ok(Image::Svg(text)) => Embedded::Uri(format!(
                "data:image/svg+xml;base64,{}",
                super::svg::base64(text.as_bytes())
            )),
            Ok(Image::Data(data)) => Embedded::Uri(format!(
                "data:{};base64,{}",
                mime.unwrap_or("None"),
                super::svg::base64(&data)
            )),
        }
    }

    /// docutils' `image_size`: the width and height of image `id` at
    /// `uri`, scaled, as `<img>` attributes (those without unit) and CSS
    /// declarations, with the missing ones of a scaled image read from its
    /// file.
    fn image_size(
        &mut self,
        id: NodeId,
        uri: &str,
        mime: Option<&str>,
    ) -> ([Option<String>; 2], Vec<String>) {
        let scale = self.int(id, "scale").map_or(1.0, |s| {
            f64::from(i32::try_from(s).unwrap_or(i32::MAX)) / 100.0
        });
        let mut measures = ["width", "height"].map(|dimension| {
            let measure = self.attr(id, dimension)?;
            parse_measure(&measure).map(|(value, unit)| (value, unit.to_owned()))
        });
        let scaled = self.node(id).is_some_and(|n| n.attr("scale").is_some());
        if scaled
            && measures.iter().any(Option::is_none)
            && let Some((width, height)) = self.read_size(id, uri, mime)
        {
            for (measure, value) in measures.iter_mut().zip([width, height]) {
                measure.get_or_insert((f64::from(value), String::new()));
            }
        }
        let (mut size, mut declarations) = ([None, None], Vec::new());
        for ((dimension, measure), unitless) in
            ["width", "height"].into_iter().zip(measures).zip(&mut size)
        {
            let Some((value, unit)) = measure else {
                continue;
            };
            let value = value * scale;
            if unit.is_empty() {
                *unitless = Some(format!("{}", py_round(value)));
            } else {
                declarations.push(format!("{dimension}: {}{unit};", format_g(value)));
            }
        }
        (size, declarations)
    }

    /// The size of image `id` at `uri`, as docutils' `read_size_with_PIL`
    /// reads it, or nothing, with a warning.
    fn read_size(&mut self, id: NodeId, uri: &str, mime: Option<&str>) -> Option<(u32, u32)> {
        let mut problems = Vec::new();
        if is_video(mime) {
            problems.push("PIL cannot read video images.".to_owned());
        }
        if self.files.is_none() {
            problems.push("Reading external files disabled.".to_owned());
        }
        if problems.is_empty() {
            let size = self.read_file(uri).and_then(|(path, data)| {
                super::imagesize::size(&data).ok_or_else(|| {
                    let path = rstx_core::__private::repr(&path);
                    format!("cannot identify image file {path}")
                })
            });
            match size {
                Ok(size) => return Some(size),
                Err(message) => problems.push(message),
            }
        }
        let mut lines = vec![
            "Cannot scale image!".to_owned(),
            format!("Could not get size from \"{uri}\":"),
        ];
        lines.extend(problems);
        self.messages.push((id, 2, lines.join("\n  ")));
        None
    }

    /// The path and bytes of the file at `uri`, read through the host's
    /// resolver (docutils' `uri2path` and reading), or the message why it
    /// cannot be read.
    fn read_file(&self, uri: &str) -> Result<(String, Vec<u8>), String> {
        let path = uri_to_path(uri)?;
        let mut request = FileRequest::new(&path, "image");
        request.max_bytes = rstx_core::Limits::default().max_input_bytes;
        let data = match self.files {
            Some(files) => files.read(&request),
            None => Err(rstx_core::FileError::NotAllowed),
        }
        .map_err(|e| rstx_core::__private::file_error_message(&e, &path))?;
        Ok((path, data))
    }

    /// The image at `uri` to embed, or the message why it cannot be read.
    fn read_image(&self, uri: &str, mime: Option<&str>) -> Result<Image, String> {
        let (_, data) = self.read_file(uri)?;
        if mime == Some("image/svg+xml") {
            super::svg::decode(&data).map(Image::Svg)
        } else {
            Ok(Image::Data(data))
        }
    }

    fn visit_inline(&mut self, id: NodeId, parent: Option<NodeId>) {
        let mut classes = self.node_classes(id);
        let parent_kind = self.kind(parent);
        let in_code = (parent_kind == Some(NodeKind::LiteralBlock)
            && self.has_class(parent, "code"))
            || (parent_kind == Some(NodeKind::Literal)
                && parent
                    .and_then(|p| self.tagnames.get(&p))
                    .is_some_and(|t| t == "code"));
        let mut tagname = "span".to_owned();
        if in_code {
            if classes == ["ln"] {
                // Line numbers are not part of the code.
                if self.body.last().is_some_and(|l| l == "<code>") {
                    self.body.pop();
                } else {
                    self.push("</code>");
                }
                "small".clone_into(&mut tagname);
            }
        } else if let Some(i) = classes
            .iter()
            .position(|c| INLINE_TAGS.contains(&c.as_str()))
        {
            tagname = classes.remove(i);
            self.classes.insert(id, classes);
        }
        let tag = self.start(id, &tagname, "", Tag::default());
        self.push(tag);
        self.tagnames.insert(id, tagname);
    }

    fn visit_literal(&mut self, id: NodeId, parent_kind: Option<NodeKind>) -> Flow {
        let mut classes = self.node_classes(id);
        let mut tagname = "span".to_owned();
        if let Some(i) = classes
            .iter()
            .position(|c| INLINE_TAGS.contains(&c.as_str()))
        {
            tagname = classes.remove(i);
            self.classes.insert(id, classes);
        }
        if tagname == "code" {
            let tag = self.start(id, "code", "", Tag::default());
            self.push(tag);
            self.tagnames.insert(id, tagname);
            return Flow::Continue;
        }
        let tag = self.start(id, &tagname, "", Tag::class("docutils literal"));
        self.push(tag);
        let mut text = self.astext(id);
        if parent_kind != Some(NodeKind::LiteralBlock) {
            text = text.replace('\n', " ");
        }
        // `words_and_spaces`: runs of non-space characters, runs of spaces,
        // and newlines.
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        while let Some(&c) = chars.get(i) {
            let len = if c == '\n' {
                1
            } else if c == ' ' {
                chars.iter().skip(i).take_while(|&&c| c == ' ').count()
            } else {
                chars
                    .iter()
                    .skip(i)
                    .take_while(|&&c| c != ' ' && c != '\n')
                    .count()
            };
            let token = chars.get(i..i + len).unwrap_or_default();
            let word: String = token.iter().collect();
            if !word.trim().is_empty() && has_wrap_point(token) {
                self.push(format!("<span class=\"pre\">{}</span>", encode(&word)));
            } else {
                self.push(encode(&word));
            }
            i += len;
        }
        self.push(format!("</{tagname}>"));
        Flow::SkipNode
    }

    /// docutils' `visit_math`.
    fn visit_math(&mut self, id: NodeId, block: bool) {
        let code = translate_uni2tex(&self.astext(id));
        let (code, tags, class) = match &self.opts.math_output {
            MathOutput::Latex => (encode(&code), ("tt", "pre"), "math"),
            MathOutput::MathMl => match super::mathml::tex2mathml(&code, block) {
                Ok(mathml) => (mathml, ("", "div"), ""),
                Err(error) => {
                    self.messages.push((id, 2, error.0));
                    (
                        encode(&self.astext(id)),
                        ("span", "pre"),
                        "math problematic",
                    )
                }
            },
            MathOutput::MathJax { url } => {
                if self.math_header.is_none() {
                    let mut url = url.clone();
                    if !url.contains('?') {
                        url.push_str("?config=TeX-AMS_CHTML");
                    }
                    let url = self.attval(&url);
                    self.math_header = Some(format!(
                        "<script type=\"text/javascript\" src=\"{url}\"></script>\n"
                    ));
                }
                let code = if block {
                    wrap_math_code(&code)
                } else {
                    format!("\\({code}\\)")
                };
                (encode(&code), ("span", "div"), "math")
            }
        };
        let (tagname, suffix) = if block { (tags.1, "\n") } else { (tags.0, "") };
        if tagname.is_empty() {
            self.push(code);
            self.push(suffix);
            return;
        }
        let classes: Vec<&str> = class.split_whitespace().collect();
        let tag = self.start(id, tagname, suffix, Tag::classes(classes));
        self.push(tag);
        self.push(code);
        self.push(suffix);
        self.push(format!("</{tagname}>{suffix}"));
    }

    /// docutils' `report_messages`: writes the writer's messages, after
    /// the block `node`.
    fn report_messages(&mut self, node: NodeId) {
        let parent_kind = self.kind(self.parent(node));
        if matches!(parent_kind, Some(NodeKind::SystemMessage | NodeKind::Entry)) {
            return;
        }
        for (about, level, text) in std::mem::take(&mut self.messages) {
            let (source, line) = rstx_core::__private::source_line(self.doc, about);
            let line = line.map(|l| format!(", line {l}")).unwrap_or_default();
            let level = if level == 3 { "ERROR/3" } else { "WARNING/2" };
            self.push(format!(
                "<aside class=\"system-message\">\n<p class=\"system-message-title\">System Message: {level} (<span class=\"docutils literal\">{}</span>{line})</p>\n<p>{}</p>\n</aside>\n",
                encode(&source),
                encode(&text)
            ));
        }
    }

    /// Math as Sphinx's default renderer, `sphinx.ext.mathjax`, writes it:
    /// inline in `\(...\)`, displayed in `\[...\]` with the number of a
    /// labelled equation before it.
    fn visit_sphinx_math(&mut self, id: NodeId, block: bool) {
        let text = self.astext(id);
        let class = Tag::class("math notranslate nohighlight");
        if !block {
            let tag = self.start(id, "span", "", class);
            self.push(format!("{tag}\\({}\\)</span>", encode(&text)));
            return;
        }
        let mut out = self.start(id, "div", "\n", class);
        let no_wrap = ["no-wrap", "nowrap"].iter().any(|name| {
            matches!(
                self.node(id).and_then(|n| n.attr(name)),
                Some(AttrValue::Bool(true))
            )
        });
        if no_wrap {
            out.push_str(&encode(&text));
            out.push_str("</div>");
            self.push(out);
            return;
        }
        if let Some(number) = self.int(id, "number") {
            let _ = write!(out, "<span class=\"eqno\">({number})");
            if let Some(first) = self.list(id, "ids").first() {
                let href = self.attval(first);
                let _ = write!(
                    out,
                    "<a class=\"headerlink\" href=\"#{href}\" title=\"Link to this equation\">\u{b6}</a>"
                );
            }
            out.push_str("</span>");
        }
        out.push_str("\\[");
        let parts: Vec<&str> = text
            .split("\n\n")
            .filter(|p| !p.trim().is_empty())
            .collect();
        if parts.len() > 1 {
            out.push_str(" \\begin{align}\\begin{aligned}");
        }
        for (i, part) in parts.iter().enumerate() {
            let part = encode(part);
            if part.contains("\\\\") {
                let _ = write!(out, "\\begin{{split}}{part}\\end{{split}}");
            } else {
                out.push_str(&part);
            }
            if i + 1 < parts.len() {
                out.push_str("\\\\");
            }
        }
        if parts.len() > 1 {
            out.push_str("\\end{aligned}\\end{align} ");
        }
        out.push_str("\\]</div>\n");
        self.push(out);
    }

    fn visit_system_message(&mut self, id: NodeId) {
        let tag = self.start(id, "aside", "\n", Tag::class("system-message"));
        self.push(tag);
        self.push("<p class=\"system-message-title\">");
        let backrefs = self.list(id, "backrefs");
        let backref_text = match backrefs {
            [] => String::new(),
            [one] => format!("; <em><a href=\"#{one}\">backlink</a></em>"),
            many => {
                let links: Vec<String> = many
                    .iter()
                    .enumerate()
                    .map(|(i, b)| format!("<a href=\"#{b}\">{}</a>", i + 1))
                    .collect();
                format!("; <em>backlinks: {}</em>", links.join(", "))
            }
        };
        let line = self
            .attr(id, "line")
            .map(|l| format!(", line {l}"))
            .unwrap_or_default();
        let kind = self.attr(id, "type").unwrap_or_default();
        let level = self.attr(id, "level").unwrap_or_default();
        let source = encode(&self.attr(id, "source").unwrap_or_default());
        self.push(format!(
            "System Message: {kind}/{level} (<span class=\"docutils literal\">{source}</span>{line}){backref_text}</p>\n"
        ));
    }

    fn visit_title(&mut self, id: NodeId, parent: Option<NodeId>, parent_kind: Option<NodeKind>) {
        let mut close = "</p>\n".to_owned();
        match parent_kind {
            Some(NodeKind::Topic) => {
                let tag = self.start(id, "p", "", Tag::class("topic-title"));
                self.push(tag);
                if self.opts.toc_backlinks && self.has_class(parent, "contents") {
                    self.push("<a class=\"reference internal\" href=\"#top\">");
                    "</a></p>\n".clone_into(&mut close);
                }
            }
            Some(NodeKind::Sidebar) => {
                let tag = self.start(id, "p", "", Tag::class("sidebar-title"));
                self.push(tag);
            }
            Some(NodeKind::Admonition) => {
                let tag = self.start(id, "p", "", Tag::class("admonition-title"));
                self.push(tag);
            }
            // The caption of Sphinx's table of contents.
            Some(NodeKind::CompactParagraph) => {
                self.push("<p class=\"caption\" role=\"heading\"><span class=\"caption-text\">");
                "</span></p>\n".clone_into(&mut close);
            }
            Some(NodeKind::Table) => {
                let tag = self.start(id, "caption", "", Tag::default());
                self.push(tag);
                "</caption>\n".clone_into(&mut close);
                if self.sphinx() {
                    self.push("<span class=\"caption-text\">");
                    close = format!(
                        "</span>{}</caption>\n",
                        self.permalink(parent, "Link to this table")
                    );
                }
            }
            Some(NodeKind::Document) => {
                let tag = self.start(id, "h1", "", Tag::class("title"));
                self.push(tag);
                "</h1>\n".clone_into(&mut close);
                self.in_document_title = self.body.len();
            }
            _ => {
                let (start, end) = self.section_title_tags(id, parent);
                self.push(start);
                close = end;
            }
        }
        self.context.push(Ctx::Text(close.into()));
    }

    /// docutils' `section_title_tags`: the start and end tags of a
    /// section title.
    fn section_title_tags(&self, id: NodeId, section: Option<NodeId>) -> (String, String) {
        let level = self.section_level + usize::from(self.opts.initial_header_level);
        let level = level.saturating_sub(1);
        let tagname = format!("h{}", level.min(6));
        let mut tag = Tag::default();
        if level > 6 {
            tag = tag.att("aria-level", level.to_string());
        }
        let mut start = self.start(id, &tagname, "", tag);
        let mut close = if let Some(refid) = self.attr(id, "refid") {
            let link = Tag::default()
                .att("class", "toc-backref")
                .att("role", "doc-backlink")
                .att("href", format!("#{refid}"));
            start.push_str(&self.starttag(None, "a", "", false, link));
            format!("</a></{tagname}>\n")
        } else {
            format!("</{tagname}>\n")
        };
        let ids = section.map(|s| self.list(s, "ids")).unwrap_or_default();
        if let Some(last) = ids.last()
            && self.opts.section_self_link
            && self.kind(section) != Some(NodeKind::Document)
        {
            let link = format!(
                "<a class=\"self-link\" title=\"link to this section\" href=\"#{last}\"></a>"
            );
            close = close.replace("</h", &format!("{link}</h"));
        }
        (start, close)
    }

    fn pop_text(&mut self) -> Piece {
        match self.context.pop() {
            Some(Ctx::Text(s)) => s,
            _ => Piece::Borrowed(""),
        }
    }

    fn pop_index(&mut self) -> usize {
        match self.context.pop() {
            Some(Ctx::Index(i)) => i,
            _ => self.body.len(),
        }
    }

    #[allow(clippy::too_many_lines)]
    fn depart(&mut self, id: NodeId) {
        use NodeKind as K;
        let Some(kind) = self.kind(Some(id)) else {
            return;
        };
        let parent = self.parent(id);
        let parent_kind = self.kind(parent);
        if specific_admonition(kind).is_some() {
            self.push(if self.sphinx() {
                "</div>\n"
            } else {
                "</aside>\n"
            });
            return;
        }
        match kind {
            K::Abbreviation | K::Acronym => self.push("</abbr>"),
            K::Address => {
                self.push("\n</pre>\n");
                self.push("</dd>\n");
            }
            K::Attribution => {
                let suffix = self.pop_text();
                self.push(format!("{suffix}</p>\n"));
            }
            K::Author => {
                self.push("</p>");
                if parent_kind == Some(K::Authors) {
                    self.push("\n");
                } else {
                    self.push("</dd>\n");
                }
            }
            K::Authors
            | K::Contact
            | K::Copyright
            | K::Date
            | K::Organization
            | K::Revision
            | K::Status
            | K::Version
            | K::Description
            | K::FieldBody => self.push("</dd>\n"),
            K::BlockQuote if self.sphinx() => self.push("</div></blockquote>\n"),
            K::BlockQuote => self.push("</blockquote>\n"),
            K::BulletList => {
                if let Some(Ctx::Compact(old)) = self.context.pop() {
                    self.compact_simple = old;
                }
                self.push("</ul>\n");
            }
            K::Citation => {
                self.push("</div>\n");
                if self.kind(self.next_sibling(id)) != Some(K::Citation) {
                    self.push("</div>\n");
                }
            }
            K::CitationReference => self.push("]</a>"),
            K::Classifier => {
                self.push("</span>");
                self.depart_term(id, parent);
            }
            K::Colspec => self.depart_colspec(id, parent),
            K::Container | K::Topic => {
                let tagname = self
                    .tagnames
                    .remove(&id)
                    .unwrap_or_else(|| "div".to_owned());
                self.push(format!("</{tagname}>\n"));
            }
            K::Definition => {
                if !self.has_class(parent.and_then(|p| self.parent(p)), "details") {
                    self.push("</dd>\n");
                }
            }
            K::DefinitionList => {
                if self.has_class(Some(id), "details") {
                    self.push("</div>\n");
                } else {
                    self.push("</dl>\n");
                }
            }
            K::DefinitionListItem => {
                if self.has_class(parent, "details") {
                    self.push("</details>\n");
                }
            }
            K::Docinfo => {
                self.push("</dl>\n");
                let start = self.pop_index();
                self.docinfo = self.body.split_off(start.min(self.body.len()));
                self.body.clear();
            }
            K::DoctestBlock => self.push("\n</pre>\n"),
            K::Emphasis | K::LiteralEmphasis | K::Manpage => self.push("</em>"),
            K::EnumeratedList => self.push("</ol>\n"),
            // Sphinx leaves a blank line after a description.
            K::Desc if self.sphinx() => self.push("</dl>\n\n"),
            K::FieldList | K::OptionList | K::Desc => self.push("</dl>\n"),
            K::FieldName => self.push("<span class=\"colon\">:</span></dt>\n"),
            K::Figure => {
                if self.doc.children(id).nth(1).is_some() {
                    self.push("</figcaption>\n");
                }
                self.push("</figure>\n");
            }
            K::Footer => {
                let start = self.pop_index();
                let mut footer = vec![Piece::from(self.start(id, "footer", "\n", Tag::default()))];
                footer.extend(self.body.split_off(start.min(self.body.len())));
                footer.push("</footer>\n".into());
                self.footer.extend(footer.iter().cloned());
                self.body_suffix.splice(0..0, footer);
            }
            K::Header => {
                let start = self.pop_index();
                let mut header = vec![Piece::from(self.start(id, "header", "\n", Tag::default()))];
                header.extend(self.body.split_off(start.min(self.body.len())));
                header.push("</header>\n".into());
                self.header.extend(header.iter().cloned());
                self.body_prefix.extend(header);
            }
            K::Footnote => {
                self.push("</aside>\n");
                if self.kind(self.next_sibling(id)) != Some(K::Footnote) {
                    self.push("</aside>\n");
                }
            }
            K::FootnoteReference => {
                self.push("<span class=\"fn-bracket\">]</span>");
                self.push("</a>");
            }
            K::Literal if self.sphinx() => {
                if self.has_class(Some(id), "kbd") {
                    self.push("</kbd>");
                } else {
                    self.protect_literal = self.protect_literal.saturating_sub(1);
                    self.push("</code>");
                }
            }
            K::Inline | K::Literal => {
                let tagname = self
                    .tagnames
                    .remove(&id)
                    .unwrap_or_else(|| "span".to_owned());
                self.push(format!("</{tagname}>"));
                if tagname == "small"
                    && self.classes_of(id) == ["ln"]
                    && parent_kind == Some(K::LiteralBlock)
                {
                    let number = self.astext(id);
                    self.push(format!("<code data-lineno=\"{number}\">"));
                }
            }
            K::Label => {
                let backrefs = self.backrefs(parent);
                if backrefs.len() == 1 {
                    self.push("</a>");
                }
                self.push("<span class=\"fn-bracket\">]</span></span>\n");
                if backrefs.len() > 1 {
                    let links: Vec<String> = backrefs
                        .iter()
                        .enumerate()
                        .map(|(i, r)| {
                            format!("<a role=\"doc-backlink\" href=\"#{r}\">{}</a>", i + 1)
                        })
                        .collect();
                    self.push(format!(
                        "<span class=\"backrefs\">({})</span>\n",
                        links.join(",")
                    ));
                }
            }
            K::Compound | K::Legend | K::Line | K::LineBlock | K::VersionModified | K::Seealso => {
                self.push("</div>\n");
            }
            K::Centered => self.push("</strong></p>"),
            K::Hlist => self.push("</tr></table>\n"),
            K::DescSignature => {
                if self.sphinx() {
                    self.protect_literal = self.protect_literal.saturating_sub(1);
                }
                if let Some(first) = self.list(id, "ids").first() {
                    let href = self.attval(first);
                    self.push(format!(
                        "<a class=\"headerlink\" href=\"#{href}\" title=\"Link to this definition\">\u{b6}</a>"
                    ));
                }
                self.push("</dt>\n");
            }
            K::DescContent => self.push("</dd>"),
            K::Hlistcol => self.push("</td>"),
            K::Productionlist => self.push("</pre>\n"),
            K::DescName
            | K::DescAddname
            | K::DescAnnotation
            | K::DescInline
            | K::DescSigSpace
            | K::DescSigName
            | K::DescSigOperator
            | K::DescSigPunctuation
            | K::DescSigKeyword
            | K::DescSigKeywordType
            | K::DescSigLiteralNumber
            | K::DescSigLiteralString
            | K::DescSigLiteralChar => {
                self.push("</span>");
            }
            K::DescParameterlist | K::DescTypeParameterList => {
                self.params.pop();
                let close = if kind == K::DescParameterlist {
                    ")"
                } else {
                    "]"
                };
                self.push(format!("<span class=\"sig-paren\">{close}</span>"));
            }
            K::DescParameter | K::DescTypeParameter => {
                if !self.has_attr(id, "noemph") {
                    self.push("</em>");
                }
                let mut separator = false;
                if let Some(list) = self.params.last_mut() {
                    let required = list.required.get(list.group).copied().unwrap_or(false);
                    separator = list.required_left > 0;
                    if required {
                        list.group += 1;
                    }
                }
                if separator {
                    self.push(", ");
                }
            }
            K::DescOptional => {
                if let Some(list) = self.params.last_mut() {
                    list.optional = list.optional.saturating_sub(1);
                    if list.optional == 0 {
                        list.group += 1;
                    }
                }
                self.push("<span class=\"optional\">]</span>");
            }
            K::DescReturns => self.push("</span></span>"),
            K::ListItem => self.push("</li>\n"),
            K::LiteralBlock => {
                if self.has_class(Some(id), "code") {
                    self.push("</code>");
                }
                self.push("</pre>\n");
            }
            K::Option => {
                self.push("</span>");
                if self.kind(self.next_sibling(id)) == Some(K::Option) {
                    self.push(", ");
                }
            }
            K::OptionArgument => self.push("</var>"),
            K::OptionGroup => self.push("</kbd></dt>\n"),
            K::Paragraph => {
                self.push("</p>");
                let only_child = parent.is_some_and(|p| self.doc.children(p).nth(1).is_none());
                if !(matches!(parent_kind, Some(K::ListItem | K::Entry)) && only_child) {
                    self.push("\n");
                    self.report_messages(id);
                }
            }
            K::MathBlock => self.report_messages(id),
            K::Problematic => {
                self.push("</span>");
                let close = self.pop_text();
                self.push(close);
            }
            K::Reference => {
                self.push("</a>");
                if !parent_kind.is_some_and(is_text_element) {
                    self.push("\n");
                }
                self.in_mailto = false;
            }
            K::Row => self.push("</tr>\n"),
            K::Caption if self.is_code_wrapper(parent) => {
                self.push("</span>");
                if let Some(ids) = parent.map(|p| self.list(p, "ids"))
                    && let Some(first) = ids.first()
                {
                    let href = self.attval(first);
                    self.push(format!(
                        "<a class=\"headerlink\" href=\"#{href}\" title=\"Link to this code\">\u{b6}</a>"
                    ));
                }
                self.push("</div>\n");
            }
            K::Caption if self.sphinx() && parent_kind == Some(K::Figure) => {
                let link = self.permalink(parent, "Link to this image");
                self.push(format!("</span>{link}</p>\n"));
            }
            K::Rubric if self.sphinx() => match self.int(id, "heading-level") {
                Some(level @ 1..=6) => self.push(format!("</h{level}>\n")),
                _ => self.push("</p>\n"),
            },
            K::Caption | K::Rubric => self.push("</p>\n"),
            K::Section => {
                self.section_level = self.section_level.saturating_sub(1);
                self.push("</section>\n");
            }
            K::Admonition if self.sphinx() => self.push("</div>\n"),
            K::Admonition | K::Sidebar | K::SystemMessage => self.push("</aside>\n"),
            K::Strong | K::LiteralStrong => self.push("</strong>"),
            K::Subscript => self.push("</sub>"),
            K::Superscript => self.push("</sup>"),
            K::Subtitle => {
                self.push("</p>\n");
                if parent_kind == Some(K::Document) {
                    self.subtitle = self.document_title_content();
                    let body = std::mem::take(&mut self.body).split_off(0);
                    self.html_subtitle.extend(body.iter().cloned());
                    self.body_pre_docinfo.extend(body);
                }
            }
            K::Table => {
                if self.sphinx() {
                    self.table_rows.pop();
                }
                self.push("</table>\n");
                self.report_messages(id);
            }
            K::Entry | K::Target => {
                let close = self.pop_text();
                self.push(close);
            }
            K::Tbody => self.push("</tbody>\n"),
            K::Thead => self.push("</thead>\n"),
            K::Term => self.depart_term(id, parent),
            K::Title => {
                let close = self.pop_text();
                if self.sphinx() && parent_kind == Some(K::Section) {
                    // Sphinx's `depart_title`: a permalink to the section.
                    if close.starts_with("</h") {
                        let link = self.permalink(parent, "Link to this heading");
                        self.push(link);
                    } else if close.starts_with("</a></h")
                        && let Some(first) = parent.and_then(|p| self.list(p, "ids").first())
                    {
                        let href = self.attval(first);
                        self.push(format!(
                            "</a><a class=\"headerlink\" href=\"#{href}\" title=\"Link to this heading\">\u{b6}"
                        ));
                    }
                }
                self.push(close);
                if self.in_document_title > 0 {
                    self.title = self.document_title_content();
                    let body = std::mem::take(&mut self.body).split_off(0);
                    self.html_title.extend(body.iter().cloned());
                    self.body_pre_docinfo.extend(body);
                }
            }
            K::TitleReference => self.push("</cite>"),
            _ => {}
        }
    }

    /// `body[in_document_title:-1]`, the content of the document title or
    /// subtitle; resets `in_document_title`.
    fn document_title_content(&mut self) -> Vec<Piece> {
        let start = std::mem::take(&mut self.in_document_title);
        let end = self.body.len().saturating_sub(1);
        self.body.to_vec(start, end)
    }

    /// docutils' `depart_term` (also called after the last classifier).
    fn depart_term(&mut self, id: NodeId, dli: Option<NodeId>) {
        let mut next = self.next_sibling(id);
        while let Some(sibling) = next {
            if self.kind(Some(sibling)) == Some(NodeKind::Classifier) {
                return;
            }
            next = self.next_sibling(sibling);
        }
        let list = dli.and_then(|d| self.parent(d));
        if self.has_class(list, "details") {
            self.push("</summary>\n");
        } else if self.kind(list.and_then(|l| self.parent(l))) == Some(NodeKind::Glossary) {
            // Sphinx's glossary terms: a permalink, and no line break.
            if let Some(first) = self.list(id, "ids").first() {
                let href = self.attval(first);
                self.push(format!(
                    "<a class=\"headerlink\" href=\"#{href}\" title=\"Link to this term\">\u{b6}</a>"
                ));
            }
            self.push("</dt>");
        } else if self.sphinx() {
            // Sphinx's `depart_term`.
            self.push("</dt>");
        } else {
            self.push("</dt>\n");
        }
    }

    /// docutils' `depart_colspec`: after the last column, a `<colgroup>`
    /// with the column widths, if the table has them.
    fn depart_colspec(&mut self, id: NodeId, tgroup: Option<NodeId>) {
        if self.kind(self.next_sibling(id)) == Some(NodeKind::Colspec) {
            return;
        }
        let table = tgroup.and_then(|t| self.parent(t));
        let grid = self.opts.table_style.join(",").contains("colwidths-grid");
        if self.has_class(table, "colwidths-auto")
            || (!grid && !self.has_class(table, "colwidths-given"))
        {
            return;
        }
        let tag = self.start(id, "colgroup", "\n", Tag::default());
        self.push(tag);
        let widths: Vec<f64> = self.colspecs.iter().map(|&c| self.propwidth(c)).collect();
        let total: f64 = widths.iter().sum();
        for (&colspec, width) in self.colspecs.clone().iter().zip(widths) {
            let percent = width / total * 100.0;
            let tag = Tag::default().att("style", format!("width: {percent:.1}%"));
            let tag = self.starttag(Some(colspec), "col", "\n", true, tag);
            self.push(tag);
        }
        self.push("</colgroup>\n");
    }

    /// docutils' `colspec.propwidth()`.
    fn propwidth(&self, colspec: NodeId) -> f64 {
        match self.node(colspec).and_then(|n| n.attr("colwidth")) {
            Some(AttrValue::Int(n)) => f64::from(i32::try_from(*n).unwrap_or(i32::MAX)),
            Some(AttrValue::Str(s)) => {
                let s = s.strip_suffix('*').unwrap_or(s);
                if s.is_empty() {
                    1.0
                } else {
                    s.parse().unwrap_or(1.0)
                }
            }
            _ => 1.0,
        }
    }
}

/// `code.translate(uni2tex_table)`: Unicode symbols become LaTeX.
fn translate_uni2tex(code: &str) -> String {
    let table = super::uni2tex::UNI2TEX;
    let mut out = String::with_capacity(code.len());
    for c in code.chars() {
        match table.binary_search_by_key(&c, |&(k, _)| k) {
            Ok(i) => out.push_str(table.get(i).map_or("", |&(_, tex)| tex)),
            Err(_) => out.push(c),
        }
    }
    out
}

/// docutils' `wrap_math_code(code, as_block=True)`: displayed math in an
/// `align*` environment if it has line breaks outside environments, else
/// in `equation*`.
fn wrap_math_code(code: &str) -> String {
    // `toplevel_code`: the code without environments.
    let toplevel: Vec<&str> = code
        .split("\\begin{")
        .map(|chunk| chunk.rsplit("\\end{").next().unwrap_or_default())
        .collect();
    let env = if toplevel.join("\\begin{").contains("\\\\") {
        "align*"
    } else {
        "equation*"
    };
    format!("\\begin{{{env}}}\n{code}\n\\end{{{env}}}")
}

/// Python's `round()` of a float to an integer (half to even).
fn py_round(value: f64) -> i64 {
    let rounded = value.round();
    // Exactly halfway: round to the even neighbour.
    #[allow(clippy::float_cmp)]
    let result = if (value - value.trunc()).abs() == 0.5 {
        2.0 * (value / 2.0).round()
    } else {
        rounded
    };
    #[allow(clippy::cast_possible_truncation)]
    {
        result as i64
    }
}

/// Sphinx's `visit_Text` in a literal: each run of characters other
/// than whitespace in `<span class="pre">`, runs of spaces kept from
/// breaking but the last; other whitespace is left out, as Sphinx's
/// `words_and_spaces` does not match it.
fn protect_literal_text(encoded: &str) -> String {
    let mut out = String::with_capacity(encoded.len() * 2);
    let chars: Vec<char> = encoded.chars().collect();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let run = |pred: &dyn Fn(char) -> bool| {
            chars
                .get(i..)
                .unwrap_or_default()
                .iter()
                .take_while(|&&c| pred(c))
                .count()
        };
        if c == '\n' {
            out.push('\n');
            i += 1;
        } else if c == ' ' {
            let n = run(&|c| c == ' ');
            if n == 1 {
                out.push(' ');
            } else {
                out.push_str(&"&#160;".repeat(n - 1));
                out.push(' ');
            }
            i += n;
        } else if c.is_whitespace() {
            i += 1;
        } else {
            let n = run(&|c| !c.is_whitespace());
            let word: String = chars.get(i..i + n).unwrap_or_default().iter().collect();
            out.push_str("<span class=\"pre\">");
            out.push_str(&word);
            out.push_str("</span>");
            i += n;
        }
    }
    out
}

/// Escapes `text` as Pygments' HTML formatter does in code: `&`, `<` and
/// `>` only.
fn push_pygments_escaped(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
}

/// The integer after `key` in the Python `repr()` of a dict, such as a
/// code block's `highlight_args`.
fn python_int_after(repr: &str, key: &str) -> Option<i64> {
    let rest = repr.get(repr.find(key)? + key.len()..)?;
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '-'))
        .unwrap_or(rest.len());
    rest.get(..end)?.parse().ok()
}

/// The integers of the list after `key` in the Python `repr()` of a
/// dict.
fn python_list_after(repr: &str, key: &str) -> Vec<i64> {
    let Some(start) = repr.find(key) else {
        return Vec::new();
    };
    let rest = repr.get(start + key.len()..).unwrap_or_default();
    let list = rest.split(']').next().unwrap_or_default();
    list.split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_behave_like_a_list_of_strings() {
        let mut pieces = Pieces::default();
        for piece in ["<p>", "", "text", "</p>\n"] {
            pieces.push(piece);
        }
        assert_eq!(pieces.len(), 4);
        assert_eq!(pieces.last(), Some("</p>\n"));
        assert_eq!(pieces.to_vec(1, 3), ["", "text"]);
        assert_eq!(pieces.to_vec(3, 1), Vec::<Piece>::new());
        pieces.pop();
        assert_eq!(pieces.last(), Some("text"));
        assert_eq!(pieces.split_off(1), ["", "text"]);
        assert_eq!((pieces.len(), pieces.text.as_str()), (1, "<p>"));
        pieces.clear();
        assert_eq!((pieces.len(), pieces.last()), (0, None));
        pieces.pop();
        assert_eq!(pieces.split_off(5), Vec::<Piece>::new());
    }

    #[test]
    fn finds_special_characters_in_words() {
        let fillers = [
            "",
            "a",
            "abcdefg",
            "abcdefgh",
            "\u{e9}\u{2026}xyz0123",
            "\u{a7}\u{7f}!#%'=?",
        ];
        for filler in fillers {
            for special in ['&', '<', '"', '>', '@'] {
                for n in 0..17 {
                    let text = format!("{}{filler}{special}x&", "-".repeat(n));
                    let expected = text.bytes().position(|b| b"&<\">@".contains(&b));
                    assert_eq!(find_special(text.as_bytes()), expected, "{text:?}");
                }
            }
            assert_eq!(find_special(filler.repeat(5).as_bytes()), None);
        }
        // Bytes next to the special ones, which a carry could confuse.
        let near = "%'!#;=?A\u{0}\u{1}\u{80}\u{ff}%%''==??AA";
        assert_eq!(find_special(near.as_bytes()), None);
        assert_eq!(
            encode("a < b & \"c\" > d@e"),
            "a &lt; b &amp; &quot;c&quot; &gt; d&#64;e"
        );
    }

    #[test]
    fn formats_like_python() {
        assert_eq!(format_g(200.0), "200");
        assert_eq!(format_g(2.5), "2.5");
        assert_eq!(format_g(0.0001), "0.0001");
        assert_eq!(format_g(1_234_567.0), "1.23457e+06");
        assert_eq!(format_g(0.000_012_5), "1.25e-05");
        assert_eq!(py_round(2.5), 2);
        assert_eq!(py_round(3.5), 4);
        assert_eq!(py_round(-2.5), -2);
    }

    #[test]
    fn safe_urls() {
        for url in [
            "page.html",
            "#id",
            "/a:b",
            "a/b:c",
            "https://x",
            "MAILTO:a@b",
            "news:x",
        ] {
            assert!(is_safe_url(url, false), "{url}");
        }
        for url in [
            "javascript:alert(1)",
            " JavaScript:x",
            "java\tscript:x",
            "\u{1}vbscript:x",
            "data:text/html,x",
            "file:///etc",
        ] {
            assert!(!is_safe_url(url, false), "{url}");
        }
        assert!(is_safe_url("data:image/png;base64,AAAA", true));
        assert!(!is_safe_url("data:image/png;base64,AAAA", false));
        assert!(!is_safe_url("data:image/svg+xml,<svg/>", true));
    }

    #[test]
    fn drive_letters() {
        assert_eq!(
            without_slash_before_drive("/C:/Users/x"),
            Some("C:/Users/x")
        );
        assert_eq!(without_slash_before_drive("/d:"), Some("d:"));
        assert_eq!(without_slash_before_drive("/usr/x"), None);
        assert_eq!(without_slash_before_drive("/C:x"), None);
        assert_eq!(without_slash_before_drive("C:/x"), None);
        // POSIX keeps the path as docutils' `Path.from_uri` gives it.
        if !cfg!(windows) {
            assert_eq!(uri_to_path("file:///C:/x"), Ok("/C:/x".to_owned()));
        }
    }

    #[test]
    fn math() {
        assert_eq!(translate_uni2tex("α ≤ x"), "\\alpha  \\leq  x");
        assert_eq!(
            wrap_math_code("x"),
            "\\begin{equation*}\nx\n\\end{equation*}"
        );
        assert_eq!(
            wrap_math_code("a \\\\ b"),
            "\\begin{align*}\na \\\\ b\n\\end{align*}"
        );
        let nested = "\\begin{cases} a \\\\ b \\end{cases}";
        assert!(wrap_math_code(nested).starts_with("\\begin{equation*}"));
    }

    #[test]
    fn wrap_points() {
        let t = |s: &str| has_wrap_point(&s.chars().collect::<Vec<_>>());
        assert!(t("--an-option"));
        assert!(t("[+]?(\\d+"));
        assert!(!t("plain"));
        assert!(!t("a-"));
        assert!(t("a.,b"));
        assert!(!t("a.,"));
    }
}
