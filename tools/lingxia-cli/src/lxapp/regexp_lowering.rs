//! Lower Unicode property escapes (`\p{…}`, `\P{…}`) in Logic regex literals
//! to explicit code point ranges.
//!
//! Harmony runs Logic on JSVM, a V8 built without ICU. It rejects every
//! property escape when it parses the bundle ("Invalid property name in
//! character class"), so one `/[\p{L}\p{N}]+/u` anywhere in an app or one of
//! its dependencies fails the whole Logic bundle and every page of the lxapp
//! opens blank. JavaScriptCore and QuickJS accept the same source, so the app
//! works everywhere else. The bundle is shared by every platform, so the
//! lowering is done for all of them: the ranges match the same code points.
//!
//! The ranges come from `regex-syntax`'s tables (Unicode 16.0), so code points
//! a newer Unicode assigns or reclassifies follow that version, not the
//! engine's.
//!
//! Only `u`-mode literals are rewritten (`\p` means a plain `p` without `u`).
//! `v`-mode literals are left alone: their classes can nest and carry set
//! operations, and lowering those needs a real pattern rewrite.

use oxc_allocator::Allocator;
use oxc_ast::ast::{Program, RegExpFlags, RegExpLiteral};
use oxc_ast_visit::{VisitMut, walk_mut};
use regex_syntax::hir::{Class, HirKind};

const SURROGATES: (u32, u32) = (0xD800, 0xDFFF);
const MAX_CODE_POINT: u32 = 0x10FFFF;

/// Rewrite every `u`-mode regex literal in `program` that uses a property
/// escape. Literals without one are not touched.
pub(crate) fn lower_unicode_property_escapes<'a>(
    allocator: &'a Allocator,
    program: &mut Program<'a>,
) {
    let mut visitor = Lowering { allocator };
    visitor.visit_program(program);
}

struct Lowering<'a> {
    allocator: &'a Allocator,
}

impl<'a> VisitMut<'a> for Lowering<'a> {
    fn visit_reg_exp_literal(&mut self, it: &mut RegExpLiteral<'a>) {
        let flags = it.regex.flags;
        if flags.contains(RegExpFlags::U)
            && !flags.contains(RegExpFlags::V)
            && let Some(lowered) = lower_pattern(it.regex.pattern.text.as_str())
        {
            it.regex.pattern.text = self.allocator.alloc_str(&lowered).into();
            // `pattern` must stay in sync with `text`; codegen prints `text`.
            it.regex.pattern.pattern = None;
            it.raw = None;
        }
        walk_mut::walk_reg_exp_literal(self, it);
    }
}

/// The pattern with each property escape replaced, or `None` when it has none
/// (or uses a property this table does not know, which is left for the engine
/// to judge rather than guessed at).
pub(crate) fn lower_pattern(pattern: &str) -> Option<String> {
    if !pattern.contains("\\p{") && !pattern.contains("\\P{") {
        return None;
    }
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::with_capacity(pattern.len());
    let mut in_class = false;
    let mut changed = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' if i + 1 < chars.len() => {
                let next = chars[i + 1];
                if (next == 'p' || next == 'P') && chars.get(i + 2) == Some(&'{') {
                    let close = chars[i + 3..].iter().position(|&c| c == '}')? + i + 3;
                    let name: String = chars[i + 3..close].iter().collect();
                    let mut ranges = property_ranges(&name)?;
                    if next == 'P' {
                        ranges = complement(&ranges);
                    }
                    let body = render_ranges(&ranges);
                    if in_class {
                        out.push_str(&body);
                    } else {
                        out.push('[');
                        out.push_str(&body);
                        out.push(']');
                    }
                    changed = true;
                    i = close + 1;
                } else {
                    out.push(c);
                    out.push(next);
                    i += 2;
                }
            }
            '[' if !in_class => {
                in_class = true;
                out.push(c);
                i += 1;
            }
            ']' if in_class => {
                in_class = false;
                out.push(c);
                i += 1;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    changed.then_some(out)
}

/// Sorted, merged code point ranges for one ECMAScript property expression
/// (`L`, `Letter`, `gc=Lu`, `General_Category=Lu`, `Script=Han`, `sc=Han`,
/// `scx=Han`, `Alphabetic`, …).
fn property_ranges(name: &str) -> Option<Vec<(u32, u32)>> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '=')
    {
        return None;
    }
    // Properties regex-syntax answers in terms of `char`, which has no
    // surrogates; in `u` mode a lone surrogate is a code point the engine
    // matches against these.
    let value = name.rsplit('=').next().unwrap_or(name);
    if name == "Any" {
        return Some(vec![(0, MAX_CODE_POINT)]);
    }
    let with_surrogates = matches!(value, "Cs" | "Surrogate" | "C" | "Other");
    if matches!(value, "Cs" | "Surrogate") {
        return Some(vec![SURROGATES]);
    }

    let hir = regex_syntax::ParserBuilder::new()
        .unicode(true)
        .utf8(true)
        .build()
        .parse(&format!("\\p{{{name}}}"))
        .ok()?;
    let HirKind::Class(Class::Unicode(class)) = hir.kind() else {
        return None;
    };
    let mut ranges: Vec<(u32, u32)> = class
        .ranges()
        .iter()
        .map(|r| (r.start() as u32, r.end() as u32))
        .collect();
    if with_surrogates {
        ranges.push(SURROGATES);
        ranges.sort_unstable();
        ranges = merge(ranges);
    }
    Some(ranges)
}

fn merge(ranges: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    let mut merged: Vec<(u32, u32)> = Vec::with_capacity(ranges.len());
    for (start, end) in ranges {
        match merged.last_mut() {
            Some(last) if start <= last.1.saturating_add(1) => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

/// The code points in `0..=0x10FFFF` (surrogates included) not in `ranges`.
fn complement(ranges: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let mut out = Vec::with_capacity(ranges.len() + 1);
    let mut next = 0u32;
    for &(start, end) in ranges {
        if start > next {
            out.push((next, start - 1));
        }
        next = end + 1;
    }
    if next <= MAX_CODE_POINT {
        out.push((next, MAX_CODE_POINT));
    }
    out
}

/// Class body text. An empty set renders as nothing: inside a class it adds
/// nothing, outside one it becomes `[]`, which matches nothing.
fn render_ranges(ranges: &[(u32, u32)]) -> String {
    let mut out = String::with_capacity(ranges.len() * 16);
    for &(start, end) in ranges {
        push_code_point(&mut out, start);
        if end != start {
            if end != start + 1 {
                out.push('-');
            }
            push_code_point(&mut out, end);
        }
    }
    out
}

fn push_code_point(out: &mut String, cp: u32) {
    use std::fmt::Write;
    match char::from_u32(cp) {
        // A bare digit can join a preceding \0 and form an invalid escape in u mode.
        Some(c) if c.is_ascii_alphabetic() => out.push(c),
        _ => {
            let _ = write!(out, "\\u{{{cp:X}}}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_patterns_without_property_escapes() {
        assert_eq!(lower_pattern(r"[a-z]+\d"), None);
        assert_eq!(lower_pattern(r"\\p{L}"), None);
    }

    #[test]
    fn lowers_escapes_inside_a_class() {
        let lowered = lower_pattern(r"[\p{L}\p{N}_./@+=%-]+").unwrap();
        assert!(!lowered.contains("\\p{"));
        assert!(lowered.starts_with("[A-Za-z"));
        assert!(lowered.ends_with("_./@+=%-]+"));
        // The CJK block and full-width digits are in.
        assert!(lowered.contains("\\u{4E00}"));
        assert!(lowered.contains(r"\u{30}-\u{39}"));
    }

    #[test]
    fn lowers_escapes_outside_a_class() {
        assert_eq!(lower_pattern(r"^\p{Lu}").unwrap().get(..5), Some("^[A-Z"));
        assert!(
            lower_pattern(r"\P{ASCII}")
                .unwrap()
                .starts_with("[\\u{80}-\\u{10FFFF}]")
        );
        assert_eq!(lower_pattern(r"\p{ASCII}").unwrap(), "[\\u{0}-\\u{7F}]");
    }

    #[test]
    fn accepts_ecmascript_property_spellings() {
        for name in [
            "L",
            "Letter",
            "gc=L",
            "General_Category=Letter",
            "Script=Han",
            "sc=Han",
            "scx=Han",
            "Script_Extensions=Latin",
            "Alphabetic",
            "White_Space",
            "Emoji",
            "Extended_Pictographic",
            "Any",
            "Assigned",
        ] {
            assert!(property_ranges(name).is_some(), "{name}");
        }
        assert!(property_ranges("NotAProperty").is_none());
    }

    #[test]
    fn negation_keeps_lone_surrogates() {
        let ranges = complement(&property_ranges("L").unwrap());
        assert!(ranges.iter().any(|&(s, e)| s <= 0xD800 && 0xDFFF <= e));
    }

    #[test]
    fn unknown_property_leaves_the_pattern_alone() {
        assert_eq!(lower_pattern(r"\p{NotAProperty}"), None);
    }

    #[test]
    fn escaped_brackets_do_not_toggle_class_state() {
        let lowered = lower_pattern(r"\[\p{Lu}\]").unwrap();
        assert!(lowered.starts_with("\\[[A-Z"));
        assert!(lowered.ends_with("]\\]"));
    }
}
