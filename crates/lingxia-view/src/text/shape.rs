//! Text shaping, shaped extents and glyph ink bounds.
use crate::layout::Renderer;
use crate::protocol::{Record, field, tag};
use crate::text::Glyph;
use crate::text::style::TextStyle;
use parley::StyleProperty;
use parley::style::{FontStyle, FontWeight, LineHeight};

/// CSS `font-optical-sizing: auto`: a face with an `opsz` axis takes the drawn size, as
/// CoreText does; its default is often a display cut (SF's is 28) that sets body text tight.
/// The theme pack's faces for `sans`, `serif` and `mono`; `None` is the platform's.
pub(crate) type ThemeFamilies = [Option<std::sync::Arc<str>>; 3];

/// Advances kept for `ch` and field templates: a few per font in use.
const ADVANCES: usize = 1024;

/// What a rich paragraph's shaping reads from its runs: ranges and the run styles pushed per range.
fn runs_hash(runs: &[(std::ops::Range<usize>, &TextStyle)]) -> u64 {
    use std::hash::{Hash, Hasher};
    if runs.is_empty() {
        return 0;
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for (range, run) in runs {
        (range.start, range.end).hash(&mut hasher);
        (
            run.size.to_bits(),
            run.weight.to_bits(),
            run.slant,
            run.stretch,
            run.run_dir,
        )
            .hash(&mut hasher);
        run.max_text_scale.map(f32::to_bits).hash(&mut hasher);
        (&run.family, run.letter_spacing.to_bits(), &run.features).hash(&mut hasher);
    }
    hasher.finish() | 1
}

fn optical_size<B: parley::Brush>(size: f32) -> StyleProperty<'static, B> {
    use parley::setting::{FontVariation, Tag};
    StyleProperty::FontVariations(parley::style::FontVariations::List(
        vec![FontVariation::new(Tag::new(b"opsz"), size)].into(),
    ))
}

pub(crate) fn text_extent(
    text: &crate::text::cache::ShapedText,
    lines: Option<usize>,
) -> (f32, f32) {
    let Some(limit) = lines else {
        return (text.text_width(), text.height());
    };
    let mut width: f32 = 0.0;
    let mut height = 0.0;
    for line in text.lines().take(limit) {
        let metrics = line.metrics();
        let gap = text.gap_at(line.text_range().end);
        width = width.max(metrics.advance - metrics.hanging_advance - gap);
        height = metrics.block_max_coord;
    }
    (width, height)
}

pub(crate) fn glyph_ink(
    font: &parley::FontData,
    size: f32,
    coordinates: &[i16],
    glyphs: &[Glyph],
    skew: f32,
    fringe: f32,
) -> Option<[f32; 4]> {
    use skrifa::{
        FontRef, GlyphId, MetadataProvider,
        instance::{NormalizedCoord, Size},
    };
    // Platform-outlined faces have no glyph bounds in their data; the outlines give ink.
    if crate::text::outlines::external(font) {
        let b = crate::text::outlines::run_ink(font, size, coordinates, f64::from(skew), glyphs)
            .unwrap_or([0.0; 4]);
        return Some(if b == [0.0; 4] {
            b
        } else {
            [
                b[0] - fringe,
                b[1] - fringe,
                b[2] - b[0] + 2.0 * fringe,
                b[3] - b[1] + 2.0 * fringe,
            ]
        });
    }
    let font = FontRef::from_index(font.data.as_ref(), font.index).ok()?;
    let coordinates: Vec<_> = coordinates
        .iter()
        .map(|value| NormalizedCoord::from_bits(*value))
        .collect();
    let metrics = font.glyph_metrics(Size::new(size), coordinates.as_slice());
    let mut bounds: Option<[f32; 4]> = None;
    for glyph in glyphs {
        let id = GlyphId::new(glyph.id);
        let ink = match metrics.bounds(id) {
            Some(ink) => ink,
            // A variable or CFF face is measured from the drawn outline, and a blank glyph
            // (a space) draws none: no ink, not an unknown one.
            None if blank(&font, id, &coordinates) => continue,
            None => return None,
        };
        if ink.x_min == ink.x_max || ink.y_min == ink.y_max {
            continue;
        }
        let next = [
            glyph.x + ink.x_min + (skew * ink.y_min).min(skew * ink.y_max),
            glyph.y - ink.y_max,
            glyph.x + ink.x_max + (skew * ink.y_min).max(skew * ink.y_max),
            glyph.y - ink.y_min,
        ];
        bounds = Some(match bounds {
            Some(old) => [
                old[0].min(next[0]),
                old[1].min(next[1]),
                old[2].max(next[2]),
                old[3].max(next[3]),
            ],
            None => next,
        });
    }
    // Keep an antialiasing fringe; missing font metrics conservatively disable culling.
    Some(
        bounds
            .map(|b| {
                [
                    b[0] - fringe,
                    b[1] - fringe,
                    b[2] - b[0] + 2.0 * fringe,
                    b[3] - b[1] + 2.0 * fringe,
                ]
            })
            .unwrap_or([0.0; 4]),
    )
}

/// Whether `glyph` has an outline that draws nothing.
fn blank(
    font: &skrifa::FontRef,
    glyph: skrifa::GlyphId,
    coordinates: &[skrifa::instance::NormalizedCoord],
) -> bool {
    use skrifa::{
        MetadataProvider,
        instance::Size,
        outline::{DrawSettings, pen::ControlBoundsPen},
    };
    font.outline_glyphs().get(glyph).is_some_and(|outline| {
        let mut pen = ControlBoundsPen::default();
        outline
            .draw(
                DrawSettings::unhinted(Size::unscaled(), coordinates),
                &mut pen,
            )
            .is_ok()
            && pen.bounding_box().is_none()
    })
}

impl crate::scene::canvas::Shaper for Renderer {
    fn shape(
        &mut self,
        text: &str,
        font: &crate::scene::canvas::Font,
        rtl: bool,
    ) -> crate::scene::canvas::Shaped {
        shape_canvas(
            &mut self.fonts,
            &mut self.text,
            self.locale,
            &self.font_faces,
            &self.theme_families,
            text,
            font,
            rtl,
        )
    }
}

/// One line of canvas text, unwrapped, in the given font and direction, outlined: the one path
/// both `fillText` and `measureText` take, so a measurement matches the drawing.
pub(crate) fn shape_canvas(
    fonts: &mut parley::FontContext,
    contexts: &mut parley::LayoutContext<crate::text::RunBrush>,
    locale: Option<parley::style::Language>,
    faces: &std::collections::HashMap<String, Vec<String>>,
    theme: &ThemeFamilies,
    text: &str,
    font: &crate::scene::canvas::Font,
    rtl: bool,
) -> crate::scene::canvas::Shaped {
    use parley::PositionedLayoutItem;
    use parley::setting::{FontFeature, Tag};
    let family = Renderer::canvas_stack(faces, theme, font);
    let marks = super::marks::families(fonts, text, &family, &[]);
    let mut builder = contexts.ranged_builder(fonts, text, 1.0, true);
    builder.set_base_direction(if rtl {
        parley::BaseDirection::Rtl
    } else {
        parley::BaseDirection::Ltr
    });
    builder.push_default(StyleProperty::FontSize(font.size));
    builder.push_default(optical_size(font.size));
    builder.push_default(StyleProperty::FontWeight(FontWeight::new(font.weight)));
    builder.push_default(StyleProperty::FontStyle(match font.slant {
        crate::scene::canvas::Slant::Normal => FontStyle::Normal,
        crate::scene::canvas::Slant::Italic => FontStyle::Italic,
        crate::scene::canvas::Slant::Oblique(angle) => FontStyle::Oblique(Some(angle)),
    }));
    builder.push_default(StyleProperty::TextWrapMode(parley::TextWrapMode::NoWrap));
    builder.push_default(StyleProperty::Locale(locale));
    builder.push_default(family);
    for (range, family) in marks {
        builder.push(family, range);
    }
    if font.letter_spacing != 0.0 {
        builder.push_default(StyleProperty::LetterSpacing(font.letter_spacing));
    }
    if font.word_spacing != 0.0 {
        builder.push_default(StyleProperty::WordSpacing(font.word_spacing));
    }
    if font.width != 1.0 {
        builder.push_default(StyleProperty::FontWidth(
            parley::style::FontWidth::from_ratio(font.width),
        ));
    }
    // `fontVariantCaps` in the runtime's order, by the font's own OpenType features.
    let caps: &[&[u8; 4]] = match font.caps {
        1 => &[b"smcp"],
        2 => &[b"c2sc", b"smcp"],
        3 => &[b"pcap"],
        4 => &[b"c2pc", b"pcap"],
        5 => &[b"unic"],
        6 => &[b"titl"],
        _ => &[],
    };
    let features: Vec<FontFeature> = caps
        .iter()
        .map(|tag| FontFeature::new(Tag::new(tag), 1))
        .chain((!font.kerning).then(|| FontFeature::new(Tag::new(b"kern"), 0)))
        .collect();
    if !features.is_empty() {
        builder.push_default(StyleProperty::FontFeatures(
            parley::style::FontFeatures::List(features.into()),
        ));
    }
    let mut layout = builder.build(text);
    layout.break_all_lines(None);
    let mut outline = kurbo::BezPath::new();
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(glyph_run) = item else {
                continue;
            };
            let run = glyph_run.run();
            // Names the face each run resolved to, to compare a symbol's advance on device.
            if log::log_enabled!(target: "lingxia_view", log::Level::Debug) {
                let font = run.font();
                let face = crate::text::fonts::postscript_name(font.data.as_ref(), font.index);
                let range = run.text_range();
                log::debug!(
                    target: "lingxia_view",
                    "canvas font: {:?} in {} advances {:?}",
                    &text[range],
                    face.as_deref().unwrap_or("?"),
                    glyph_run.glyphs().map(|g| g.advance).collect::<Vec<_>>()
                );
            }
            let mut advance = glyph_run.offset();
            let glyphs: Vec<Glyph> = glyph_run
                .glyphs()
                .map(|g| {
                    let glyph = Glyph {
                        id: g.id,
                        x: advance + g.x,
                        y: -g.y,
                    };
                    advance += g.advance;
                    glyph
                })
                .collect();
            let coords: Vec<i16> = run
                .normalized_coords()
                .iter()
                .map(|v| v.to_bits())
                .collect();
            let skew = f64::from(run.synthesis().skew().unwrap_or(0.0).to_radians().tan());
            if let Some(path) = crate::text::outlines::glyph_path(
                run.font(),
                run.font_size(),
                &coords,
                skew,
                crate::text::outlines::emboldens(run),
                &glyphs,
            ) {
                outline.extend(path.elements().iter().copied());
            }
        }
    }
    let metrics = layout.root_span_metrics();
    crate::scene::canvas::Shaped {
        outline,
        width: f64::from(layout.full_width()),
        ascent: metrics.map_or(0.0, |m| f64::from(m.ascent)),
        descent: metrics.map_or(0.0, |m| f64::from(m.descent)),
    }
}

impl Renderer {
    /// Declared faces (once loaded) in order, then the generic: the theme pack's face for `sans`,
    /// `serif` and `mono` when the page registered it, and the platform's generic after it.
    pub(crate) fn font_stack(
        faces: &std::collections::HashMap<String, Vec<String>>,
        theme: &ThemeFamilies,
        family: &crate::text::style::Family,
    ) -> parley::style::FontFamily<'static> {
        let names: &[std::sync::Arc<str>] = match family {
            crate::text::style::Family::Named(names, _) => names,
            _ => &[],
        };
        Self::stack(faces, theme, names.iter().map(|name| name.as_ref()), family)
    }

    fn stack<'a>(
        faces: &std::collections::HashMap<String, Vec<String>>,
        theme: &'a ThemeFamilies,
        names: impl Iterator<Item = &'a str>,
        family: &crate::text::style::Family,
    ) -> parley::style::FontFamily<'static> {
        use parley::style::{FontFamily, FontFamilyName};
        let themed = family.theme_slot().and_then(|slot| theme[slot].as_deref());
        let list: Vec<FontFamilyName<'static>> = names
            .chain(themed)
            .filter_map(|name| faces.get(name))
            .flatten()
            .map(|face| FontFamilyName::Named(std::borrow::Cow::Owned(face.clone())))
            .chain([FontFamilyName::Generic(family.generic())])
            .collect();
        if list.len() == 1 {
            FontFamily::Single(FontFamilyName::Generic(family.generic()))
        } else {
            FontFamily::List(std::borrow::Cow::Owned(list))
        }
    }

    /// A canvas font's families in order: each declared face the page registered, then the generic.
    pub(crate) fn canvas_stack(
        faces: &std::collections::HashMap<String, Vec<String>>,
        theme: &ThemeFamilies,
        font: &crate::scene::canvas::Font,
    ) -> parley::style::FontFamily<'static> {
        Self::stack(
            faces,
            theme,
            font.families.iter().map(|name| name.as_ref()),
            &font.generic,
        )
    }

    /// Shape one record's text at the system text scale; the cache keys every shaping input.
    pub(crate) fn shape(
        &mut self,
        record: &Record,
        style: &TextStyle,
        text: &str,
        runs: &[(std::ops::Range<usize>, &TextStyle)],
    ) -> Option<crate::text::cache::ShapedText> {
        self.shape_inner(record, style, text, runs, true, None)
    }

    /// As [`Self::shape`], with no gap at the two `edges` of what an input method composes: its
    /// letters would jump when they become characters.
    pub(crate) fn shape_composing(
        &mut self,
        record: &Record,
        style: &TextStyle,
        text: &str,
        runs: &[(std::ops::Range<usize>, &TextStyle)],
        edges: Option<[usize; 2]>,
    ) -> Option<crate::text::cache::ShapedText> {
        self.shape_inner(record, style, text, runs, true, edges)
    }

    fn shape_inner(
        &mut self,
        record: &Record,
        style: &TextStyle,
        text: &str,
        runs: &[(std::ops::Range<usize>, &TextStyle)],
        cache: bool,
        edges: Option<[usize; 2]>,
    ) -> Option<crate::text::cache::ShapedText> {
        if !matches!(
            record.tag,
            tag::TEXT
                | tag::BUTTON
                | tag::INPUT
                | tag::TEXTAREA
                | tag::CHECKBOX
                | tag::SWITCH
                | tag::SELECT
        ) {
            return None;
        }
        // Keep inherited values in author units; scaling inherited output again
        // would compound with every nested layout container.
        #[cfg(feature = "dev")]
        if style.max_text_scale == Some(1.0) && text.chars().count() > 40 {
            log::warn!(
                target: "lingxia_view",
                "VIEW_TEXT_SCALE: text-scale-none on a long text run ({} chars); reserve it for graphics or fixed-size controls",
                text.chars().count()
            );
        }
        let scaled_font_size = self.text_scale.map_capped(style.size, style.max_text_scale);
        let text_ratio = if style.size > 0.0 {
            scaled_font_size / style.size
        } else {
            1.0
        };
        let line_height = style.line_height.map(|height| height * text_ratio);
        let letter_spacing = style.letter_spacing * text_ratio;
        let font_size = scaled_font_size;
        let (weight, slant, word_break, overflow_wrap) = (
            style.weight,
            style.slant,
            style.word_break,
            style.overflow_wrap,
        );

        // A field as wide as its template, a control's fixed label and hidden text keep to it.
        let autospace = style.autospace
            && record.tag != tag::SELECT
            && record.number(field::SECURE) != Some(1.0)
            && !record.has(field::SIZE_TEXT)
            && !record.has(field::DISPLAY_VALUE);
        let started = std::time::Instant::now();
        let auto_dir = record.string(field::DIRECTION) == Some("auto");
        let nowrap = style.nowrap || matches!(record.tag, tag::INPUT);
        let shaping = cache.then(|| {
            let hash = runs_hash(runs)
                ^ if auto_dir { 0x2545_f491_4f6c_dd1d } else { 0 }
                ^ match style.run_dir {
                    crate::text::style::RunDirection::Inherit => 0,
                    crate::text::style::RunDirection::Auto => 0x9e37_79b9_7f4a_7c15,
                    crate::text::style::RunDirection::Ltr => 0x517c_c1b7_2722_0a95,
                    crate::text::style::RunDirection::Rtl => 0x94d0_49bb_1331_11eb,
                };
            crate::text::cache::Key::shaping(
                text,
                (font_size, letter_spacing),
                weight,
                line_height,
                (style.family.clone(), slant, style.stretch),
                (word_break, overflow_wrap, nowrap, &style.features),
                style.rtl,
            )
            .with_runs(hash)
            .with_autospace(autospace, edges)
        });
        let measure = shaping.as_ref().map(|key| {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            key.hash(&mut hasher);
            auto_dir.hash(&mut hasher);
            hasher.finish()
        });
        let key = shaping.filter(|key| key.cacheable());
        if let Some(cached) = key.as_ref().and_then(|key| self.text_cache.get(key)) {
            self.text_time += started.elapsed();
            return Some(match measure {
                Some(measure) => cached.with_measure(measure),
                None => cached,
            });
        }
        let shaped = {
            // Isolate inline runs with authored `dir="auto"|"ltr"|"rtl"` using FSI/LRI/RLI…PDI.
            let isolate_runs = runs.iter().any(|(_, run)| {
                matches!(
                    run.run_dir,
                    crate::text::style::RunDirection::Ltr | crate::text::style::RunDirection::Rtl
                )
            }) || (runs
                .iter()
                .any(|(_, run)| run.run_dir == crate::text::style::RunDirection::Auto)
                && (style.rtl || text.bytes().any(|b| b >= 0x80)));
            let (isolated_text, isolated_runs);
            let (shaped_text, shaped_runs): (&str, &[(std::ops::Range<usize>, &TextStyle)]) =
                if isolate_runs {
                    let mut out = String::with_capacity(text.len() + runs.len() * 6);
                    let mut mapped = Vec::with_capacity(runs.len());
                    let mut cursor = 0usize;
                    for (range, run) in runs {
                        if range.start > cursor {
                            out.push_str(&text[cursor..range.start]);
                        }
                        if let Some(open) = run.run_dir.isolate_open() {
                            out.push(open);
                            let start = out.len();
                            out.push_str(&text[range.clone()]);
                            let end = out.len();
                            out.push('\u{2069}');
                            mapped.push((start..end, *run));
                        } else {
                            let start = out.len();
                            out.push_str(&text[range.clone()]);
                            let end = out.len();
                            mapped.push((start..end, *run));
                        }
                        cursor = range.end;
                    }
                    if cursor < text.len() {
                        out.push_str(&text[cursor..]);
                    }
                    isolated_text = out;
                    isolated_runs = mapped;
                    (&isolated_text, &isolated_runs)
                } else {
                    (text, runs)
                };
            let borders = if autospace {
                crate::text::autospace::borders(shaped_text, style, shaped_runs, edges)
            } else {
                Vec::new()
            };
            let gaps: Vec<_> = borders
                .into_iter()
                .map(|border| {
                    let at = border.before.start;
                    let next = shaped_runs.partition_point(|(range, _)| range.end <= at);
                    let (size, spacing) = match shaped_runs.get(next) {
                        Some((range, run)) if range.start <= at => {
                            let size = self.text_scale.map_capped(run.size, run.max_text_scale);
                            let ratio = if run.size > 0.0 { size / run.size } else { 1.0 };
                            (size, run.letter_spacing * ratio)
                        }
                        _ => (font_size, letter_spacing),
                    };
                    (border, size * crate::text::autospace::SPACE, spacing)
                })
                .collect();
            let layout = {
                let breaks = crate::text::breaks::overrides(shaped_text, word_break == 1);
                let stack =
                    |family| Self::font_stack(&self.font_faces, &self.theme_families, family);
                let family = stack(&style.family);
                let families: Vec<_> = (shaped_runs.iter())
                    .map(|(range, run)| (range.clone(), stack(&run.family)))
                    .collect();
                let marks =
                    super::marks::families(&mut self.fonts, shaped_text, &family, &families);
                let mut builder = self
                    .text
                    .ranged_builder(&mut self.fonts, shaped_text, 1.0, true);
                builder.set_line_break_override(breaks.as_deref());
                // `dir="auto"` editors and text follow their first strong character; others the box.
                builder.set_base_direction(if auto_dir {
                    parley::BaseDirection::Auto
                } else if style.rtl {
                    parley::BaseDirection::Rtl
                } else {
                    parley::BaseDirection::Ltr
                });
                builder.push_default(StyleProperty::FontSize(font_size));
                builder.push_default(optical_size(font_size));
                builder.push_default(StyleProperty::LetterSpacing(letter_spacing));
                builder.push_default(StyleProperty::FontStyle(slant.font_style()));
                if style.stretch != 1000 {
                    builder.push_default(StyleProperty::FontWidth(
                        parley::style::FontWidth::from_ratio(f32::from(style.stretch) / 1000.0),
                    ));
                }
                if nowrap {
                    builder.push_default(StyleProperty::TextWrapMode(parley::TextWrapMode::NoWrap));
                }
                builder.push_default(StyleProperty::OverflowWrap(match overflow_wrap {
                    1 => parley::OverflowWrap::BreakWord,
                    2 => parley::OverflowWrap::Anywhere,
                    _ => parley::OverflowWrap::Normal,
                }));
                builder.push_default(StyleProperty::WordBreak(match word_break {
                    1 => parley::WordBreak::BreakAll,
                    2 => parley::WordBreak::KeepAll,
                    _ => parley::WordBreak::Normal,
                }));
                builder.push_default(StyleProperty::FontWeight(FontWeight::new(weight)));
                if !style.features.is_empty() {
                    builder
                        .push_default(StyleProperty::FontFeatures(style.features.as_str().into()));
                }
                builder.push_default(StyleProperty::Locale(self.locale));
                builder.push_default(family);
                if let Some(height) = line_height {
                    builder.push_default(StyleProperty::LineHeight(LineHeight::Absolute(height)));
                }
                for (position, (range, run)) in shaped_runs.iter().enumerate() {
                    let range = range.clone();
                    let run_size = self.text_scale.map_capped(run.size, run.max_text_scale);
                    builder.push(StyleProperty::FontSize(run_size), range.clone());
                    builder.push(optical_size(run_size), range.clone());
                    builder.push(
                        StyleProperty::FontWeight(FontWeight::new(run.weight)),
                        range.clone(),
                    );
                    builder.push(
                        StyleProperty::FontStyle(run.slant.font_style()),
                        range.clone(),
                    );
                    if run.stretch != style.stretch {
                        builder.push(
                            StyleProperty::FontWidth(parley::style::FontWidth::from_ratio(
                                f32::from(run.stretch) / 1000.0,
                            )),
                            range.clone(),
                        );
                    }
                    if run.letter_spacing != style.letter_spacing {
                        let ratio = if run.size > 0.0 {
                            run_size / run.size
                        } else {
                            1.0
                        };
                        builder.push(
                            StyleProperty::LetterSpacing(run.letter_spacing * ratio),
                            range.clone(),
                        );
                    }
                    if run.features != style.features {
                        builder.push(
                            StyleProperty::FontFeatures(run.features.as_str().into()),
                            range.clone(),
                        );
                    }
                    // The brush names the run, so glyph runs split where paint changes.
                    builder.push(StyleProperty::Brush(position as u16 + 1), range);
                }
                for (range, family) in families {
                    builder.push(family, range);
                }
                for (range, family) in marks {
                    if line_height.is_some() {
                        // The line keeps the first font's baseline: the marks take no room of theirs.
                        let none = StyleProperty::LineHeight(LineHeight::Absolute(0.0));
                        builder.push(none, range.clone());
                    }
                    builder.push(family, range);
                }
                for (border, space, spacing) in &gaps {
                    builder.push(
                        StyleProperty::LetterSpacing(spacing + space),
                        border.before.clone(),
                    );
                }
                let mut layout = builder.build(shaped_text);
                layout.break_all_lines(None);
                layout
            };
            #[cfg(test)]
            {
                self.text_cache.shaped += 1;
            }
            let gaps: Vec<_> = gaps
                .into_iter()
                .map(|(border, space, _)| (border, space))
                .collect();
            let places = crate::text::lines::Places::locate(
                &layout,
                &crate::text::breaks::link_spans(shaped_text),
                &gaps,
            );
            match key {
                Some(key) => self.text_cache.insert(key, layout, places),
                None => crate::text::cache::ShapedText::owned(layout, places),
            }
        };
        self.text_time += started.elapsed();
        Some(match measure {
            Some(measure) => shaped.with_measure(measure),
            None => shaped,
        })
    }

    /// The CSS `ch` unit: the advance of "0" in the node's (scaled) font, with its numeric
    /// features, so `tabular-nums` fields size to the digits they show.
    pub(crate) fn zero_advance(&mut self, style: &TextStyle) -> f32 {
        self.text_advance(style, "0")
    }

    /// The widest of `template`'s lines in the node's font, each digit counted as the font's
    /// widest digit: the room a date or time field needs for any value it can show.
    pub(crate) fn template_advance(&mut self, style: &TextStyle, template: &str) -> f32 {
        let mut widest = (0.0, '0');
        for digit in '0'..='9' {
            let advance = self.text_advance(style, digit.encode_utf8(&mut [0; 4]));
            if advance > widest.0 {
                widest = (advance, digit);
            }
        }
        let digit = widest.1.to_string();
        template
            .lines()
            .map(|line| {
                self.text_advance(style, &line.replace(|c: char| c.is_ascii_digit(), &digit))
            })
            .fold(0.0, f32::max)
    }

    fn text_advance(&mut self, style: &TextStyle, text: &str) -> f32 {
        let scaled = self.text_scale.map_capped(style.size, style.max_text_scale);
        let key = crate::text::cache::Key::shaping(
            text,
            (scaled, 0.0),
            style.weight,
            None,
            (style.family.clone(), style.slant, style.stretch),
            (0, 0, false, &style.features),
            false,
        );
        if let Some(advance) = self.advances.get(&key) {
            return *advance;
        }
        let advance = self.measure_advance(style, text);
        if self.advances.len() >= ADVANCES {
            self.advances.clear();
        }
        self.advances.insert(key, advance);
        advance
    }

    fn measure_advance(&mut self, style: &TextStyle, text: &str) -> f32 {
        let family = Self::font_stack(&self.font_faces, &self.theme_families, &style.family);
        let marks = super::marks::families(&mut self.fonts, text, &family, &[]);
        let mut builder = self.text.ranged_builder(&mut self.fonts, text, 1.0, true);
        if !style.features.is_empty() {
            builder.push_default(StyleProperty::FontFeatures(style.features.as_str().into()));
        }
        let scaled = self.text_scale.map_capped(style.size, style.max_text_scale);
        builder.push_default(StyleProperty::FontSize(scaled));
        builder.push_default(optical_size(scaled));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(style.weight)));
        builder.push_default(StyleProperty::Locale(self.locale));
        builder.push_default(StyleProperty::FontStyle(style.slant.font_style()));
        builder.push_default(family);
        for (range, family) in marks {
            builder.push(family, range);
        }
        let mut layout = builder.build(text);
        layout.break_all_lines(None);
        layout.full_width()
    }

    /// The longest prefix plus an ellipsis that fits `lines` lines of `width`, or `None` if all fits.
    pub(crate) fn ellipsize(
        &mut self,
        record: &Record,
        style: &TextStyle,
        text: &str,
        runs: &[(std::ops::Range<usize>, &TextStyle)],
        width: f32,
        lines: Option<usize>,
    ) -> Option<crate::text::cache::ShapedText> {
        // Runs keep their styles up to the cut; the ellipsis takes the last kept run's.
        let clipped = |end: usize, total: usize| -> Vec<(std::ops::Range<usize>, &TextStyle)> {
            let mut kept: Vec<_> = runs
                .iter()
                .filter(|(range, _)| range.start < end || (end == 0 && range.start == 0))
                .map(|(range, run)| (range.start..range.end.min(end), *run))
                .collect();
            if let Some(last) = kept.last_mut() {
                last.0.end = total;
            }
            kept
        };
        let fits = |cache: &mut crate::text::cache::TextCache,
                    layout: &mut crate::text::cache::ShapedText| {
            cache.break_lines(
                layout,
                if style.nowrap { None } else { Some(width) },
                None,
                Default::default(),
            );
            // One word wider than the box still breaks into one line: a single line must fit too.
            // A line past the limit with nothing on it, as after a final newline, loses nothing.
            lines.is_none_or(|limit| {
                layout.len() <= limit
                    || layout
                        .lines()
                        .skip(limit)
                        .all(|line| line.text_range().is_empty())
            }) && (!(style.nowrap || lines == Some(1)) || layout.width() <= width + 0.5)
        };
        let mut whole = self.shape(record, style, text, runs)?;
        // Entries are evicted, never reused, so an entry id names one shaped text.
        let shape = whole
            .shape_id()
            .map(|shape| (shape, width, lines, style.nowrap));
        if let Some(cut) = shape.and_then(|key| self.text_cache.cut(key)) {
            return cut;
        }
        let cut = 'cut: {
            if fits(&mut self.text_cache, &mut whole) {
                break 'cut None;
            }
            // What is left has gaps only where the whole has them, and that may have none for
            // letters the cut takes away.
            let gapless = (style.autospace && crate::text::autospace::has_rtl(text)).then(|| {
                let mut style = style.clone();
                style.autospace = false;
                style
            });
            let style = gapless.as_ref().unwrap_or(style);
            // Where a character as a reader counts them ends: never inside an emoji or an accent.
            let mut ends: Vec<usize> = icu_segmenter::GraphemeClusterSegmenter::new()
                .segment_str(text)
                .collect();
            ends.pop();
            let prefix = |count: usize| text[..ends[count]].trim_end();
            let set = |this: &mut Self, prefix: &str, tail: &str| {
                let text = format!("{prefix}{tail}");
                let runs = clipped(prefix.len(), text.len());
                let mut layout = this.shape_inner(record, style, &text, &runs, false, None)?;
                let fits = fits(&mut this.text_cache, &mut layout);
                Some((layout, fits))
            };
            // How many characters fit with no ellipsis, which grows with their count; the whole
            // text is known not to fit.
            let (mut low, mut high) = (0, ends.len().saturating_sub(1));
            while low < high {
                let middle = (low + high).div_ceil(2);
                let bare = prefix(middle);
                if bare.is_empty() || set(self, bare, "")?.1 {
                    low = middle;
                } else {
                    high = middle - 1;
                }
            }
            // With one it does not: how wide the ellipsis is depends on the character before it.
            // So the last few are tried one by one, and only the rest by halves.
            const TRIED: usize = 32;
            let mut best = None;
            let near = low.saturating_sub(TRIED);
            let mut last = "";
            while best.is_none() && low > near {
                let kept = prefix(low);
                if kept != last {
                    let (layout, fits) = set(self, kept, "\u{2026}")?;
                    best = fits.then_some(layout);
                    last = kept;
                }
                low -= 1;
            }
            let (mut low, mut high) = (0, if best.is_none() { low } else { 0 });
            while low < high {
                let middle = (low + high).div_ceil(2);
                match set(self, prefix(middle), "\u{2026}")? {
                    (layout, true) => {
                        best = Some(layout);
                        low = middle;
                    }
                    _ => high = middle - 1,
                }
            }
            match best {
                Some(best) => Some(best),
                None => Some(set(self, "", "\u{2026}")?.0),
            }
        };
        if let Some(key) = shape {
            self.text_cache.keep_cut(key, cut.clone());
        }
        cut
    }
}

#[cfg(test)]
mod optical_size_tests {
    use parley::fontique::Blob;
    use parley::{FontContext, LayoutContext, PositionedLayoutItem, StyleProperty};

    /// For each glyph run, which variation coordinates are off default; and the line's width.
    fn shape(face: Vec<u8>, size: f32, optical: bool) -> (Vec<Vec<bool>>, f32) {
        let mut fonts = FontContext::new();
        let family = fonts
            .collection
            .register_fonts(Blob::new(std::sync::Arc::new(face)), None)[0]
            .0;
        let name = fonts.collection.family_name(family).unwrap().to_owned();
        let mut text = LayoutContext::<super::super::RunBrush>::new();
        let mut builder = text.ranged_builder(&mut fonts, "Hamburgefonstiv", 1.0, true);
        builder.push_default(StyleProperty::FontSize(size));
        builder.push_default(StyleProperty::FontFamily(name.as_str().into()));
        if optical {
            builder.push_default(super::optical_size(size));
        }
        let mut layout = builder.build("Hamburgefonstiv");
        layout.break_all_lines(None);
        let coords = layout
            .lines()
            .flat_map(|line| line.items().collect::<Vec<_>>())
            .filter_map(|item| match item {
                PositionedLayoutItem::GlyphRun(run) => Some(
                    run.run()
                        .normalized_coords()
                        .iter()
                        .map(|c| *c != Default::default())
                        .collect(),
                ),
                _ => None,
            })
            .collect();
        (coords, layout.full_width())
    }

    #[test]
    fn a_face_without_an_opsz_axis_is_shaped_as_before() {
        let face = include_bytes!("../session/tests/wide.ttf").to_vec();
        let (coords, width) = shape(face.clone(), 17.0, true);
        assert!(coords.iter().all(Vec::is_empty), "{coords:?}");
        assert_eq!(width, shape(face, 17.0, false).1);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_system_face_takes_its_optical_size_from_the_drawn_size() {
        let face = std::fs::read("/System/Library/Fonts/SFNS.ttf").unwrap();
        let (body, body_width) = shape(face.clone(), 17.0, true);
        let (_, display_width) = shape(face, 17.0, false);
        assert!(body.iter().all(|coords| coords.contains(&true)), "{body:?}");
        // The text cut sets wider than the display cut SF defaults to.
        assert!(
            body_width > display_width,
            "{body_width} vs {display_width}"
        );
    }
}
