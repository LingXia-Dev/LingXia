//! Displayed-text offset mapping and caret reveal for editors.

pub(crate) fn reveal_caret(previous: f32, start: f32, end: f32, viewport: f32, extent: f32) -> f32 {
    let max = (extent.max(end) - viewport).max(0.0);
    let mut offset = previous.clamp(0.0, max);
    if end > offset + viewport {
        offset = end - viewport;
    }
    if start < offset {
        offset = start;
    }
    offset.clamp(0.0, max)
}

/// An editor's shorthand run and its group, UTF-16 in the editor's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shorthand {
    pub run: [u32; 2],
    pub group: [u32; 2],
}

/// A shorthand run shows while the selection touches its group, edges included.
pub(crate) fn touches(group: [u32; 2], selection: Option<[u32; 2]>) -> bool {
    selection.is_some_and(|[start, end]| start <= group[1] && end >= group[0])
}

/// The runs a selection leaves hidden, merged where they meet.
pub(crate) fn hidden_runs(shorthand: &[Shorthand], selection: Option<[u32; 2]>) -> Vec<[u32; 2]> {
    let mut hidden: Vec<[u32; 2]> = Vec::new();
    for item in shorthand {
        if item.run[0] == item.run[1] || touches(item.group, selection) {
            continue;
        }
        match hidden.last_mut() {
            Some(last) if last[1] == item.run[0] => last[1] = item.run[1],
            _ => hidden.push(item.run),
        }
    }
    hidden
}

/// Where an editor's source offsets are drawn: masked, a single line's breaks as spaces, and
/// hidden shorthand drawn as nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ShownMap {
    pub secure: bool,
    pub single_line: bool,
    pub shorthand: std::sync::Arc<[Shorthand]>,
    /// Hidden UTF-16 ranges, sorted and apart.
    pub hidden: Vec<[u32; 2]>,
}

impl ShownMap {
    #[cfg(test)]
    pub(crate) fn plain(secure: bool, single_line: bool) -> Self {
        Self {
            secure,
            single_line,
            ..Self::default()
        }
    }

    /// Each character of `value` with its UTF-16 start and the bytes it draws as.
    fn drawn<'a>(&'a self, value: &'a str) -> impl Iterator<Item = (u32, char, usize)> + 'a {
        let mut units = 0;
        let mut hidden = self.hidden.iter().peekable();
        value.chars().map(move |ch| {
            let at = units;
            units += ch.len_utf16() as u32;
            while hidden.next_if(|range| range[1] <= at).is_some() {}
            let bytes = if hidden.peek().is_some_and(|range| range[0] <= at) {
                0
            } else if self.secure {
                '\u{2022}'.len_utf8()
            } else if self.single_line && matches!(ch, '\r' | '\n' | '\u{2028}' | '\u{2029}') {
                1
            } else {
                ch.len_utf8()
            };
            (at, ch, bytes)
        })
    }

    /// The drawn byte of source offset `offset`; inside hidden text, where that text would be.
    pub(crate) fn display_byte(&self, value: &str, offset: u32) -> Option<usize> {
        let mut bytes = 0;
        let mut end = 0;
        for (at, ch, width) in self.drawn(value) {
            if at == offset {
                return Some(bytes);
            }
            if at > offset {
                return None;
            }
            bytes += width;
            end = at + ch.len_utf16() as u32;
        }
        (end == offset).then_some(bytes)
    }

    /// The source offset of drawn byte `byte`. Where hidden text sits there, `after` picks the
    /// offset past it, else the one before it.
    pub(crate) fn display_offset(&self, value: &str, byte: usize, after: bool) -> Option<u32> {
        let mut bytes = 0;
        let mut end = 0;
        for (at, ch, width) in self.drawn(value) {
            if bytes == byte && !(after && width == 0) {
                return Some(at);
            }
            bytes += width;
            if bytes > byte {
                return None;
            }
            end = at + ch.len_utf16() as u32;
        }
        (bytes == byte).then_some(end)
    }

    /// The text as drawn, which the layout's byte offsets index.
    pub(crate) fn shown_text<'a>(&self, value: &'a str) -> std::borrow::Cow<'a, str> {
        if self.hidden.is_empty() && !self.single_line {
            return std::borrow::Cow::Borrowed(value);
        }
        let mut text = String::with_capacity(value.len());
        for (_, ch, width) in self.drawn(value) {
            if width == 0 {
                continue;
            }
            let line_break = matches!(ch, '\r' | '\n' | '\u{2028}' | '\u{2029}');
            text.push(if self.single_line && line_break {
                ' '
            } else {
                ch
            });
        }
        std::borrow::Cow::Owned(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hiding(hidden: &[[u32; 2]], secure: bool, single_line: bool) -> ShownMap {
        ShownMap {
            secure,
            single_line,
            shorthand: Default::default(),
            hidden: hidden.to_vec(),
        }
    }

    #[test]
    fn offsets_outside_hidden_text_round_trip_and_inside_land_where_it_would_be() {
        // "a **b😀** c\nd": the delimiters at 2..4 and 7..9 hidden; a surrogate pair beside each.
        let value = "a **b\u{1f600}** c\nd";
        let hidden = [[2, 4], [7, 9]];
        for single_line in [false, true] {
            let map = hiding(&hidden, false, single_line);
            assert_eq!(
                map.shown_text(value),
                if single_line {
                    "a b\u{1f600} c d"
                } else {
                    "a b\u{1f600} c\nd"
                }
            );
            for offset in 0..=value.encode_utf16().count() as u32 {
                let inside = hidden.iter().any(|r| r[0] < offset && offset < r[1]);
                let Some(byte) = map.display_byte(value, offset) else {
                    assert_eq!(offset, 6, "only the middle of the pair has no byte");
                    continue;
                };
                let at_end = hidden.iter().any(|r| r[1] == offset);
                if inside {
                    let range = hidden
                        .iter()
                        .find(|r| r[0] < offset && offset < r[1])
                        .unwrap();
                    assert_eq!(Some(byte), map.display_byte(value, range[0]));
                } else if at_end {
                    assert_eq!(map.display_offset(value, byte, true), Some(offset));
                } else {
                    // Before hidden text, `after` lands past it.
                    let past = hidden
                        .iter()
                        .find(|r| r[0] == offset)
                        .map_or(offset, |r| r[1]);
                    assert_eq!(map.display_offset(value, byte, true), Some(past));
                    assert_eq!(map.display_offset(value, byte, false), Some(offset));
                }
            }
            assert_eq!(map.display_offset(value, usize::MAX, false), None);
        }
        // A hidden run at either end: before it is 0, past it the end.
        let map = hiding(&[[0, 2], [3, 5]], false, false);
        assert_eq!(map.display_byte("**b**", 5), Some(1));
        assert_eq!(map.display_offset("**b**", 0, false), Some(0));
        assert_eq!(map.display_offset("**b**", 0, true), Some(2));
        assert_eq!(map.display_offset("**b**", 1, false), Some(3));
        assert_eq!(map.display_offset("**b**", 1, true), Some(5));
        // A mask still draws every unhidden character as one bullet.
        let masked = hiding(&[[1, 2]], true, false);
        assert_eq!(masked.display_byte("ab\u{1f600}", 4), Some(6));
    }

    #[test]
    fn a_selection_reveals_each_group_it_touches_edges_included() {
        let shorthand = [
            Shorthand {
                run: [0, 2],
                group: [0, 5],
            },
            Shorthand {
                run: [3, 5],
                group: [0, 5],
            },
            Shorthand {
                run: [5, 6],
                group: [5, 8],
            },
            Shorthand {
                run: [7, 8],
                group: [5, 8],
            },
            Shorthand {
                run: [10, 11],
                group: [10, 12],
            },
        ];
        let all = vec![[0, 2], [3, 6], [7, 8], [10, 11]];
        assert_eq!(
            hidden_runs(&shorthand, None),
            all,
            "blurred: all hidden, neighbours merged"
        );
        assert_eq!(hidden_runs(&shorthand, Some([9, 9])), all);
        // Between two marks that meet: both show.
        assert_eq!(hidden_runs(&shorthand, Some([5, 5])), vec![[10, 11]]);
        assert_eq!(
            hidden_runs(&shorthand, Some([1, 1])),
            vec![[5, 6], [7, 8], [10, 11]]
        );
        // A range shows every group it overlaps or ends on.
        assert_eq!(hidden_runs(&shorthand, Some([8, 10])), vec![[0, 2], [3, 5]]);
    }
}
