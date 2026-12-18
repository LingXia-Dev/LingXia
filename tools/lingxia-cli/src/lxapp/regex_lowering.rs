//! Spells out Unicode property escapes (`\p{…}`, `\P{…}`) in Logic code as code point ranges:
//! HarmonyOS's JSVM is a V8 without ICU, which rejects them. Covers regular expression literals
//! and `RegExp` patterns built from fixed text, also around run-time operands.

use anyhow::{Result, anyhow};
use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Argument, BinaryOperator, CallExpression, Expression, NewExpression, RegExpLiteral,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType};
use regex_syntax::hir::{Class, HirKind};

const SURROGATES: (u32, u32) = (0xD800, 0xDFFF);

/// `code` with every property escape it can see lowered; unchanged when it has none.
pub(crate) fn lower(code: &str) -> Result<String> {
    if !code.contains("p{") && !code.contains("P{") {
        return Ok(code.to_string());
    }
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, code, SourceType::cjs()).parse();
    if !parsed.diagnostics.is_empty() {
        return Err(anyhow!("built Logic code does not parse"));
    }
    let mut finder = Finder {
        code,
        edits: Vec::new(),
    };
    finder.visit_program(&parsed.program);
    let mut edits = finder.edits;
    edits.sort_by_key(|edit| edit.0);
    let mut out = String::with_capacity(code.len());
    let mut last = 0;
    for (start, end, text) in edits {
        out.push_str(&code[last..start]);
        out.push_str(&text);
        last = end;
    }
    out.push_str(&code[last..]);
    Ok(out)
}

/// A piece of fixed pattern text: its value, the source range it is written back to, and how.
struct Piece {
    text: String,
    start: usize,
    end: usize,
    template: bool,
}

struct Finder<'s> {
    code: &'s str,
    edits: Vec<(usize, usize, String)>,
}

impl Finder<'_> {
    fn pieces(&self, expression: &Expression<'_>, out: &mut Vec<Piece>) -> bool {
        match expression {
            Expression::StringLiteral(literal) => {
                let Some(text) = literal.value.as_str() else {
                    return false;
                };
                out.push(Piece {
                    text: text.to_owned(),
                    start: literal.span.start as usize,
                    end: literal.span.end as usize,
                    template: false,
                });
                true
            }
            Expression::TemplateLiteral(template) => {
                for quasi in &template.quasis {
                    let Some(cooked) = quasi.value.cooked.and_then(|cooked| cooked.as_str()) else {
                        return false;
                    };
                    let (start, end) = (quasi.span.start as usize, quasi.span.end as usize);
                    // The span holds the raw text only, between the delimiters.
                    if self.code.get(start..end) != Some(quasi.value.raw.as_str()) {
                        return false;
                    }
                    out.push(Piece {
                        text: cooked.to_owned(),
                        start,
                        end,
                        template: true,
                    });
                }
                true
            }
            Expression::ParenthesizedExpression(inner) => self.pieces(&inner.expression, out),
            Expression::BinaryExpression(binary) if binary.operator == BinaryOperator::Addition => {
                // A run-time operand adds no text; the class it sits in carries over it.
                let left = self.pieces(&binary.left, out);
                let right = self.pieces(&binary.right, out);
                left || right
            }
            _ => false,
        }
    }

    fn regexp_call(&mut self, callee: &Expression<'_>, arguments: &[Argument<'_>]) {
        let Expression::Identifier(name) = callee else {
            return;
        };
        if name.name != "RegExp" {
            return;
        }
        let (Some(source), Some(flags)) = (
            arguments.first().and_then(Argument::as_expression),
            arguments.get(1).and_then(Argument::as_expression),
        ) else {
            return;
        };
        let flags = match flags {
            Expression::StringLiteral(flags) => match flags.value.as_str() {
                Some(flags) => flags.to_owned(),
                None => return,
            },
            Expression::TemplateLiteral(flags) if flags.expressions.is_empty() => {
                match flags.quasis[0].value.cooked.and_then(|c| c.as_str()) {
                    Some(cooked) => cooked.to_owned(),
                    None => return,
                }
            }
            _ => return,
        };
        let mut pieces = Vec::new();
        if !self.pieces(source, &mut pieces) {
            return;
        }
        let texts: Vec<&str> = pieces.iter().map(|piece| piece.text.as_str()).collect();
        let Some(lowered) = lower_parts(&texts, &flags) else {
            return;
        };
        for (piece, text) in pieces.iter().zip(lowered) {
            if text == piece.text {
                continue;
            }
            let written = if piece.template {
                template_text(&text)
            } else {
                serde_json::to_string(&text).expect("a string serializes")
            };
            self.edits.push((piece.start, piece.end, written));
        }
    }
}

impl<'a> Visit<'a> for Finder<'_> {
    fn visit_reg_exp_literal(&mut self, literal: &RegExpLiteral<'a>) {
        let flags = literal.regex.flags.to_string();
        if let Some(mut lowered) = lower_parts(&[literal.regex.pattern.text.as_str()], &flags) {
            let span = literal.span();
            self.edits.push((
                span.start as usize,
                span.end as usize,
                format!("/{}/{flags}", lowered.remove(0)),
            ));
        }
    }

    fn visit_new_expression(&mut self, expression: &NewExpression<'a>) {
        self.regexp_call(&expression.callee, &expression.arguments);
        walk::walk_new_expression(self, expression);
    }

    fn visit_call_expression(&mut self, expression: &CallExpression<'a>) {
        self.regexp_call(&expression.callee, &expression.arguments);
        walk::walk_call_expression(self, expression);
    }
}

fn template_text(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('`', "\\`")
        .replace("${", "\\${")
}

/// The fixed pieces of one pattern with their property escapes spelled out, or `None` when none
/// needs it. An interpolation between pieces is taken to stay in the class it sits in.
fn lower_parts(parts: &[&str], flags: &str) -> Option<Vec<String>> {
    let sets = flags.contains('v');
    if !(sets || flags.contains('u')) || !parts.iter().any(|part| has_escape(part)) {
        return None;
    }
    let mut depth = 0usize;
    let mut changed = false;
    let lowered = parts
        .iter()
        .map(|part| {
            let mut out = String::with_capacity(part.len());
            let mut chars = part.char_indices().peekable();
            while let Some((at, char)) = chars.next() {
                match char {
                    '\\' => {
                        let rest = &part[at..];
                        if let Some((length, text)) = escape_at(rest, depth > 0, sets) {
                            out.push_str(&text);
                            changed = true;
                            while chars.peek().is_some_and(|(next, _)| *next < at + length) {
                                chars.next();
                            }
                        } else {
                            out.push(char);
                            if let Some((_, next)) = chars.next() {
                                out.push(next);
                            }
                        }
                    }
                    '[' if depth == 0 || sets => {
                        depth += 1;
                        out.push(char);
                    }
                    ']' if depth > 0 => {
                        depth -= 1;
                        out.push(char);
                    }
                    _ => out.push(char),
                }
            }
            out
        })
        .collect();
    changed.then_some(lowered)
}

fn has_escape(text: &str) -> bool {
    text.contains("\\p{") || text.contains("\\P{")
}

/// The property escape at the start of `text`: its length and what replaces it.
fn escape_at(text: &str, in_class: bool, sets: bool) -> Option<(usize, String)> {
    let negated = match text.get(..3)? {
        "\\p{" => false,
        "\\P{" => true,
        _ => return None,
    };
    let close = text.find('}')?;
    let ranges = property_ranges(&text[3..close])?;
    let body = |ranges: &[(u32, u32)]| {
        ranges
            .iter()
            .map(|&(low, high)| match low == high {
                true => format!("\\u{{{low:X}}}"),
                false => format!("\\u{{{low:X}}}-\\u{{{high:X}}}"),
            })
            .collect::<String>()
    };
    let text = if sets {
        // A v class takes a nested class, also as an operand of `--` and `&&`; under `i` its
        // complement folds case as `\P` does.
        format!("[{}{}]", if negated { "^" } else { "" }, body(&ranges))
    } else {
        let ranges = if negated { complement(&ranges) } else { ranges };
        if in_class {
            body(&ranges)
        } else {
            format!("[{}]", body(&ranges))
        }
    };
    Some((close + 1, text))
}

/// The code points of a property, surrogates included where the property has them.
fn property_ranges(name: &str) -> Option<Vec<(u32, u32)>> {
    // Rust classes hold scalar values only; a JS pattern with `u` matches lone surrogates (Cs).
    let loose = name.to_ascii_lowercase().replace(['_', ' ', '-'], "");
    let value = loose.rsplit(['=', ':']).next().unwrap_or(&loose);
    let general = !loose.contains(['=', ':'])
        || loose.starts_with("gc=")
        || loose.starts_with("generalcategory=");
    let only_surrogates = general && matches!(value, "cs" | "surrogate");
    let mut ranges: Vec<(u32, u32)> = if only_surrogates {
        Vec::new()
    } else {
        let hir = regex_syntax::ParserBuilder::new()
            .build()
            .parse(&format!("\\p{{{name}}}"))
            .ok()?;
        let HirKind::Class(Class::Unicode(class)) = hir.kind() else {
            return None;
        };
        class
            .ranges()
            .iter()
            .map(|range| (range.start() as u32, range.end() as u32))
            .collect()
    };
    if only_surrogates || (general && matches!(value, "any" | "assigned" | "c" | "other")) {
        ranges.push(SURROGATES);
        ranges.sort_unstable();
        let mut merged: Vec<(u32, u32)> = Vec::with_capacity(ranges.len());
        for (low, high) in ranges {
            match merged.last_mut() {
                Some(last) if low <= last.1 + 1 => last.1 = last.1.max(high),
                _ => merged.push((low, high)),
            }
        }
        ranges = merged;
    }
    Some(ranges)
}

fn complement(ranges: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mut next = 0u32;
    for &(low, high) in ranges {
        if low > next {
            out.push((next, low - 1));
        }
        next = high + 1;
    }
    if next <= 0x10FFFF {
        out.push((next, 0x10FFFF));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const OGHAM: &str = "\\u{1680}-\\u{169C}";

    #[test]
    fn a_literal_and_a_constructor_lose_their_property_escapes() {
        let code = "const a = /^\\p{Script=Ogham}+$/u;\nconst b = new RegExp(\"[x\\\\p{sc=Ogham}]\", \"gu\");\nconst c = /\\p{L}/;\n";
        let lowered = lower(code).unwrap();
        assert!(lowered.contains(&format!("/^[{OGHAM}]+$/u")), "{lowered}");
        assert!(
            lowered.contains(&format!("\"[x{}]\"", OGHAM.replace('\\', "\\\\"))),
            "{lowered}"
        );
        assert!(
            lowered.contains("/\\p{L}/;"),
            "a pattern without u or v is the author's"
        );
    }

    #[test]
    fn a_class_spanning_an_interpolation_takes_the_ranges_as_members() {
        let code = "const p = new RegExp(`([${tokens.join('')}][\\\\p{Script=Ogham}_])` + tail + '\\\\P{Any}', 'gu');";
        let lowered = lower(code).unwrap();
        assert_eq!(
            lowered,
            format!(
                "const p = new RegExp(`([${{tokens.join('')}}][{}_])` + tail + \"[]\", 'gu');",
                OGHAM.replace('\\', "\\\\")
            )
        );
    }

    #[test]
    fn a_v_class_takes_nested_classes_and_a_complement_stays_a_complement() {
        let code = "const p = /[\\p{Script=Ogham}--\\P{Script=Ogham}]/iv;";
        assert_eq!(
            lower(code).unwrap(),
            format!("const p = /[[{OGHAM}]--[^{OGHAM}]]/iv;")
        );
    }

    #[test]
    fn a_u_complement_is_spelled_out_with_lone_surrogates() {
        let code = "const p = /\\P{Script=Ogham}/u;";
        assert_eq!(
            lower(code).unwrap(),
            format!("const p = /[\\u{{0}}-\\u{{167F}}\\u{{169D}}-\\u{{10FFFF}}]/u;")
        );
        let code = "const p = /[\\p{Cs}]/u;";
        assert_eq!(lower(code).unwrap(), "const p = /[\\u{D800}-\\u{DFFF}]/u;");
    }

    #[test]
    fn an_unknown_property_is_left_for_the_engine_to_name() {
        let code = "const p = /\\p{RGI_Emoji}/v;";
        assert_eq!(lower(code).unwrap(), code);
    }
}
