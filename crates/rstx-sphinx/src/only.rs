// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-FileCopyrightText: 2007-2026 the Sphinx team
// SPDX-License-Identifier: (MIT OR Apache-2.0) AND BSD-2-Clause

//! Sphinx's `only` directive (`directives/other.py`), its transform
//! (`process_only_nodes` in `util/nodes.py`) and the evaluation of its
//! expressions (`util/tags.py`).
//!
//! The tags are [`ParseOptions::tags`](rstx_core::ParseOptions::tags);
//! without them the content is kept, with an info diagnostic.

use rstx_core::extension::{
    Directive, DirectiveContext, DirectiveError, DirectiveSpec, DocumentTransform, Extensions,
    TransformContext,
};
use rstx_core::{AttrValue, Level, NodeId, NodeKind};

/// Registers the directive and the transform.
pub(crate) fn register(extensions: &mut Extensions) {
    extensions.add_directive("only", Only);
    extensions.add_transform(OnlyNodes);
}

/// Sphinx's `Only`: the content in an `only` element with the expression.
/// Sections in the content are not lifted to the surrounding sections as
/// Sphinx does; they are errors, as in other directives.
struct Only;

impl Directive for Only {
    fn spec(&self) -> DirectiveSpec {
        DirectiveSpec::new()
            .arguments(1, 0)
            .final_argument_whitespace(true)
            .content(true)
    }

    fn run(&self, cx: &mut DirectiveContext<'_>) -> Result<Vec<NodeId>, DirectiveError> {
        let expr = cx.arguments().first().cloned().unwrap_or_default();
        let Some(node) = cx.new_element(NodeKind::Only) else {
            return Ok(Vec::new());
        };
        cx.set_attr(node, "expr", AttrValue::Str(expr));
        cx.parse_content(node);
        Ok(vec![node])
    }
}

/// Sphinx's `OnlyNodeTransform`: the content of each `only` whose
/// expression holds for the tags replaces it, else an empty comment does.
struct OnlyNodes;

impl DocumentTransform for OnlyNodes {
    /// After docutils' transforms, as Sphinx's post-transforms, but before
    /// the resolution of references, which the content may have.
    fn priority(&self) -> u32 {
        890
    }

    fn apply(&self, cx: &mut TransformContext<'_>) {
        let doc = cx.document();
        let mut nodes = Vec::new();
        let mut stack = vec![doc.root()];
        while let Some(id) = stack.pop() {
            if doc.get(id).map(rstx_core::Node::kind) == Some(NodeKind::Only) {
                let expr = match doc.get(id).and_then(|n| n.attr("expr")) {
                    Some(AttrValue::Str(expr)) => expr.clone(),
                    _ => String::new(),
                };
                nodes.push((id, expr));
            }
            let children: Vec<NodeId> = doc.children(id).collect();
            stack.extend(children.into_iter().rev());
        }
        let tags = cx.options().tags.clone();
        for (node, expr) in nodes {
            let keep = match &tags {
                None => {
                    let message = format!(
                        "no tags given: the content of only directive {} is kept",
                        rstx_core::__private::repr(&expr)
                    );
                    cx.diagnostic(Level::Info, &message, node);
                    true
                }
                Some(tags) => match eval_condition(&expr, tags) {
                    Ok(keep) => keep,
                    Err(error) => {
                        let message = format!(
                            "exception while evaluating only directive expression: {error}"
                        );
                        cx.diagnostic(Level::Warning, &message, node);
                        true
                    }
                },
            };
            let children: Vec<NodeId> = cx.document().children(node).collect();
            let replacement = if keep && !children.is_empty() {
                for &child in &children {
                    cx.remove(child);
                }
                children
            } else {
                let span = cx
                    .document()
                    .get(node)
                    .map(rstx_core::Node::span)
                    .unwrap_or_default();
                let comment = cx.new_element(NodeKind::Comment, span);
                if let Some(comment) = comment {
                    cx.set_attr(comment, "xml:space", AttrValue::Str("preserve".to_owned()));
                }
                comment.into_iter().collect()
            };
            cx.replace(node, &replacement);
        }
    }
}

/// The deepest nesting of an expression.
const MAX_DEPTH: usize = 64;

/// Sphinx's `Tags.eval_condition`: whether `condition` holds for `tags`.
/// The expression has names, `not`, `and`, `or`, parentheses and
/// `a if b else c` (Jinja's grammar); `Err` describes a malformed one.
fn eval_condition(condition: &str, tags: &[String]) -> Result<bool, String> {
    let tokens = tokenize(condition)?;
    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
        tags,
        depth: 0,
    };
    let value = parser.conditional()?;
    if parser.pos < tokens.len() {
        return Err("chunk after expression".to_owned());
    }
    Ok(value)
}

/// A token of an expression.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Name(String),
    Open,
    Close,
}

/// The tokens of `text`: names (letters, digits and `_`, not starting
/// with a digit) and parentheses, separated by whitespace.
fn tokenize(text: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some(&(i, c)) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '(' || c == ')' {
            chars.next();
            tokens.push(if c == '(' { Token::Open } else { Token::Close });
        } else if c.is_alphabetic() || c == '_' {
            let mut end = i;
            while let Some(&(j, c)) = chars.peek() {
                if !(c.is_alphanumeric() || c == '_') {
                    break;
                }
                end = j + c.len_utf8();
                chars.next();
            }
            tokens.push(Token::Name(text.get(i..end).unwrap_or_default().to_owned()));
        } else {
            return Err(format!(
                "unexpected char {} at {i}",
                rstx_core::__private::repr(&c.to_string())
            ));
        }
    }
    Ok(tokens)
}

/// A recursive descent parser that evaluates as it parses.
struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    tags: &'a [String],
    depth: usize,
}

impl Parser<'_> {
    fn peek_name(&self, name: &str) -> bool {
        matches!(self.tokens.get(self.pos), Some(Token::Name(n)) if n == name)
    }

    fn enter(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("expression nested too deeply".to_owned());
        }
        Ok(())
    }

    /// `or_expr ('if' or_expr 'else' conditional)?`
    fn conditional(&mut self) -> Result<bool, String> {
        self.enter()?;
        let value = self.or()?;
        let result = if self.peek_name("if") {
            self.pos += 1;
            let test = self.or()?;
            if !self.peek_name("else") {
                return Err("expected 'else'".to_owned());
            }
            self.pos += 1;
            let other = self.conditional()?;
            if test { value } else { other }
        } else {
            value
        };
        self.depth -= 1;
        Ok(result)
    }

    fn or(&mut self) -> Result<bool, String> {
        let mut value = self.and()?;
        while self.peek_name("or") {
            self.pos += 1;
            let right = self.and()?;
            value = value || right;
        }
        Ok(value)
    }

    fn and(&mut self) -> Result<bool, String> {
        let mut value = self.not()?;
        while self.peek_name("and") {
            self.pos += 1;
            let right = self.not()?;
            value = value && right;
        }
        Ok(value)
    }

    fn not(&mut self) -> Result<bool, String> {
        if self.peek_name("not") {
            self.pos += 1;
            self.enter()?;
            let value = !self.not()?;
            self.depth -= 1;
            return Ok(value);
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<bool, String> {
        match self.tokens.get(self.pos).cloned() {
            Some(Token::Open) => {
                self.pos += 1;
                let value = self.conditional()?;
                if self.tokens.get(self.pos) != Some(&Token::Close) {
                    return Err("expected ')'".to_owned());
                }
                self.pos += 1;
                Ok(value)
            }
            Some(Token::Name(name))
                if !matches!(name.as_str(), "and" | "or" | "not" | "if" | "else") =>
            {
                self.pos += 1;
                Ok(self.tags.contains(&name))
            }
            Some(_) => Err("unexpected token".to_owned()),
            None => Err("unexpected end of expression".to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions() {
        let tags = ["html".to_owned(), "draft".to_owned()];
        let eval = |c: &str| eval_condition(c, &tags);
        assert_eq!(eval("html"), Ok(true));
        assert_eq!(eval("latex"), Ok(false));
        assert_eq!(eval("not latex and html"), Ok(true));
        assert_eq!(eval("latex or (draft and not html)"), Ok(false));
        assert_eq!(eval("latex if html else draft"), Ok(false));
        assert!(eval("html latex").is_err());
        assert!(eval("(html").is_err());
        assert!(eval("html-x").is_err());
        assert!(eval(&"(".repeat(1000)).is_err());
        assert!(eval(&"not ".repeat(1000)).is_err());
    }
}
