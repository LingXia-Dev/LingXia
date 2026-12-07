//! Geometry for platform chrome drawn over a presented frame: whether a point
//! shows through a node's clips, and the selection handles' targets. Adapters
//! draw the chrome; these answers are the shared policy.
use serde::Deserialize;

/// Handle hit radius and the knob's offset below the line, in logical pixels.
const HANDLE_RADIUS: f64 = 22.0;
const HANDLE_KNOB: f64 = 8.0;
/// A handle grabs only touches at most this far above the line bottom.
const HANDLE_REACH_ABOVE: f64 = 4.0;

/// How adapters draw press and keyboard-focus feedback for the page's theme.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackStyle {
    /// ARGB over an unstyled pressed node's clipped shape. A node with a
    /// `pressedStyle` repaints itself and gets no overlay.
    pub press_overlay: u32,
    /// ARGB stroke of the keyboard focus ring.
    pub focus_ring: u32,
    /// Ring stroke width, logical pixels.
    pub focus_ring_width: f32,
    /// ARGB of text selection handles.
    pub selection_handle: u32,
    /// ARGB background and text of host notices over the page (a slow first load).
    pub notice_background: u32,
    pub notice_text: u32,
}

impl FeedbackStyle {
    pub fn for_palette(palette: &crate::theme::Palette, dark: bool) -> Self {
        use lingxia_theme::Role;
        let argb = |[r, g, b, a]: [u8; 4]| u32::from_be_bytes([a, r, g, b]);
        Self {
            press_overlay: argb(Self::press_layer(palette, dark)),
            focus_ring: argb(palette.role(Role::Focus)),
            focus_ring_width: 2.0,
            selection_handle: argb(palette.role(Role::Accent)),
            notice_background: argb(palette.role(Role::SurfaceOverlay)),
            notice_text: argb(palette.role(Role::Text)),
        }
    }

    /// RGBA press state layer: the text colour at 13% over light pages, 20% over dark ones.
    pub(crate) fn press_layer(palette: &crate::theme::Palette, dark: bool) -> [u8; 4] {
        let [r, g, b, _] = palette.role(lingxia_theme::Role::Text);
        [r, g, b, if dark { 0x33 } else { 0x22 }]
    }
}

#[derive(Deserialize)]
struct Clip {
    bounds: Option<[f64; 4]>,
    #[serde(default)]
    radius: f64,
    radii: Option<serde_json::Value>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Geometry {
    anchor: Option<[f64; 4]>,
    caret: Option<[f64; 4]>,
    content_bounds: Option<[f64; 4]>,
    /// A static selection whose ends lie in different texts: the clips over each end.
    #[serde(default)]
    end_clips: Option<[Vec<Clip>; 2]>,
}

#[derive(Default, Deserialize)]
struct Input {
    #[serde(default)]
    geometry: Option<Geometry>,
}

/// The fields of a frame snapshot node that chrome geometry reads.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChromeNode {
    bounds: Option<[f64; 4]>,
    visible_bounds: Option<[f64; 4]>,
    #[serde(default)]
    radius: f64,
    radii: Option<serde_json::Value>,
    #[serde(default)]
    clips: Vec<Clip>,
    #[serde(default)]
    input: Option<Input>,
    /// A static-text selection exposes the same geometry as an editor's.
    #[serde(default)]
    text_selection: Option<Geometry>,
}

impl ChromeNode {
    fn geometry(&self) -> Option<&Geometry> {
        self.input
            .as_ref()
            .and_then(|input| input.geometry.as_ref())
            .or(self.text_selection.as_ref())
    }

    /// A static-text selection may span several texts: its ends and their handles live
    /// anywhere in its content, bounded only by the clips the texts share.
    fn spans_texts(&self) -> bool {
        self.input
            .as_ref()
            .is_none_or(|input| input.geometry.is_none())
            && self.text_selection.is_some()
    }

    /// Whether a handle at a logical point shows: an end in another text shows through
    /// that text's own clips, which differ from this node's when the ends are in different
    /// scrolls.
    fn shows(&self, which: usize, x: f64, y: f64) -> bool {
        if let Some(ends) = self.end_clips() {
            return all_inside(ends[which].iter(), x, y);
        }
        if self.spans_texts() && !inside(self.bounds, 0.0, None, x, y) {
            within_clips(self, x, y)
        } else {
            contains(self, x, y, false)
        }
    }

    fn end_clips(&self) -> Option<&[Vec<Clip>; 2]> {
        self.text_selection
            .as_ref()
            .filter(|_| self.spans_texts())?
            .end_clips
            .as_ref()
    }

    /// The clips a dragged static-selection end stays inside: those over both ends, so an
    /// end can cross between scrolls their common ancestors hold.
    fn drag_clips(&self) -> Vec<&Clip> {
        match self.end_clips() {
            Some([anchor, caret]) => anchor
                .iter()
                .filter(|clip| caret.iter().any(|other| other.bounds == clip.bounds))
                .collect(),
            None => self.clips.iter().collect(),
        }
    }
}

impl ChromeNode {
    pub fn parse(json: &str) -> Result<Self, String> {
        serde_json::from_str(json).map_err(|e| format!("VIEW_CHROME: {e}"))
    }

    /// The shape fields of an in-process node, as `parse` reads them from its JSON.
    pub fn from_snapshot(node: &crate::scene::node::NodeSnapshot) -> Self {
        let bounds = |bounds: [f32; 4]| Some(bounds.map(f64::from));
        let radii = |radii: Option<[[f32; 2]; 4]>| radii.map(|radii| serde_json::json!(radii));
        Self {
            bounds: bounds(node.bounds),
            visible_bounds: bounds(node.visible_bounds),
            radius: f64::from(node.radius),
            radii: radii(node.radii),
            clips: node
                .clips
                .iter()
                .map(|clip| Clip {
                    bounds: bounds(clip.bounds),
                    radius: f64::from(clip.radius),
                    radii: radii(clip.radii),
                })
                .collect(),
            input: None,
            text_selection: None,
        }
    }
}

/// Per-corner radii (top-left, top-right, bottom-right, bottom-left), CSS-scaled
/// to fit; `None` for malformed radii.
fn radii(
    corners: Option<&serde_json::Value>,
    radius: f64,
    width: f64,
    height: f64,
) -> Option<[[f64; 2]; 4]> {
    let uniform = radius.min(width.min(height) / 2.0).max(0.0);
    let mut result = [[uniform; 2]; 4];
    if let Some(corners) = corners {
        let corners = corners.as_array().filter(|c| c.len() == 4)?;
        for (slot, pair) in result.iter_mut().zip(corners) {
            let pair = pair.as_array().filter(|p| p.len() == 2)?;
            let (rx, ry) = (pair[0].as_f64()?, pair[1].as_f64()?);
            if !rx.is_finite() || !ry.is_finite() || rx < 0.0 || ry < 0.0 {
                return None;
            }
            *slot = if rx == 0.0 || ry == 0.0 {
                [0.0; 2]
            } else {
                [rx, ry]
            };
        }
    }
    let sums = [
        (result[0][0] + result[1][0], width),
        (result[3][0] + result[2][0], width),
        (result[0][1] + result[3][1], height),
        (result[1][1] + result[2][1], height),
    ];
    let factor = sums
        .iter()
        .filter(|(sum, _)| *sum > 0.0)
        .fold(1.0f64, |factor, (sum, side)| factor.min(side / sum));
    for corner in &mut result {
        corner[0] *= factor;
        corner[1] *= factor;
    }
    Some(result)
}

fn inside(
    bounds: Option<[f64; 4]>,
    radius: f64,
    corners: Option<&serde_json::Value>,
    x: f64,
    y: f64,
) -> bool {
    let Some([left, top, width, height]) = bounds else {
        return false;
    };
    if ![x, y, left, top, width, height]
        .iter()
        .all(|v| v.is_finite())
        || width <= 0.0
        || height <= 0.0
        || x < left
        || y < top
        || x >= left + width
        || y >= top + height
    {
        return false;
    }
    let Some(radii) = radii(corners, radius, width, height) else {
        return false;
    };
    for (index, [rx, ry]) in radii.iter().enumerate() {
        if *rx == 0.0 || *ry == 0.0 {
            continue;
        }
        let right = index == 1 || index == 2;
        let bottom = index >= 2;
        let cx = if right { left + width - rx } else { left + rx };
        let cy = if bottom { top + height - ry } else { top + ry };
        if (if right { x > cx } else { x < cx }) && (if bottom { y > cy } else { y < cy }) {
            let (dx, dy) = ((x - cx) / rx, (y - cy) / ry);
            return dx * dx + dy * dy <= 1.0;
        }
    }
    true
}

/// Whether chrome anchored at a logical point shows through every ancestor clip.
pub fn within_clips(node: &ChromeNode, x: f64, y: f64) -> bool {
    all_inside(node.clips.iter(), x, y)
}

fn all_inside<'a>(mut clips: impl Iterator<Item = &'a Clip>, x: f64, y: f64) -> bool {
    clips.all(|clip| inside(clip.bounds, clip.radius, clip.radii.as_ref(), x, y))
}

/// Whether chrome anchored at a logical point would show: inside the node's
/// visible bounds (and its own corners when `own_radius`) and every clip.
pub fn contains(node: &ChromeNode, x: f64, y: f64, own_radius: bool) -> bool {
    inside(node.visible_bounds.or(node.bounds), 0.0, None, x, y)
        && (!own_radius || inside(node.bounds, node.radius, node.radii.as_ref(), x, y))
        && within_clips(node, x, y)
}

/// A rounded rectangle in logical pixels: left, top, width, height, then the
/// (rx, ry) radii of the top-left, top-right, bottom-right and bottom-left corners.
pub type RoundedRect = [f32; 12];

fn rounded(bounds: [f64; 4], radii: [[f64; 2]; 4]) -> RoundedRect {
    let mut out = [0.0; 12];
    for (slot, value) in out
        .iter_mut()
        .zip(bounds.iter().chain(radii.iter().flatten()))
    {
        *slot = *value as f32;
    }
    out
}

/// Press and focus feedback for a node: its own shape first, then the masks it is
/// drawn inside (the visible bounds, then each ancestor clip), the way GPU paint
/// clips it. `None` when nothing of it would show.
pub fn feedback_shape(node: &ChromeNode) -> Option<Vec<RoundedRect>> {
    let own = node.bounds?;
    let own_radii = radii(node.radii.as_ref(), node.radius, own[2], own[3])?;
    let mut shapes = vec![
        rounded(own, own_radii),
        rounded(node.visible_bounds.unwrap_or(own), [[0.0; 2]; 4]),
    ];
    for clip in &node.clips {
        let bounds = clip.bounds?;
        shapes.push(rounded(
            bounds,
            radii(clip.radii.as_ref(), clip.radius, bounds[2], bounds[3])?,
        ));
    }
    shapes
        .iter()
        .all(|s| s.iter().all(|v| v.is_finite()) && s[2] > 0.0 && s[3] > 0.0)
        .then_some(shapes)
}

/// A handle's line: center x, line bottom, line middle.
pub type Endpoint = [f64; 3];

/// The anchor (0) or caret (1) handle position; `None` when that end is
/// scrolled out of the editor's content or clipped away.
pub fn endpoint(node: &ChromeNode, which: usize) -> Option<Endpoint> {
    let geometry = node.geometry()?;
    let [x, y, width, height] = if which == 0 {
        geometry.anchor?
    } else {
        geometry.caret?
    };
    let [cl, ct, cw, ch] = geometry.content_bounds?;
    let (center, bottom, middle) = (x + width / 2.0, y + height, y + height / 2.0);
    let visible = [center, bottom, middle].iter().all(|v| v.is_finite())
        && center >= cl
        && center <= cl + cw
        && bottom > ct
        && bottom <= ct + ch + 0.5
        && node.shows(which.min(1), center, bottom - 0.5);
    visible.then_some([center, bottom, middle])
}

/// The handle a touch at a logical point grabs: which end and its endpoint.
/// The anchor handle exists only for a range selection.
pub fn handle_hit(node: &ChromeNode, x: f64, y: f64, collapsed: bool) -> Option<(usize, Endpoint)> {
    if node.end_clips().is_none() && !within_clips(node, x, y) {
        return None;
    }
    let mut best = HANDLE_RADIUS * HANDLE_RADIUS;
    let mut hit = None;
    for which in usize::from(collapsed)..2 {
        let Some(end) = endpoint(node, which) else {
            continue;
        };
        if y < end[1] - HANDLE_REACH_ABOVE {
            continue;
        }
        let distance = (x - end[0]).powi(2) + (y - end[1] - HANDLE_KNOB).powi(2);
        if distance < best {
            best = distance;
            hit = Some((which, end));
        }
    }
    hit
}

/// Where a dragged handle queries the editor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragPoint {
    /// Clamped into the visible part of the editor's content.
    pub point: [f64; 2],
    /// -1/0/1 per axis when the finger is beyond the content edge.
    pub edge: [i32; 2],
    /// False when the clamped point is clipped away; skip this query.
    pub visible: bool,
}

/// `None` when the editor has no visible content left; the drag ends. A static-text
/// selection's end may leave its text for another, so only the clips bound it.
pub fn drag_point(node: &ChromeNode, x: f64, y: f64) -> Option<DragPoint> {
    let [cl, ct, cw, ch] = node.geometry()?.content_bounds?;
    let (mut left, mut top, mut right, mut bottom) = if node.spans_texts() {
        (f64::MIN, f64::MIN, f64::MAX, f64::MAX)
    } else {
        let [bl, bt, bw, bh] = node.visible_bounds?;
        (
            bl.max(cl),
            bt.max(ct),
            (bl + bw).min(cl + cw),
            (bt + bh).min(ct + ch),
        )
    };
    if node.spans_texts() {
        for [l, t, w, h] in node.drag_clips().into_iter().filter_map(|clip| clip.bounds) {
            (left, top) = (left.max(l), top.max(t));
            (right, bottom) = (right.min(l + w), bottom.min(t + h));
        }
    }
    if right - left < 1.0 || bottom - top < 1.0 {
        return None;
    }
    let point = [
        x.min(right - 0.5).max(left + 0.5),
        y.min(bottom - 0.5).max(top + 0.5),
    ];
    let axis = |v: f64, start: f64, size: f64| {
        if v < start {
            -1
        } else if v > start + size {
            1
        } else {
            0
        }
    };
    Some(DragPoint {
        point,
        edge: [axis(x, cl, cw), axis(y, ct, ch)],
        visible: if node.end_clips().is_some() {
            all_inside(node.drag_clips().into_iter(), point[0], point[1])
        } else {
            node.shows(0, point[0], point[1])
        },
    })
}

#[cfg(test)]
#[path = "chrome_tests.rs"]
mod tests;
