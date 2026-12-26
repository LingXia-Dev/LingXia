//! Rich text: a `<text>` whose children are `<span>` and `<link>` runs, shaped
//! as one paragraph with per-run styles; an editor's `<span>` runs style its value.
use crate::protocol::{Record, field, tag};
use crate::text::editing::Shorthand;
use crate::text::style::{Collapse, TextStyle};
use std::ops::Range;

/// One paragraph's display text and the byte range each run record covers.
pub(crate) struct Paragraph {
    pub text: String,
    /// Run record index and its range in `text`, in order; a hidden run has none.
    pub runs: Vec<(usize, Range<usize>)>,
    /// An editor's shorthand runs, and those left out of `text`.
    pub shorthand: Vec<Shorthand>,
    pub hidden: Vec<[u32; 2]>,
}

impl Paragraph {
    /// The run a byte offset belongs to.
    pub(crate) fn run_at(&self, brush: crate::text::RunBrush) -> Option<usize> {
        self.runs
            .get(usize::from(brush).checked_sub(1)?)
            .map(|(record, _)| *record)
    }
}

/// Collapses whitespace across run boundaries the way CSS does inside one block.
struct Collapser {
    mode: Collapse,
    out: String,
    pending: bool,
}

impl Collapser {
    fn push(&mut self, text: &str) {
        if self.mode == Collapse::None {
            self.out.push_str(text);
            return;
        }
        for c in text.chars() {
            let newline = matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
            if newline && self.mode == Collapse::Spaces {
                self.pending = false;
                self.out
                    .truncate(self.out.trim_end_matches([' ', '\t']).len());
                self.out.push('\n');
            } else if crate::text::style::collapsible(c) {
                self.pending |= !self.out.is_empty() && !self.out.ends_with('\n');
            } else {
                if self.pending {
                    self.out.push(' ');
                }
                self.pending = false;
                self.out.push(c);
            }
        }
    }
}

/// The paragraph of every `<text>` with run children; `None` elsewhere.
pub(crate) fn paragraphs(records: &[Record], styles: &[TextStyle]) -> Vec<Option<Paragraph>> {
    let mut runs: Vec<Vec<usize>> = vec![Vec::new(); records.len()];
    for (index, record) in records.iter().enumerate() {
        if matches!(record.tag, tag::SPAN | tag::LINK)
            && let Some(parent) = record.parent
        {
            runs[parent].push(index);
        }
    }
    runs.into_iter()
        .enumerate()
        .map(|(index, members)| {
            if members.is_empty() {
                return None;
            }
            if matches!(records[index].tag, tag::INPUT | tag::TEXTAREA) {
                return editor_paragraph(records, index, &members);
            }
            let mut collapser = Collapser {
                mode: styles[index].collapse,
                out: String::new(),
                pending: false,
            };
            let mut ranges: Vec<(usize, Range<usize>)> = Vec::with_capacity(members.len());
            for member in members {
                let mut start = collapser.out.len();
                let carried = collapser.pending;
                collapser.push(&styles[member].transform.apply(&records[member].text));
                // A collapsed space belongs to the run it was typed in, not the next one,
                // so a link's underline or a span's strike never starts on it.
                if carried
                    && collapser.out[start..].starts_with(' ')
                    && let Some((_, previous)) = ranges.last_mut()
                {
                    previous.end += 1;
                    start += 1;
                }
                ranges.push((member, start..collapser.out.len()));
            }
            Some(Paragraph {
                text: collapser.out,
                runs: ranges,
                shorthand: Vec::new(),
                hidden: Vec::new(),
            })
        })
        .collect()
}

/// Where an editor's value is drawn, `paragraph` being its runs when it has any.
pub(crate) fn shown_map(
    record: &Record,
    paragraph: Option<&Paragraph>,
) -> crate::text::editing::ShownMap {
    crate::text::editing::ShownMap {
        secure: record.number(field::SECURE) == Some(1.0),
        single_line: record.tag == tag::INPUT,
        shorthand: paragraph.map_or_else(Default::default, |p| p.shorthand.as_slice().into()),
        hidden: paragraph.map_or_else(Vec::new, |p| p.hidden.clone()),
    }
}

/// An editor's runs over its value, as typed: no collapsing, no transform, a single-line
/// editor's line breaks as spaces, hidden shorthand left out. `None` (drawn plain) when they do
/// not spell the value, or when a mask or a display form is drawn instead of it.
fn editor_paragraph(records: &[Record], index: usize, members: &[usize]) -> Option<Paragraph> {
    let record = &records[index];
    let value = record.string(field::INPUT_VALUE).unwrap_or("");
    if value.is_empty()
        || record.number(field::SECURE) == Some(1.0)
        || record.has(field::DISPLAY_VALUE)
    {
        return None;
    }
    let mut spelled = 0;
    let mut units = 0;
    let mut text = String::with_capacity(value.len());
    let mut ranges = Vec::with_capacity(members.len());
    let mut shorthand = Vec::new();
    let mut hidden: Vec<[u32; 2]> = Vec::new();
    for &member in members {
        let run = &*records[member].text;
        if !value[spelled..].starts_with(run) {
            return None;
        }
        spelled += run.len();
        let own = [units, units + run.encode_utf16().count() as u32];
        units = own[1];
        // `apply_values` marks a group the selection touches with a third element.
        if let Some(group) = records[member]
            .fields
            .get(field::SHORTHAND)
            .and_then(|v| v.as_array())
        {
            let at = |i: usize| group.get(i).and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            shorthand.push(Shorthand {
                run: own,
                group: [at(0), at(1)],
            });
            if group.len() < 3 && own[0] < own[1] {
                match hidden.last_mut() {
                    Some(last) if last[1] == own[0] => last[1] = own[1],
                    _ => hidden.push(own),
                }
                continue;
            }
        }
        let start = text.len();
        if record.tag == tag::INPUT {
            text.push_str(&crate::text::style::single_line(run));
        } else {
            text.push_str(run);
        }
        ranges.push((member, start..text.len()));
    }
    (spelled == value.len()).then_some(Paragraph {
        text,
        runs: ranges,
        shorthand,
        hidden,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_collapses_across_run_boundaries() {
        let mut collapser = Collapser {
            mode: Collapse::All,
            out: String::new(),
            pending: false,
        };
        let mut ends = Vec::new();
        for part in ["  Hello ", " bold ", "world  "] {
            collapser.push(part);
            ends.push(collapser.out.len());
        }
        assert_eq!(collapser.out, "Hello bold world");
        assert_eq!(ends, [5, 10, 16]);
    }

    #[test]
    fn a_collapsed_space_stays_with_the_run_it_was_typed_in() {
        use crate::scene::paint::Paint;
        // The decoration under a run spans exactly its own glyphs.
        let decoration = |render: &str| {
            let source =
                crate::session::tests::source(&format!("function render(){{return {render}}}"));
            let display = crate::ViewSession::new(&source)
                .unwrap()
                .layout(400, 200, 1.0)
                .unwrap();
            display
                .commands
                .iter()
                .find_map(|p| match p {
                    Paint::Rect { bounds, .. } if bounds[3] <= 2.0 => Some(bounds[2]),
                    _ => None,
                })
                .unwrap()
        };
        let alone = decoration("h('text',{},h('link',{onClick(){}},'terms'))");
        assert_eq!(
            decoration("h('text',{},'Read the ',h('link',{onClick(){}},'terms'))"),
            alone
        );
        let strike =
            decoration("h('text',{},h('span',{style:{textDecorationLine:'line-through'}},'sign'))");
        assert_eq!(
            decoration(
                "h('text',{},'before you ',h('span',{style:{textDecorationLine:'line-through'}},'sign'))"
            ),
            strike
        );
    }
}
