//! The material under a tab bar that floats over the page: the page beneath, blurred and
//! tinted with the page theme's `surface`. The core draws it so the bar takes the page's own
//! theme on every platform; the host draws only the bar's items over it.
use crate::platform::ChromeShape;
use crate::scene::node::ClipSnapshot;
use crate::scene::paint::Paint;
use kurbo::Affine;

/// Blur radius in logical pixels.
const BLUR: f32 = 24.0;
/// Colour kept vivid through the blur, so the content under the bar still reads as its own.
const SATURATION: f32 = 1.4;
/// How much `surface` covers the blurred page: the backdrop's luma clamp (`DARK_LUMA_CLAMP`,
/// `LIGHT_LUMA_CLAMP`) already pulls the page toward the appearance, so this is the least tint that
/// still holds the bar's items at 4.5:1 over a mid-grey page, and more of the page reads through.
const TINT_ALPHA_LIGHT: u8 = 0xB8;
const TINT_ALPHA_DARK: u8 = 0x99;
const LIGHT_LUMA_CLAMP: [f32; 2] = [0.65, 1.0];
const DARK_LUMA_CLAMP: [f32; 2] = [0.0, 0.28];
/// A pill's chrome glass: the page's `regular` with no lens bevel and a thin light rim, so the bar
/// reads as a sheet rather than a lens.
const PILL_EDGE: f32 = 2.0;
/// In light and dark, as the system's bar draws it.
const PILL_RIM: [f32; 2] = [0.165, 0.21];
/// The pill's hairline: `text` at this alpha.
const HAIRLINE_ALPHA: u8 = 0x14;
/// A solid pill's lift: offset y, blur and alpha of each layer.
const SOLID_SHADOWS: [(f32, f32, u8); 2] = [(4.0, 16.0, 0x1A), (1.0, 2.0, 0x0F)];

/// What the bar's material is drawn in: the theme's `surface` and `text`, and one device pixel
/// in logical units.
#[derive(Clone, Copy)]
pub(crate) struct BarInk {
    pub surface: [u8; 4],
    pub text: [u8; 4],
    pub hairline: f32,
}

/// The glass of a pill-shaped bar: the theme's `regular` material as a sheet, guarded for the
/// bar's own items.
pub(crate) fn bar_glass(
    dark: bool,
    solid: bool,
    palette: &crate::theme::Palette,
) -> Option<crate::scene::glass::ResolvedGlassMaterial> {
    let mut glass = crate::scene::glass::resolve_from_theme("regular", dark, solid, palette)?;
    // The native cells own presses. Pointer motion must not invalidate the bar.
    glass.interactive = false;
    glass.refraction = 0.0;
    glass.dispersion = 0.0;
    glass.edge_width = PILL_EDGE;
    glass.rim_color = [1.0, 1.0, 1.0, PILL_RIM[usize::from(dark)]];
    // The hairline paints over every tier.
    glass.fallback_border[3] = 0.0;
    glass.chrome = true;
    let range = crate::scene::glass::tab_bar_ink_range(palette);
    glass.text_range = range;
    for channel in &mut glass.fallback_fill[..3] {
        *channel = channel.clamp(range[0], range[1]);
    }
    Some(glass)
}

/// Paints for the tab bar over a `width` x `height` page (logical pixels), or none. A host that
/// reports the bar's `shape` gets the material in it (a floating pill gets a pill); otherwise
/// the band the bottom inset covers past the system area, full width. None under a solid bar.
#[cfg(test)]
pub(crate) fn paints(
    ink: BarInk,
    dark: bool,
    size: [f32; 2],
    shape: Option<ChromeShape>,
    insets_bottom: f32,
    safe_area_bottom: f32,
) -> Vec<Paint> {
    paints_with_glass(
        ink,
        dark,
        size,
        shape,
        insets_bottom,
        safe_area_bottom,
        None,
    )
}

/// `pill_glass`: a pill's material, and how much of a lens its selected cell is (`0..=1`).
pub(crate) fn paints_with_glass(
    ink: BarInk,
    dark: bool,
    [width, height]: [f32; 2],
    shape: Option<ChromeShape>,
    insets_bottom: f32,
    safe_area_bottom: f32,
    pill_glass: Option<(crate::scene::glass::ResolvedGlassMaterial, f32)>,
) -> Vec<Paint> {
    let (bounds, radius) = match shape {
        Some(ChromeShape { solid: true, .. }) => return Vec::new(),
        Some(ChromeShape {
            rect: [x, y, w, h],
            radius,
            ..
        }) => {
            let (left, top) = (x.max(0.0), y.max(0.0));
            let (right, bottom) = ((x + w).min(width), (y + h).min(height));
            if !(right > left && bottom > top) {
                return Vec::new();
            }
            ([left, top, right - left, bottom - top], radius)
        }
        None => {
            let band = insets_bottom.min(height);
            if !(band > safe_area_bottom && band > 0.0 && width > 0.0) {
                return Vec::new();
            }
            ([0.0, height - band, width, band], 0.0)
        }
    };
    let surface = ink.surface;
    let [tr, tg, tb, _] = ink.text;
    let hairline = Paint::Border {
        color: [tr, tg, tb, HAIRLINE_ALPHA],
        bounds,
        widths: [ink.hairline; 4],
        radius,
        corners: None,
        style: crate::scene::border::LineStyle::Solid,
    };
    if pill_glass.is_some_and(|(m, _)| m.mode == crate::scene::glass::GlassTier::Solid) {
        let [r, g, b, _] = surface;
        let mut paints = vec![Paint::Transform(Affine::IDENTITY)];
        if radius > 0.0 {
            paints.extend(SOLID_SHADOWS.map(|(y, blur, alpha)| Paint::Shadow {
                shadow: crate::scene::shadow::BoxShadow {
                    offset_x: 0.0,
                    offset_y: y,
                    blur,
                    spread: 0.0,
                    color: String::new(),
                },
                color: [0, 0, 0, alpha],
                bounds,
                radius,
            }));
        }
        paints.push(Paint::Rect {
            color: [r, g, b, 255],
            bounds,
            radius,
            corners: None,
        });
        if radius > 0.0 {
            paints.push(hairline);
        }
        return paints;
    }
    if radius > 0.0
        && let Some((mut glass, cell_lens)) = pill_glass
    {
        glass.chrome_lens = shape.filter(|_| cell_lens > 0.0).and_then(|bar| {
            let [mut x, mut y, w, h] = bar.lens?;
            x += bar.rect[0] - bounds[0];
            y += bar.rect[1] - bounds[1];
            Some([x, y, w, h, cell_lens])
        });
        return vec![
            Paint::Transform(Affine::IDENTITY),
            Paint::Backdrop {
                node: 0,
                clip: ClipSnapshot {
                    bounds,
                    radius,
                    radii: None,
                    transform: None,
                },
                blur: glass.blur_radius,
                saturation: glass.saturation,
                opacity: 1.0,
                glass: Some(Box::new(glass)),
                glass_shapes: None,
                brightness_clamp: None,
            },
            Paint::PopBackdrop,
            hairline,
        ];
    }
    let [r, g, b, _] = surface;
    let alpha = if dark {
        TINT_ALPHA_DARK
    } else {
        TINT_ALPHA_LIGHT
    };
    vec![
        Paint::Transform(Affine::IDENTITY),
        Paint::Backdrop {
            node: 0,
            clip: ClipSnapshot {
                bounds,
                radius,
                radii: None,
                transform: None,
            },
            blur: BLUR,
            saturation: SATURATION,
            opacity: 1.0,
            glass: None,
            glass_shapes: None,
            brightness_clamp: Some(if dark {
                DARK_LUMA_CLAMP
            } else {
                LIGHT_LUMA_CLAMP
            }),
        },
        Paint::Rect {
            color: [r, g, b, alpha],
            bounds,
            radius,
            corners: None,
        },
        Paint::PopBackdrop,
    ]
}

/// A rectangular bar uses a plain blur outside the glass pass. Whether this is one, flattened
/// or not.
pub(crate) fn cap_band(paints: &mut Vec<Paint>, cap: crate::scene::glass::GlassTier) -> bool {
    let [
        Paint::Transform(_),
        Paint::Backdrop { glass: None, .. },
        Paint::Rect { color, .. },
        Paint::PopBackdrop,
    ] = paints.as_mut_slice()
    else {
        return false;
    };
    if cap == crate::scene::glass::GlassTier::Solid {
        color[3] = 255;
        paints.pop();
        paints.remove(1);
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Edge {
    /// A bar of the page's: only near the edge, and harder under a tall bar.
    Auto,
    /// The host's own bar, which always fades softly.
    Host,
}

impl Edge {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            _ => None,
        }
    }
}

/// Fade only a scroll already painted behind the bar. A scroll inside a
/// menu or a bar scrolling with its own content must not fade the page.
fn fade(
    [left, top, width, height]: [f32; 4],
    display: &crate::DisplayList,
    owner: Option<usize>,
    edge: Edge,
) -> Option<((usize, bool), Fade)> {
    // A standing capsule can cover a full-bleed scroll without covering either scroll end.
    if edge == Edge::Host && height >= width {
        return None;
    }
    let layer = |i: usize| {
        std::iter::successors(Some(i), |&p| display.retained.parents[p])
            .find(|&p| display.retained.top_layer[p])
    };
    let scope = owner.and_then(layer);
    let owner = owner.map(|i| &display.nodes[i]);
    let (alpha, bounds, upper, index, horizontal, thickness) = display
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            let scroll = node.scroll.as_ref()?;
            if (owner.is_none() && scroll.axis != crate::scene::node::ScrollAxis::Vertical)
                || node.opacity <= 0.0
                || layer(index) != scope
                // Match siblings inside an outer scroll without fading the
                // outer scroll that moves the entire section.
                || match owner {
                    Some(bar) => node.order >= bar.order || bar.scroll_parent != scroll.parent,
                    None => scroll.parent.is_some(),
                }
            {
                return None;
            }
            if over_picture(display, index) {
                return None;
            }
            // Work along the scroll axis, then transpose back to screen space.
            let horizontal = scroll.axis == crate::scene::node::ScrollAxis::Horizontal;
            let orient = |[x, y, w, h]: [f32; 4]| {
                if horizontal {
                    [y, x, h, w]
                } else {
                    [x, y, w, h]
                }
            };
            let [left, top, width, height] = orient([left, top, width, height]);
            let [x, y, w, h] = orient(node.visible_bounds);
            let reach = (height * 0.45).min(28.0);
            let offset = if horizontal && scroll.rtl {
                scroll.max_offset - scroll.offset
            } else {
                scroll.offset
            };
            if x > left + 0.5 || x + w < left + width - 0.5 || height <= 0.0 || width <= 0.0 {
                return None;
            }
            let bottom = top + height;
            let upper = if owner.is_some() {
                top - y < y + h - bottom
            } else {
                // Host capsules can move to the top on a wide tablet.
                top + bottom < display.height as f32 / display.scale
            };
            let (gap, remaining, bounds) = if upper {
                if bottom <= y || bottom + reach > y + h {
                    return None;
                }
                (top - y, offset, [x, y, w, bottom - y + reach])
            } else {
                if top <= y || top >= y + h || top - reach < y {
                    return None;
                }
                (
                    y + h - bottom,
                    scroll.max_offset - offset,
                    [x, top - reach, w, y + h - top + reach],
                )
            };
            if edge == Edge::Auto && gap > height.max(32.0) {
                return None;
            }
            let opacity = node.opacity * owner.map_or(1.0, |bar| bar.opacity);
            let alpha = edge_alpha(remaining, reach, opacity);
            (alpha > 0).then_some((alpha, orient(bounds), upper, index, horizontal, height))
        })
        .max_by_key(|(alpha, ..)| *alpha)?;
    let hard = edge == Edge::Auto && thickness >= 72.0;
    Some((
        (index, upper),
        Fade {
            horizontal,
            bounds,
            alpha,
            hard,
        },
    ))
}

struct Fade {
    horizontal: bool,
    bounds: [f32; 4],
    alpha: u8,
    hard: bool,
}

impl Fade {
    fn merge(&mut self, other: Self) {
        // Both rectangles terminate at the same edge of the same viewport.
        let along = if self.horizontal { 2 } else { 3 };
        if other.bounds[along] > self.bounds[along] {
            self.bounds = other.bounds;
        }
        self.alpha = self.alpha.max(other.alpha);
        self.hard |= other.hard;
    }

    fn paint(self, [r, g, b, _]: [u8; 4], upper: bool) -> Paint {
        let alpha = if self.hard {
            self.alpha.saturating_mul(2)
        } else {
            self.alpha
        };
        let gradient = crate::scene::gradient::BackgroundGradient::edge_fade(
            [r, g, b, alpha],
            upper,
            self.horizontal,
            self.hard,
        );
        Paint::Gradient {
            gradient: std::sync::Arc::new(gradient),
            bounds: self.bounds,
            radius: 0.0,
            corners: None,
        }
    }
}

/// Whether a picture or video lies behind the whole scroll: a fade into any one colour would lay a
/// fog over it, and the glass alone sets the bar apart.
fn over_picture(display: &crate::DisplayList, scroll: usize) -> bool {
    let parents = &display.retained.parents;
    let of = &display.nodes[scroll];
    let [x, y, w, h] = of.visible_bounds;
    display.nodes.iter().enumerate().any(|(i, node)| {
        let [nx, ny, nw, nh] = node.visible_bounds;
        matches!(node.tag, "image" | "video")
            && node.order < of.order
            && node.opacity > 0.0
            && nx <= x + 0.5
            && ny <= y + 0.5
            && nx + nw >= x + w - 0.5
            && ny + nh >= y + h - 0.5
            && std::iter::successors(parents[scroll], |&p| parents[p])
                .any(|p| parents[i] == Some(p))
    })
}

/// The colour a scroll's content fades into: the nearest solid background it sits on, else the
/// page's canvas.
fn ground(display: &crate::DisplayList, scroll: usize) -> [u8; 4] {
    let retained = &display.retained;
    std::iter::successors(Some(scroll), |&i| retained.parents[i])
        .find_map(
            |i| match &retained.commands[retained.paint_styles[i].background?] {
                Paint::Rect {
                    color: color @ [_, _, _, 255],
                    ..
                } => Some(*color),
                _ => None,
            },
        )
        .unwrap_or(display.canvas)
}

/// `plate`: a solid host bar's box, which `host` has no material for.
pub(crate) fn page_edges(
    display: &mut crate::DisplayList,
    host: &mut Vec<Paint>,
    plate: Option<[f32; 4]>,
) {
    let mut effects = std::collections::HashMap::<_, (usize, Fade, Affine)>::new();
    let mut owners = std::collections::HashSet::new();
    let mut matrix = Affine::IDENTITY;
    for (at, paint) in display.commands.iter().enumerate() {
        if let Paint::Transform(transform) = paint {
            matrix = *transform;
        }
        let Paint::Backdrop {
            node,
            clip,
            glass: Some(material),
            ..
        } = paint
        else {
            continue;
        };
        if material.mode == crate::scene::glass::GlassTier::Solid {
            continue;
        }
        // A mixed or oversized group emits separate child backdrops.
        // The toolbar still owns one edge, independent of batching.
        let retained = &display.retained;
        let Some(owner) = retained.paint_styles.get(*node).and_then(|style| {
            if style.glass_edge.is_some() {
                Some(*node)
            } else {
                retained.parents[*node].filter(|&p| retained.glass_groups[p].is_some())
            }
        }) else {
            continue;
        };
        let Some(edge) = retained.paint_styles[owner].glass_edge else {
            continue;
        };
        let bar = &display.nodes[owner];
        if !owners.insert(owner)
            || bar.modal
            || bar.scroll.is_some()
            || bar.opacity <= 0.0
            || bar.visible_bounds[2] <= 0.0
            || bar.visible_bounds[3] <= 0.0
        {
            continue;
        }
        // Draw the shared fade before the first bar so it never veils an
        // earlier sibling's labels, even when the host also owns a tab bar.
        let bounds = if owner == *node {
            let Ok(bounds) = crate::scene::paint::transformed_bounds(clip.bounds, matrix) else {
                continue;
            };
            bounds
        } else {
            bar.bounds
        };
        if let Some((key, effect)) = fade(bounds, display, Some(owner), edge) {
            if let Some((_, first, _)) = effects.get_mut(&key) {
                first.merge(effect);
            } else {
                effects.insert(key, (at, effect, matrix));
            }
        }
    }
    let bar = match host.get(1) {
        Some(Paint::Backdrop { clip, .. }) => Some(clip.bounds),
        _ => plate,
    };
    if let Some(bounds) = bar
        && let Some((key, effect)) = fade(bounds, display, None, Edge::Host)
    {
        if let Some((_, first, _)) = effects.get_mut(&key) {
            first.merge(effect);
        } else {
            if host.is_empty() {
                host.push(Paint::Transform(Affine::IDENTITY));
            }
            host.insert(1, effect.paint(ground(display, key.0), key.1));
        }
    }
    if effects.is_empty() {
        return;
    }
    let mut effects: Vec<_> = effects.into_iter().collect();
    effects.sort_unstable_by_key(|(_, (at, ..))| *at);
    for ((scroll, upper), (at, fade, matrix)) in effects.into_iter().rev() {
        let effect = fade.paint(ground(display, scroll), upper);
        let paints = if matrix == Affine::IDENTITY {
            vec![effect]
        } else {
            vec![
                Paint::Transform(Affine::IDENTITY),
                effect,
                Paint::Transform(matrix),
            ]
        };
        display.insert_before_paint(at, paints);
    }
}

fn edge_alpha(remaining: f32, reach: f32, opacity: f32) -> u8 {
    let t = (remaining / reach.max(1.0)).clamp(0.0, 1.0);
    (112.0 * t * t * (3.0 - 2.0 * t) * opacity.clamp(0.0, 1.0)).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    const SURFACE: [u8; 4] = [250, 250, 250, 255];
    const INK: BarInk = BarInk {
        surface: SURFACE,
        text: [23, 32, 51, 255],
        hairline: 0.5,
    };
    const PAGE: [f32; 2] = [400.0, 800.0];

    /// The material's clip and tint: bounds and radius of each.
    fn drawn(paints: &[Paint]) -> Option<([f32; 4], f32, [f32; 4], f32)> {
        match paints {
            [
                Paint::Transform(_),
                Paint::Backdrop { clip, .. },
                Paint::Rect {
                    color: [250, 250, 250, TINT_ALPHA_LIGHT],
                    bounds,
                    radius,
                    ..
                },
                Paint::PopBackdrop,
            ] => Some((clip.bounds, clip.radius, *bounds, *radius)),
            _ => None,
        }
    }

    #[test]
    fn shared_edges_keep_the_tallest_bounds_and_strongest_style() {
        let mut fade = Fade {
            horizontal: false,
            bounds: [0.0, 0.0, 160.0, 72.0],
            alpha: 96,
            hard: false,
        };
        fade.merge(Fade {
            horizontal: false,
            bounds: [0.0, 0.0, 160.0, 90.0],
            alpha: 48,
            hard: true,
        });
        assert_eq!(fade.bounds[3], 90.0);
        assert_eq!(fade.alpha, 96);
        assert!(fade.hard);
    }

    #[test]
    fn side_controls_follow_horizontal_content() {
        let module = crate::session::tests::source(
            "function render(){return h('view',{style:{width:240,height:100}},h('scroll',{style:{overflowX:'auto',width:240,height:100}},h('view',{style:{width:500,height:100,flexShrink:0}})),h('view',{style:{position:'absolute',top:0,left:0,width:48,height:48,glass:'regular',scrollEdgeEffect:'auto'}}))}",
        );
        let mut page = crate::ViewSession::new(&module).unwrap();
        let first = page.layout(240, 100, 1.0).unwrap();
        let scroll = first.nodes.iter().find_map(|n| n.scroll.as_ref()).unwrap();
        let offsets = std::collections::HashMap::from([(scroll.id.clone(), 24.0)]);
        let mut moved = page
            .prepare_native(240, 100, 1.0, false, Some(&offsets), Ok)
            .unwrap();
        page_edges(&mut moved, &mut Vec::new(), None);
        assert!(
            moved.commands.iter().any(
                |p| matches!(p,Paint::Gradient{bounds,..} if bounds[2]<80.0 && bounds[3]==100.0)
            )
        );
    }

    #[test]
    fn nested_demo_tracks_its_inner_scroll_only() {
        let module = crate::session::tests::source(
            "function render(){return h('scroll',{},h('view',{style:{height:500}},h('scroll',{style:{height:160}},h('view',{style:{height:400}})),h('view',{style:{position:'absolute',top:0,left:0,width:80,height:44,glass:'regular',scrollEdgeEffect:'auto'}})))}",
        );
        let mut page = crate::ViewSession::new(&module).unwrap();
        let first = page.layout(160, 240, 1.0).unwrap();
        let inner = first
            .nodes
            .iter()
            .filter_map(|node| node.scroll.as_ref())
            .find(|scroll| scroll.parent.is_some())
            .unwrap();
        let offsets = std::collections::HashMap::from([(inner.id.clone(), 24.0)]);
        let mut moved = page
            .prepare_native(160, 240, 1.0, false, Some(&offsets), Ok)
            .unwrap();
        page_edges(&mut moved, &mut Vec::new(), None);
        assert!(
            moved
                .commands
                .iter()
                .any(|p| matches!(p, Paint::Gradient { .. }))
        );
    }

    #[test]
    fn standing_capsule_leaves_both_scroll_ends_clear() {
        let module = crate::session::tests::source(
            "function render(){return h('scroll',{style:{width:400,height:240}},h('view',{style:{height:500}}))}",
        );
        let mut page = crate::ViewSession::new(&module).unwrap();
        let mut display = page.layout(400, 240, 1.0).unwrap();
        // With just More, the capsule is square. A lying bar has at least two cells.
        for height in [136., 72.] {
            let shape = ChromeShape {
                rect: [8., 120. - height / 2., 72., height],
                radius: 36.,
                lens: Some([4., 4., 64., 64.]),
                solid: false,
            };
            let mut host = paints(INK, false, [400., 240.], Some(shape), 0., 0.);
            page_edges(&mut display, &mut host, None);
            assert!(matches!(host.get(1), Some(Paint::Backdrop { .. })));
            let mut solid = Vec::new();
            page_edges(&mut display, &mut solid, Some(shape.rect));
            assert!(solid.is_empty());
        }
    }

    #[test]
    fn a_solid_capsule_draws_only_the_fade_its_glass_would() {
        let module = crate::session::tests::source(
            "function render(){return h('scroll',{style:{width:400,height:240}},h('view',{style:{height:500}}))}",
        );
        let mut page = crate::ViewSession::new(&module).unwrap();
        let mut display = page.layout(400, 240, 1.0).unwrap();
        let mut drawn = |shape: Option<ChromeShape>| {
            let mut host = paints(INK, false, [400., 240.], shape, 92., 28.);
            let plate = shape.filter(|bar| bar.solid).map(|bar| bar.rect);
            page_edges(&mut display, &mut host, plate);
            let Some(Paint::Gradient { bounds, .. }) = host.get(1) else {
                panic!("the scroll fades under the bar");
            };
            (*bounds, host.len())
        };
        let glass = ChromeShape {
            rect: [100., 148., 200., 64.],
            radius: 32.,
            ..Default::default()
        };
        let solid = ChromeShape {
            solid: true,
            ..glass
        };
        let fade = [0., 120., 400., 120.];
        assert_eq!(drawn(Some(glass)), (fade, 5));
        assert_eq!(drawn(Some(solid)), (fade, 2), "no material");
        assert_eq!(drawn(None), (fade, 5), "a strip keeps its band");
    }

    #[test]
    fn host_capsule_moves_the_fade_to_the_top_without_a_bottom_inset() {
        let module = crate::session::tests::source(
            "function render(){return h('scroll',{style:{width:160,height:240}},h('view',{style:{height:500}}))}",
        );
        let mut page = crate::ViewSession::new(&module).unwrap();
        let first = page.layout(160, 240, 1.0).unwrap();
        let id = first
            .nodes
            .iter()
            .find_map(|node| node.scroll.as_ref())
            .unwrap()
            .id
            .clone();
        let shape = ChromeShape {
            rect: [16., 24., 128., 48.],
            radius: 24.,
            lens: None,
            solid: false,
        };
        let mut host = paints(INK, false, [160., 240.], Some(shape), 0., 0.);
        assert!(fade(shape.rect, &first, None, Edge::Host).is_none());
        let offsets = std::collections::HashMap::from([(id, 24.)]);
        let mut moved = page
            .prepare_native(160, 240, 1., false, Some(&offsets), Ok)
            .unwrap();
        page_edges(&mut moved, &mut host, None);
        assert!(
            matches!(host.get(1), Some(Paint::Gradient { bounds, .. }) if bounds[1] == 0. && bounds[3] > 72.)
        );
    }

    #[test]
    fn top_bar_fades_only_after_the_scroll_moves_under_it() {
        let module = crate::session::tests::source(
            "function render(){return h('view',{style:{width:160,height:240}},h('scroll',{style:{width:160,height:240}},h('view',{style:{height:500}})),h('view',{style:{position:'absolute',top:0,left:0,width:72,height:48,glass:'regular',scrollEdgeEffect:'auto'}}),h('view',{style:{position:'absolute',top:0,left:88,width:72,height:64,glass:'regular',scrollEdgeEffect:'auto'}}))}",
        );
        let mut page = crate::ViewSession::new(&module).unwrap();
        let mut first = page.layout(160, 240, 1.0).unwrap();
        let id = first
            .nodes
            .iter()
            .find_map(|node| node.scroll.as_ref())
            .unwrap()
            .id
            .clone();
        page_edges(&mut first, &mut Vec::new(), None);
        assert!(
            !first
                .commands
                .iter()
                .any(|p| matches!(p, Paint::Gradient { .. }))
        );
        let offsets = std::collections::HashMap::from([(id, 24.0)]);
        let mut moved = page
            .prepare_native(160, 240, 1.0, false, Some(&offsets), Ok)
            .unwrap();
        page_edges(&mut moved, &mut Vec::new(), None);
        assert!(moved.commands.windows(2).any(|pair| matches!(pair,
            [Paint::Gradient { bounds, .. }, Paint::Backdrop { glass: Some(_), .. }]
                if bounds[1] == 0.0 && bounds[3] > 64.0
        )));
        assert_eq!(
            moved
                .commands
                .iter()
                .filter(|p| matches!(p, Paint::Gradient { .. }))
                .count(),
            1
        );
        moved.composition_plan().unwrap();
    }

    #[test]
    fn the_edge_fades_into_the_ground_behind_the_scroll() {
        for (background, expected) in [
            ("", None),
            ("backgroundColor:'#102030',", Some([16, 32, 48])),
            ("backgroundColor:'#10203080',", None),
        ] {
            let module = crate::session::tests::source(&format!(
                "function render(){{return h('view',{{style:{{{background}width:160,height:240}}}},h('scroll',{{style:{{width:160,height:240}}}},h('view',{{style:{{height:500}}}})),h('view',{{style:{{position:'absolute',top:0,left:0,width:72,height:48,glass:'regular',scrollEdgeEffect:'auto'}}}}))}}"
            ));
            let mut page = crate::ViewSession::new(&module).unwrap();
            let first = page.layout(160, 240, 1.0).unwrap();
            let id = first
                .nodes
                .iter()
                .find_map(|node| node.scroll.as_ref())
                .unwrap()
                .id
                .clone();
            let offsets = std::collections::HashMap::from([(id, 24.0)]);
            let mut moved = page
                .prepare_native(160, 240, 1.0, false, Some(&offsets), Ok)
                .unwrap();
            page_edges(&mut moved, &mut Vec::new(), None);
            let color = moved
                .commands
                .iter()
                .find_map(|p| match p {
                    Paint::Gradient {
                        gradient, bounds, ..
                    } => gradient.linear_at(*bounds, [80.0, 0.0]),
                    _ => None,
                })
                .unwrap();
            let [r, g, b, _] = moved.canvas;
            assert_eq!(color[..3], expected.unwrap_or([r, g, b]), "{background}");
            assert!(color[3] > 0);
        }
    }

    #[test]
    fn content_over_a_picture_does_not_fade_into_the_canvas() {
        for (height, fades) in [(240, false), (120, true)] {
            let module = crate::session::tests::source(&format!(
                "function render(){{return h('view',{{style:{{width:160,height:240}}}},h('image',{{src:'photo.png',alt:'',style:{{position:'absolute',top:0,left:0,width:160,height:{height}}}}}),h('scroll',{{style:{{width:160,height:240}}}},h('view',{{style:{{height:500}}}})),h('view',{{style:{{position:'absolute',top:0,left:0,width:72,height:48,glass:'regular',scrollEdgeEffect:'auto'}}}}))}}"
            ));
            let mut page = crate::ViewSession::new(&module).unwrap();
            let first = page.layout(160, 240, 1.0).unwrap();
            let id = first
                .nodes
                .iter()
                .find_map(|node| node.scroll.as_ref())
                .unwrap()
                .id
                .clone();
            let offsets = std::collections::HashMap::from([(id, 24.0)]);
            let mut moved = page
                .prepare_native(160, 240, 1.0, false, Some(&offsets), Ok)
                .unwrap();
            page_edges(&mut moved, &mut Vec::new(), None);
            let faded = moved
                .commands
                .iter()
                .any(|p| matches!(p, Paint::Gradient { .. }));
            assert_eq!(faded, fades, "a picture {height} tall");
        }
    }

    #[test]
    fn the_scroll_edge_clears_as_the_last_row_settles() {
        assert_eq!(edge_alpha(-1.0, 24.0, 1.0), 0);
        assert_eq!(edge_alpha(0.0, 24.0, 1.0), 0);
        assert_eq!(edge_alpha(12.0, 24.0, 1.0), 56);
        assert_eq!(edge_alpha(24.0, 24.0, 1.0), 112);
        assert_eq!(edge_alpha(250.0, 24.0, 0.5), 56);
    }

    #[test]
    fn plain_band_stays_eligible_while_the_budget_suppresses_blur() {
        use crate::scene::glass::GlassTier;
        let mut band = paints(INK, false, PAGE, None, 83.0, 34.0);
        assert!(cap_band(&mut band, GlassTier::Liquid));
        assert!(drawn(&band).is_some());
        assert!(cap_band(&mut band, GlassTier::Solid));
        assert!(matches!(
            band.as_slice(),
            [Paint::Transform(_), Paint::Rect { color: SURFACE, .. }]
        ));
        assert!(!cap_band(&mut Vec::new(), GlassTier::Liquid));
    }

    #[test]
    fn solid_chrome_never_samples_the_page() {
        let mut glass = crate::scene::glass::ResolvedGlassMaterial::shipped("regular", false);
        glass.mode = crate::scene::glass::GlassTier::Solid;
        let paints = paints_with_glass(INK, false, PAGE, None, 80.0, 20.0, Some((glass, 0.0)));
        assert!(matches!(
            paints.as_slice(),
            [Paint::Transform(_), Paint::Rect { color: SURFACE, .. }]
        ));
    }

    #[test]
    fn without_a_shape_the_bottom_chrome_band_gets_a_full_width_material() {
        assert!(
            paints(INK, false, PAGE, None, 34.0, 34.0).is_empty(),
            "the home indicator alone"
        );
        assert!(paints(INK, false, PAGE, None, 0.0, 0.0).is_empty());
        let band = [0.0, 717.0, 400.0, 83.0];
        assert_eq!(
            drawn(&paints(INK, false, PAGE, None, 83.0, 34.0)),
            Some((band, 0.0, band, 0.0)),
            "the bar and the system area under it"
        );
    }

    #[test]
    fn a_floating_pill_gets_a_pill_and_no_band() {
        let pill = ChromeShape {
            rect: [60.0, 720.0, 280.0, 56.0],
            radius: 28.0,
            lens: None,
            solid: false,
        };
        let rect = pill.rect;
        assert_eq!(
            drawn(&paints(INK, false, PAGE, Some(pill), 100.0, 20.0)),
            Some((rect, 28.0, rect, 28.0)),
            "the reported shape wins over the inset band"
        );
        let past_the_edge = ChromeShape {
            rect: [-10.0, 780.0, 420.0, 40.0],
            radius: 0.0,
            lens: None,
            solid: false,
        };
        assert_eq!(
            drawn(&paints(INK, false, PAGE, Some(past_the_edge), 20.0, 0.0)),
            Some((
                [0.0, 780.0, 400.0, 20.0],
                0.0,
                [0.0, 780.0, 400.0, 20.0],
                0.0
            )),
            "clipped to the page"
        );
        let off_page = ChromeShape {
            rect: [0.0, 900.0, 400.0, 40.0],
            radius: 0.0,
            lens: None,
            solid: false,
        };
        assert!(paints(INK, false, PAGE, Some(off_page), 40.0, 0.0).is_empty());
    }

    /// Pages a bar floats over: white, black, mid-grey and saturated primaries.
    const PAGES: [[u8; 4]; 7] = [
        [255, 255, 255, 255],
        [0, 0, 0, 255],
        [128, 128, 128, 255],
        [255, 0, 0, 255],
        [0, 200, 0, 255],
        [0, 0, 255, 255],
        [255, 220, 0, 255],
    ];

    /// Items draw in `text`, selected or not (the accent marks the selected one).
    fn assert_items_read(palette: &crate::theme::Palette, ground: [u8; 4], least: f64, case: &str) {
        use lingxia_theme::{Rgba, Role, contrast};
        let [r, g, b, _] = palette.role(Role::Text);
        let ratio = contrast(Rgba([r, g, b, 255]), Rgba(ground));
        assert!(
            ratio >= least,
            "{case}: text at {ratio:.2}:1 over {ground:?}"
        );
    }

    #[test]
    fn only_the_selected_cell_refracts_the_page() {
        for dark in [false, true] {
            let palette = crate::theme::Palette::builtin(dark);
            let glass = bar_glass(dark, false, &palette).unwrap();
            assert!(!glass.interactive);
            assert_eq!(glass.chrome_lens, None);
            let lens = Some([60., 4., 56., 48.]);
            let bar = ChromeShape {
                rect: [60., 720., 280., 56.],
                radius: 28.,
                lens,
                solid: false,
            };
            let drawn = |cell_lens: f32| {
                let glass = Some((glass, cell_lens));
                let paints = paints_with_glass(INK, dark, PAGE, Some(bar), 100., 20., glass);
                match &paints[1] {
                    Paint::Backdrop { glass: Some(m), .. } => m.chrome_lens,
                    _ => panic!("the pill draws its glass second"),
                }
            };
            assert_eq!(drawn(0.5), Some([60., 4., 56., 48., 0.5]), "sliding");
            assert_eq!(drawn(0.0), None, "at rest the cell is flat");
            assert_eq!((glass.refraction, glass.dispersion), (0.0, 0.0));
            assert!(glass.edge_width <= PILL_EDGE);
            assert!(glass.chrome);
            let content =
                crate::scene::glass::resolve_from_theme("regular", dark, false, &palette).unwrap();
            assert!(!content.chrome, "page glass keeps the lens");
            assert_eq!(
                glass.tint_color, content.tint_color,
                "one glass for bar and page"
            );
        }
    }

    #[test]
    fn pill_items_read_on_its_solid_fill() {
        use crate::scene::glass::GlassTier;
        for dark in [false, true] {
            let palette = crate::theme::Palette::builtin(dark);
            let glass = bar_glass(dark, false, &palette).unwrap();
            assert_eq!(
                glass.mode,
                GlassTier::Liquid,
                "the default theme keeps its glass"
            );
            // Solid: the budget's floor draws the material's fallback fill.
            let fill = glass.fallback_fill.map(|c| (c * 255.0).round() as u8);
            assert_items_read(&palette, fill, 4.5, &format!("solid, dark {dark}"));
        }
    }

    #[test]
    fn strip_items_read_over_any_page() {
        use lingxia_theme::{Rgba, Role, over};
        for dark in [false, true] {
            let palette = crate::theme::Palette::builtin(dark);
            let [r, g, b, _] = palette.role(Role::Surface);
            let alpha = if dark {
                TINT_ALPHA_DARK
            } else {
                TINT_ALPHA_LIGHT
            };
            let [lo, hi] = if dark {
                DARK_LUMA_CLAMP
            } else {
                LIGHT_LUMA_CLAMP
            };
            for page in PAGES {
                // The page as the backdrop draws it: luma-clamped before the tint goes over.
                let mut blurred = crate::pixmap::Pixmap::new(1, 1);
                blurred.data_as_u8_slice_mut().copy_from_slice(&page);
                crate::scene::color_filter::Saturation::with_luma_clamp(SATURATION, lo, hi)
                    .unwrap()
                    .apply(&mut blurred);
                let mut clamped = [0u8; 4];
                clamped.copy_from_slice(blurred.data_as_u8_slice_mut());
                let ground = over(Rgba([r, g, b, alpha]), Rgba(clamped)).0;
                assert_items_read(&palette, ground, 4.5, &format!("strip, dark {dark}"));
            }
        }
    }
}
