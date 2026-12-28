//! Automation queries over the semantic projection: the CSS subset test
//! locators emit, matched against a virtual element per node, answered in
//! the same JSON shape as a WebView DOM query.
use super::projection::{Projection, Role, SemanticNode};
use crate::scene::node::NodeSnapshot;
use serde_json::{Value, json};

/// Selector forms GPU pages answer; anything else is rejected by name.
pub const SUPPORTED: &str = "tag names (button, a, input, textarea, img, h1-h6, ul, li, dialog, div, span), [data-testid=\"…\"], [data-*], [data-*=\"…\"] and [data-*^=\"…\"] (authored data-* props), [role=\"…\"], [aria-label=\"…\"], authored ARIA states ([aria-pressed=\"true\"], -selected, -expanded, -busy, -invalid, -required, -checked), [aria-activedescendant], [aria-current], [placeholder=\"…\"], [type=\"…\"], [href], descendant chains of these (`A B`), comma lists of those, and `aria-ref=eN` alone (a snapshot ref)";

#[derive(Debug, PartialEq)]
enum AttrMatch {
    Present,
    Exact(String),
    Prefix(String),
}

#[derive(Debug, PartialEq)]
struct Simple {
    tag: Option<String>,
    attributes: Vec<(String, AttrMatch)>,
}

fn unsupported(selector: &str) -> String {
    format!("E_SELECTOR_UNSUPPORTED: `{selector}` on a GPU page; supported: {SUPPORTED}")
}

fn simple(source: &str) -> Result<Simple, String> {
    let source = source.trim();
    let tag_end = source.find('[').unwrap_or(source.len());
    let tag = &source[..tag_end];
    if !tag.chars().all(|c| c.is_ascii_alphanumeric())
        || (tag.is_empty() && tag_end == source.len())
    {
        return Err(unsupported(source));
    }
    let mut attributes = Vec::new();
    let mut rest = &source[tag_end..];
    while !rest.is_empty() {
        let inner = rest.strip_prefix('[').ok_or_else(|| unsupported(source))?;
        let close = closing_bracket(inner).ok_or_else(|| unsupported(source))?;
        let body = inner[..close].trim();
        let unquote = |raw: &str| {
            let value = raw.trim();
            let unquoted = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
                .unwrap_or(value);
            unescape(unquoted)
        };
        let (name, matcher) = if let Some((name, value)) = body.split_once("^=") {
            (name.trim(), AttrMatch::Prefix(unquote(value)))
        } else if let Some((name, value)) = body.split_once('=') {
            (name.trim(), AttrMatch::Exact(unquote(value)))
        } else {
            (body, AttrMatch::Present)
        };
        if !matches!(
            name,
            "role" | "aria-label" | "placeholder" | "type" | "href"
        ) && !data_name(name)
            && !ARIA_STATES.contains(&name)
            && name != "aria-activedescendant"
            && name != "aria-current"
        {
            return Err(unsupported(source));
        }
        attributes.push((name.to_owned(), matcher));
        rest = &inner[close + 1..];
    }
    Ok(Simple {
        tag: (!tag.is_empty()).then(|| tag.to_ascii_lowercase()),
        attributes,
    })
}

/// The byte offset of the `]` that ends an attribute body, skipping any inside quotes.
fn closing_bracket(body: &str) -> Option<usize> {
    let (mut quote, mut escaped) = (None, false);
    for (at, c) in body.char_indices() {
        match (quote, c) {
            _ if escaped => escaped = false,
            (Some(_), '\\') => escaped = true,
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, ']') => return Some(at),
            _ => {}
        }
    }
    None
}

/// A quoted CSS value's escapes: `\` then 1-6 hex digits (and one optional whitespace) is that
/// code point, `\` then a newline is nothing, `\` then anything else is that character. Test
/// clients escape with `CSS.escape`, so a space arrives as `\ ` and a leading digit as `\31 `.
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let mut hex = String::new();
        while hex.len() < 6
            && let Some(digit) = chars.peek().filter(|d| d.is_ascii_hexdigit())
        {
            hex.push(*digit);
            chars.next();
        }
        if hex.is_empty() {
            match chars.next() {
                Some('\n') | None => {}
                Some(next) => out.push(next),
            }
            continue;
        }
        if chars.peek().is_some_and(|w| matches!(w, ' ' | '\t' | '\n')) {
            chars.next();
        }
        let code = u32::from_str_radix(&hex, 16).unwrap_or(0xFFFD);
        out.push(
            char::from_u32(code)
                .filter(|c| *c != '\0')
                .unwrap_or('\u{FFFD}'),
        );
    }
    out
}

/// The test id a lone `[data-testid="…"]` selector names, unescaped as a query reads it.
pub(crate) fn test_id_selector(css: &str) -> Option<String> {
    let mut parts = parse(css).ok()?;
    let mut chain = (parts.len() == 1).then(|| parts.pop())??;
    let mut simple = (chain.len() == 1).then(|| chain.pop())??;
    if simple.tag.is_some() || simple.attributes.len() != 1 {
        return None;
    }
    match simple.attributes.pop()? {
        (name, AttrMatch::Exact(value)) if name == "data-testid" => Some(value),
        _ => None,
    }
}

/// `data-testid` and the authored `data-*` props.
fn data_name(name: &str) -> bool {
    name.strip_prefix("data-").is_some_and(|rest| {
        rest.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
            && rest
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

/// One comma part: ancestors outermost first, the subject last.
type Chain = Vec<Simple>;

fn parse(selector: &str) -> Result<Vec<Chain>, String> {
    if selector.trim().is_empty() {
        return Err("selector must not be empty".into());
    }
    let mut parts = Vec::new();
    let mut chain = Vec::new();
    let (mut start, mut quote, mut escaped, mut bracket) = (0, None, false, false);
    let close = |chain: &mut Chain, at: usize, start: usize| -> Result<(), String> {
        if !selector[start..at].trim().is_empty() {
            chain.push(simple(&selector[start..at])?);
        }
        Ok(())
    };
    for (at, c) in selector.char_indices() {
        match (quote, c) {
            _ if escaped => escaped = false,
            (Some(_), '\\') => escaped = true,
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '[') => bracket = true,
            (None, ']') => bracket = false,
            (None, c) if c.is_whitespace() && !bracket => {
                close(&mut chain, at, start)?;
                start = at + c.len_utf8();
            }
            (None, ',') if !bracket => {
                close(&mut chain, at, start)?;
                if chain.is_empty() {
                    return Err(unsupported(selector.trim()));
                }
                parts.push(std::mem::take(&mut chain));
                start = at + 1;
            }
            _ => {}
        }
    }
    close(&mut chain, selector.len(), start)?;
    if chain.is_empty() {
        return Err(unsupported(selector.trim()));
    }
    parts.push(chain);
    Ok(parts)
}

/// The node's ancestors, nearest first: the nodes whose identity is a `/`-prefix of its own.
fn ancestors<'a>(
    by_identity: &'a std::collections::HashMap<&'a str, usize>,
    identity: &'a str,
) -> impl Iterator<Item = usize> + 'a {
    let mut rest = identity;
    std::iter::from_fn(move || {
        loop {
            let cut = rest.rfind('/')?;
            rest = &rest[..cut];
            if let Some(index) = by_identity.get(rest) {
                return Some(*index);
            }
        }
    })
}

/// The HTML-like element a GPU node answers to, so one locator works on both renderers.
struct Virtual {
    tag: String,
    role: Option<&'static str>,
    kind: Option<&'static str>,
    link: bool,
}

fn aria(role: Role) -> Option<&'static str> {
    Some(match role {
        Role::Button => "button",
        Role::CheckBox => "checkbox",
        Role::Switch => "switch",
        Role::RadioGroup => "radiogroup",
        Role::RadioButton => "radio",
        Role::ComboBox => "combobox",
        Role::TextField => "textbox",
        Role::Image => "img",
        Role::Video => "video",
        Role::Slider => "slider",
        Role::Link => "link",
        Role::Heading => "heading",
        Role::List => "list",
        Role::ListItem => "listitem",
        Role::Dialog => "dialog",
        Role::Alert => "alert",
        Role::Status => "status",
        Role::Grid => "grid",
        Role::GridCell => "gridcell",
        Role::ColumnHeader => "columnheader",
        Role::RowHeader => "rowheader",
        Role::ListBox => "listbox",
        Role::Option => "option",
        Role::Menu => "menu",
        Role::MenuItem => "menuitem",
        Role::ProgressBar => "progressbar",
        Role::AlertDialog => "alertdialog",
        Role::Group => "group",
        Role::Tooltip => "tooltip",
        Role::TabList => "tablist",
        Role::Tab => "tab",
        Role::TabPanel => "tabpanel",
        Role::Toolbar => "toolbar",
        Role::Tree => "tree",
        Role::TreeItem => "treeitem",
        Role::Row => "row",
        Role::MenuItemCheckBox => "menuitemcheckbox",
        Role::MenuItemRadio => "menuitemradio",
        Role::WebView => "web-view",
        Role::Text | Role::ScrollView | Role::HorizontalScrollView => return None,
    })
}

fn virtual_element(node: &NodeSnapshot, semantic: Option<&SemanticNode>) -> Virtual {
    let role = semantic.map(|s| s.role);
    let (tag, kind) = match node.tag {
        "button" if node.link => ("a", None),
        "button" => ("button", None),
        "link" => ("a", None),
        "input" => (
            "input",
            Some(match node.input.as_ref() {
                Some(input) if input.secure => "password",
                Some(input) if input.keyboard == "search" => "search",
                _ => "text",
            }),
        ),
        "textarea" => ("textarea", None),
        "checkbox" => ("input", Some("checkbox")),
        "slider" => ("input", Some("range")),
        "image" => ("img", None),
        "canvas" => ("canvas", None),
        "video" => ("video", None),
        "webview" => ("webview", None),
        "select" => ("select", None),
        _ => match role {
            Some(Role::Heading) => ("h", None),
            Some(Role::List) => ("ul", None),
            Some(Role::ListItem) => ("li", None),
            Some(Role::Dialog | Role::AlertDialog) => ("dialog", None),
            _ if node.tag == "text" || node.tag == "span" => ("span", None),
            _ => ("div", None),
        },
    };
    let tag = if tag == "h" {
        format!("h{}", semantic.and_then(|s| s.heading_level).unwrap_or(2))
    } else {
        tag.to_owned()
    };
    Virtual {
        tag,
        role: role.and_then(aria),
        kind,
        link: node.link,
    }
}

fn matches(simple: &Simple, element: &Virtual, node: &NodeSnapshot, name: &str) -> bool {
    simple.tag.as_ref().is_none_or(|tag| *tag == element.tag)
        && simple.attributes.iter().all(|(attribute, value)| {
            let actual = match attribute.as_str() {
                "data-testid" => (!node.test_id.is_empty()).then_some(node.test_id.as_str()),
                "role" => element.role,
                "aria-label" => (!name.is_empty()).then_some(name),
                "type" => element.kind,
                "href" => element.link.then_some(""),
                "placeholder" => node
                    .input
                    .as_ref()
                    .map(|input| input.placeholder.as_str())
                    .filter(|placeholder| !placeholder.is_empty()),
                "aria-activedescendant" => node.active_descendant.as_deref(),
                "aria-current" => node.aria_current.as_deref(),
                state if state.starts_with("aria-") => ARIA_STATES
                    .iter()
                    .position(|name| *name == state)
                    .and_then(|at| node.states[at])
                    .map(|state| if state { "true" } else { "false" }),
                data => node
                    .data
                    .as_ref()
                    .and_then(|map| map.get(data.strip_prefix("data-")?))
                    .map(String::as_str),
            };
            match (actual, value) {
                (Some(actual), AttrMatch::Exact(value)) => actual == value,
                (Some(actual), AttrMatch::Prefix(prefix)) => {
                    !prefix.is_empty() && actual.starts_with(prefix)
                }
                (Some(_), AttrMatch::Present) => true,
                (None, _) => false,
            }
        })
}

fn truncate(text: &str, max: Option<usize>) -> (String, bool) {
    match max {
        Some(max) if text.chars().count() > max => (text.chars().take(max).collect(), true),
        _ => (text.to_owned(), false),
    }
}

/// Matching node indices in reading (source) order. A test id matches hidden
/// nodes too, so tests can assert that something is hidden. An ancestor in a
/// chain matches any node, as a DOM ancestor would.
pub fn select(projection: &Projection, selector: &str) -> Result<Vec<usize>, String> {
    if let Some(reference) = selector.trim().strip_prefix("aria-ref=") {
        let id = reference
            .strip_prefix('e')
            .and_then(|n| n.parse::<u32>().ok())
            .ok_or_else(|| format!("E_INVALID_ARG: `{reference}` is not a snapshot ref"))?;
        return projection
            .ids
            .index(id)
            .map(|index| vec![index])
            .ok_or_else(|| {
                format!("E_STALE_REF: ref {reference} is not on this page; take a new snapshot")
            });
    }
    let chains = parse(selector)?;
    let nodes = &projection.frame.nodes;
    let test_id_only = chains.iter().all(|chain| {
        chain
            .last()
            .is_some_and(|s| s.attributes.iter().any(|(a, _)| a == "data-testid"))
    });
    let element_at = |index: usize| {
        let semantic = projection.ids.id(index).and_then(|id| projection.node(id));
        let element = virtual_element(&nodes[index], semantic.as_ref());
        let name = semantic
            .as_ref()
            .map(|s| s.name.clone())
            .unwrap_or_default();
        (semantic.is_some(), element, name)
    };
    let scoped = chains.iter().any(|chain| chain.len() > 1);
    let by_identity: std::collections::HashMap<&str, usize> = if scoped {
        nodes
            .iter()
            .enumerate()
            .map(|(index, node)| (&*node.identity, index))
            .collect()
    } else {
        Default::default()
    };
    let chain_matches = |chain: &Chain, index: usize, element: &Virtual, name: &str| {
        let (subject, outer) = chain.split_last().expect("chains are never empty");
        if !matches(subject, element, &nodes[index], name) {
            return false;
        }
        // Right to left, each ancestor simple takes the nearest ancestor that matches.
        let mut wanted = outer.iter().rev().peekable();
        for ancestor in ancestors(&by_identity, &nodes[index].identity) {
            let Some(simple) = wanted.peek() else { break };
            let (_, element, name) = element_at(ancestor);
            if matches(simple, &element, &nodes[ancestor], &name) {
                wanted.next();
            }
        }
        wanted.peek().is_none()
    };
    Ok((0..nodes.len())
        .filter(|index| {
            let (semantic, element, name) = element_at(*index);
            (semantic || test_id_only)
                && chains
                    .iter()
                    .any(|chain| chain_matches(chain, *index, &element, &name))
        })
        .collect())
}

/// What a DOM element's rendered text reads: a text node's own text, else its rendered
/// descendants' text in order, one space apart. Editor values are values, not text, and a
/// control with children is read through them, not by its accessible name.
fn text_content(nodes: &[NodeSnapshot], index: usize) -> String {
    let node = &nodes[index];
    let has_descendants = |at: usize| {
        let prefix = format!("{}/", nodes[at].identity);
        nodes
            .get(at + 1)
            .is_some_and(|next| next.identity.starts_with(&prefix))
    };
    // A labelled leaf control reads its own content, not the name that replaced it.
    if named_by_label(node)
        && !has_descendants(index)
        && let Some(content) = &node.content
    {
        return content.clone();
    }
    if (!named_by_label(node) || !has_descendants(index))
        && node.input.is_none()
        && !node.text.is_empty()
    {
        return node.text.clone();
    }
    let prefix = format!("{}/", node.identity);
    let mut parts: Vec<&str> = Vec::new();
    let mut covered: Option<String> = None;
    for (offset, child) in nodes[index + 1..]
        .iter()
        .enumerate()
        .take_while(|(_, child)| child.identity.starts_with(&prefix))
    {
        // A text node's runs are its text already.
        if covered
            .as_ref()
            .is_some_and(|text| child.identity.starts_with(text.as_str()))
        {
            continue;
        }
        if named_by_label(child) && has_descendants(index + 1 + offset) {
            continue;
        }
        let text = child.content.as_deref().unwrap_or(&child.text);
        if child.input.is_none()
            && !text.is_empty()
            && child.bounds[2] > 0.0
            && child.bounds[3] > 0.0
        {
            parts.push(text);
            covered = Some(format!("{}/", child.identity));
        }
    }
    parts.join(" ")
}

/// Controls whose snapshot text is their accessible name rather than their content.
fn named_by_label(node: &NodeSnapshot) -> bool {
    matches!(node.tag, "button" | "checkbox" | "switch")
}

/// The authored ARIA states, in `NodeSnapshot::states` order.
const ARIA_STATES: [&str; 7] = [
    "aria-pressed",
    "aria-selected",
    "aria-expanded",
    "aria-busy",
    "aria-invalid",
    "aria-required",
    "aria-checked",
];

/// The node's `data-testid` and authored `data-*`, `aria-label` and ARIA state props, as DOM
/// attributes.
fn attributes(node: &NodeSnapshot) -> Value {
    let mut out = serde_json::Map::new();
    if !node.test_id.is_empty() {
        out.insert("data-testid".into(), json!(node.test_id));
    }
    for (name, value) in node.data.iter().flat_map(|map| map.iter()) {
        out.insert(format!("data-{name}"), json!(value));
    }
    // Authored ARIA a WebView would show as attributes, so one assertion reads both renderers.
    for (name, state) in ARIA_STATES.iter().zip(node.states) {
        if let Some(state) = state {
            out.insert((*name).into(), json!(state.to_string()));
        }
    }
    if let Some(level) = node.heading_level.or(node.aria_level) {
        out.insert("aria-level".into(), json!(level.to_string()));
    }
    if let Some(label) = &node.accessibility_label {
        out.insert("aria-label".into(), json!(label));
    }
    if node.mixed {
        out.insert("aria-checked".into(), json!("mixed"));
    }
    if let Some(id) = &node.active_descendant {
        out.insert("aria-activedescendant".into(), json!(id));
    }
    if let Some(current) = &node.aria_current {
        out.insert("aria-current".into(), json!(current));
    }
    if !node.described_by.is_empty() {
        out.insert(
            "aria-describedby".into(),
            json!(node.described_by.join(" ")),
        );
    }
    if !node.controls.is_empty() {
        out.insert("aria-controls".into(), json!(node.controls.join(" ")));
    }
    if let Some(value) = &node.autocomplete {
        out.insert("aria-autocomplete".into(), json!(value));
    }
    if let Some(range) = &node.range {
        out.insert("aria-valuemin".into(), json!(range.min.to_string()));
        out.insert("aria-valuemax".into(), json!(range.max.to_string()));
        out.insert("aria-valuenow".into(), json!(range.value.to_string()));
        if let Some(text) = &range.text {
            out.insert("aria-valuetext".into(), json!(text));
        }
        if range.vertical {
            out.insert("aria-orientation".into(), json!("vertical"));
        }
    } else if let Some(progress) = &node.progress {
        out.insert("aria-valuemin".into(), json!(progress.min.to_string()));
        out.insert("aria-valuemax".into(), json!(progress.max.to_string()));
        if let Some(now) = progress.now {
            out.insert("aria-valuenow".into(), json!(now.to_string()));
        }
        if let Some(text) = &progress.text {
            out.insert("aria-valuetext".into(), json!(text));
        }
    }
    if let Some(mode) = input_mode(node) {
        out.insert("inputmode".into(), json!(mode));
    }
    Value::Object(out)
}

/// The keyboard an editor asks for, by its HTML `inputmode` name; plain text has none.
fn input_mode(node: &NodeSnapshot) -> Option<&'static str> {
    node.input
        .as_ref()
        .and_then(|input| match input.keyboard.as_str() {
            "number" => Some("numeric"),
            "decimal" => Some("decimal"),
            "phone" => Some("tel"),
            "email" => Some("email"),
            _ => None,
        })
}

/// One match in the WebView query payload shape.
pub fn describe(
    projection: &Projection,
    index: usize,
    position: usize,
    count: usize,
    max_text: Option<usize>,
) -> Value {
    let node = &projection.frame.nodes[index];
    let semantic = projection.ids.id(index).and_then(|id| projection.node(id));
    let element = virtual_element(node, semantic.as_ref());
    // As on the Web, visible means rendered; scrolled or clipped away is only out of the viewport.
    let visible = node.bounds[2] > 0.0 && node.bounds[3] > 0.0;
    let [left, top, width, height] = node.visible_bounds;
    // The root less the edges bars and the keyboard cover: what a finger can reach.
    let viewport = projection
        .frame
        .nodes
        .first()
        .map(|root| [root.bounds[2], root.bounds[3]])
        .unwrap_or_default();
    let [cover_top, cover_right, cover_bottom, cover_left] = projection.obscured;
    let in_viewport = visible
        && width > 0.0
        && height > 0.0
        && left + width > cover_left
        && top + height > cover_top
        && left < viewport[0] - cover_right
        && top < viewport[1] - cover_bottom;
    // What a finger can reach: the clipped box less the covered edges.
    let visible_rect = in_viewport.then(|| {
        let x0 = left.max(cover_left);
        let y0 = top.max(cover_top);
        let x1 = (left + width).min(viewport[0] - cover_right);
        let y1 = (top + height).min(viewport[1] - cover_bottom);
        json!({ "left": x0, "top": y0, "width": x1 - x0, "height": y1 - y0 })
    });
    let input = node.input.as_ref();
    let chosen = node.select.as_ref().and_then(|select| {
        select
            .selected
            .map(|index| select.options[index].value.clone())
    });
    let value = chosen
        .or_else(|| {
            input.map(|input| {
                input
                    .edit
                    .as_ref()
                    .map(|edit| edit.text.clone())
                    .unwrap_or_else(|| input.value.clone())
            })
        })
        // A range reads as `<input type="range">` does: its number as text.
        .or_else(|| {
            semantic
                .as_ref()
                .and_then(|s| s.range.as_ref())
                .map(|range| range.value.to_string())
        });
    let (text, text_truncated) = truncate(&text_content(&projection.frame.nodes, index), max_text);
    let value = value.map(|value| truncate(&value, max_text));
    let [left, top, width, height] = node.bounds;
    let mut described = json!({
        "exists": true,
        "renderer": "gpu",
        "ref": projection.ids.id(index).map(|id| format!("e{id}")),
        "index": position,
        "count": count,
        "tag": element.tag,
        "type": element.kind,
        "id": Value::Null,
        "name": Value::Null,
        "role": element.role,
        "ariaLabel": semantic.as_ref().map(|s| s.name.clone()).filter(|n| !n.is_empty()),
        "placeholder": input.map(|i| i.placeholder.clone()).filter(|p| !p.is_empty()),
        "visible": visible,
        "inViewport": in_viewport,
        // As drawn, ancestors and running transitions included; `visible` stays Playwright's.
        "opacity": node.opacity,
        "enabled": semantic.as_ref().is_none_or(|s| s.enabled),
        "editable": input.is_some_and(|i| i.enabled),
        "focused": semantic.as_ref().is_some_and(|s| s.focused),
        // A focused editor's UTF-16 [start, end], equal at a caret; or a selectable text's selected range.
        "selection": semantic
            .as_ref()
            .and_then(|s| s.text_field.as_ref().and_then(|f| f.selection).or(s.text_selection)),
        // The states `aria-*` sets, as the semantics tree reads them; null where the element has none.
        "checked": if node.mixed {
            json!("mixed")
        } else {
            json!(node.checked.or(node.states[6]))
        },
        "pressed": node.states[0],
        "selected": node.states[1],
        "expanded": node.states[2],
        "busy": node.states[3],
        "text": text,
        "textTruncated": text_truncated,
        "value": value.as_ref().map(|(v, _)| v.clone()),
        "valueTruncated": value.is_some_and(|(_, t)| t),
        "attributes": attributes(node),
        "resolvedStyle": {
            "radius": node.radius,
            "radii": node.radii,
            "backgroundColor": node.resolved_style.as_ref().and_then(|s| s.background_color.as_deref()),
            "color": node.resolved_style.as_ref().and_then(|s| s.color.as_deref()),
            "borderColor": node.resolved_style.as_ref().and_then(|s| s.border_color.as_deref()),
            "opacity": node.resolved_style.as_ref().and_then(|s| s.opacity),
            "fontSize": node.resolved_style.as_ref().and_then(|s| s.font_size),
            "fontWeight": node.resolved_style.as_ref().and_then(|s| s.font_weight),
            "fontFamily": node.resolved_style.as_ref().and_then(|s| s.font_family.as_deref()),
        },
        "rect": {
            "left": left, "top": top, "width": width, "height": height,
            "right": left + width, "bottom": top + height,
            "centerX": left + width / 2.0, "centerY": top + height / 2.0,
            "viewportWidth": viewport[0], "viewportHeight": viewport[1],
        },
        "visibleRect": visible_rect,
        "targetRect": target_rect(node, projection.touch_target),
        // The scroll a sticky box holds to on each axis, by its `data-testid` where it has one;
        // null where it stays in place.
        "sticky": node.sticky.as_ref().map(|axes| {
            let [x, y] = axes.clone().map(|id| {
                id.map(|id| {
                    projection
                        .frame
                        .nodes
                        .iter()
                        .find(|n| n.scroll.as_ref().is_some_and(|s| s.id == id))
                        .filter(|n| !n.test_id.is_empty())
                        .map_or(id, |n| n.test_id.clone())
                })
            });
            json!({ "x": x, "y": y })
        }),
    });
    // Set apart: one more key passes `json!`'s recursion limit.
    described["description"] = json!(
        semantic
            .and_then(|s| s.description)
            .map(|description| truncate(&description, max_text).0)
    );
    described
}

/// The box a finger reaches when nothing else lies under it: a pressable smaller than the
/// platform's touch target is grown to it around its centre. The drawn box otherwise; for a
/// run over several lines, its longest line piece, since the box around them all holds text
/// that is not the run.
fn target_rect(node: &NodeSnapshot, minimum: f32) -> Value {
    let piece = node
        .hit_rects
        .iter()
        .filter(|rect| rect[2] > 0.0 && rect[3] > 0.0)
        .max_by(|a, b| a[2].total_cmp(&b[2]));
    let [x, y, width, height] = piece.copied().unwrap_or(node.bounds);
    let grows =
        minimum > 0.0 && !node.touch_target_none && crate::interaction::frame::hit_target(node);
    let grow = |start: f32, size: f32| {
        let to = if grows { size.max(minimum) } else { size };
        (start - (to - size) / 2.0, to)
    };
    // A text run's line pieces keep their own widths.
    let (left, width) = if node.hit_rects.is_empty() {
        grow(x, width)
    } else {
        (x, width)
    };
    let (top, height) = grow(y, height);
    json!({ "left": left, "top": top, "width": width, "height": height })
}

/// The accessibility tree a screen reader walks, in reading order: role, name,
/// test id, state and bounds per node, nested under their containers.
pub fn tree(projection: &Projection) -> Value {
    fn entry(projection: &Projection, id: u32, depth: usize) -> Option<Value> {
        let node = projection.node(id)?;
        let role = aria(node.role).map(str::to_owned).unwrap_or_else(|| {
            serde_json::to_value(node.role)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default()
        });
        let mut out = serde_json::Map::new();
        out.insert("role".into(), json!(role));
        out.insert("name".into(), json!(node.name));
        out.insert("ref".into(), json!(format!("e{id}")));
        if !node.test_id.is_empty() {
            out.insert("testId".into(), json!(node.test_id));
        }
        out.insert("bounds".into(), json!(node.bounds));
        // The dev problems banner is no page node: it has none of these.
        if let Some(drag) = projection
            .frame
            .nodes
            .get(node.index)
            .and_then(|n| n.drag.as_ref())
        {
            let index = projection
                .drags
                .and_then(|drags| drags.target(&projection.frame.nodes[node.index].identity))
                .unwrap_or(drag.index);
            let axis = if drag.axis == crate::scene::node::ScrollAxis::Horizontal {
                "x"
            } else {
                "y"
            };
            out.insert(
                "drag".into(),
                json!({ "axis": axis, "index": index, "count": drag.points.len() }),
            );
        }
        for (key, flag) in [
            ("disabled", !node.enabled),
            ("focused", node.focused),
            ("offscreen", !node.visible),
            ("mixed", node.mixed),
        ] {
            if flag {
                out.insert(key.into(), json!(true));
            }
        }
        for (key, state) in [
            ("checked", node.checked),
            ("pressed", node.pressed),
            ("selected", node.selected),
            ("expanded", node.expanded),
            ("busy", node.busy),
            ("invalid", node.invalid),
            ("required", node.required),
        ] {
            if let Some(state) = state {
                out.insert(key.into(), json!(state));
            }
        }
        // Readers hear no level in a flat tree; queries still match its items at level 1.
        let flat = (node.role == Role::TreeItem).then_some(1);
        if let Some(level) = node.heading_level.or(node.level).or(flat) {
            out.insert("level".into(), json!(level));
        }
        if let Some(description) = &node.description {
            out.insert("description".into(), json!(description));
        }
        // Named by test id: semantic ids are not stable across dumps.
        let controls: Vec<String> = node
            .controls
            .iter()
            .filter_map(|id| projection.ids.index(*id))
            .map(|index| projection.frame.nodes[index].test_id.clone())
            .filter(|test_id| !test_id.is_empty())
            .collect();
        if !controls.is_empty() {
            out.insert("controls".into(), json!(controls));
        }
        if let Some(autocomplete) = &node.autocomplete {
            out.insert("autocomplete".into(), json!(autocomplete));
        }
        if let Some(mode) = projection.frame.nodes.get(node.index).and_then(input_mode) {
            out.insert("inputmode".into(), json!(mode));
        }
        if let Some(field) = &node.text_field {
            out.insert("value".into(), json!(field.text));
        } else if let (Role::ProgressBar, Some(range)) = (node.role, &node.range) {
            out.insert(
                "value".into(),
                json!({ "now": range.value, "min": range.min, "max": range.max, "text": node.value }),
            );
        } else if let Some(range) = &node.range {
            out.insert("value".into(), json!(range.value));
        } else if id == crate::semantics::projection::PROBLEMS_ID {
            // The dev problems banner's value is its whole report.
            out.insert("value".into(), json!(node.value));
        }
        if let Some(scroll) = node.scroll {
            out.insert("scroll".into(), json!([scroll.offset, scroll.max_offset]));
        }
        // Bounded so a pathological page cannot recurse the dump without end.
        let children: Vec<Value> = if depth < 64 {
            node.children
                .iter()
                .filter_map(|child| entry(projection, *child, depth + 1))
                .collect()
        } else {
            Vec::new()
        };
        if !children.is_empty() {
            out.insert("children".into(), Value::Array(children));
        }
        Some(Value::Object(out))
    }
    let roots: Vec<Value> = projection
        .roots()
        .into_iter()
        .filter_map(|id| entry(projection, id, 0))
        .collect();
    json!({ "renderer": "gpu", "nodes": roots })
}

/// The DOM query contract: one match (`index`, default the first) or `all`.
pub fn query(
    projection: &Projection,
    selector: &str,
    index: Option<usize>,
    all: bool,
    max_text: Option<usize>,
) -> Result<Value, String> {
    query_within(projection, selector, None, index, all, max_text)
}

/// [`query`], optionally restricted to descendants of the `scope_index`th match of `scope_css`.
/// Each returned item keeps its global match index in `selector`, so subsequent actions
/// addressing `(selector, item.index)` hit the exact same node.
pub fn query_within(
    projection: &Projection,
    selector: &str,
    within: Option<(&str, usize)>,
    index: Option<usize>,
    all: bool,
    max_text: Option<usize>,
) -> Result<Value, String> {
    let all_matches = select(projection, selector)?;
    let matches: Vec<(usize, usize)> = if let Some((scope_css, scope_index)) = within {
        let scope_matches = select(projection, scope_css)?;
        if let Some(&scope_node) = scope_matches.get(scope_index) {
            let prefix = format!("{}/", projection.frame.nodes[scope_node].identity);
            all_matches
                .into_iter()
                .enumerate()
                .filter(|(_, node)| projection.frame.nodes[*node].identity.starts_with(&prefix))
                .collect()
        } else {
            Vec::new()
        }
    } else {
        all_matches.into_iter().enumerate().collect()
    };
    let count = matches.len();
    if all {
        let items: Vec<_> = matches
            .iter()
            .map(|(global_index, node)| describe(projection, *node, *global_index, count, max_text))
            .collect();
        return Ok(json!({ "count": count, "renderer": "gpu", "items": items }));
    }
    let position = index.unwrap_or(0);
    Ok(match matches.get(position) {
        Some((global_index, node)) => describe(projection, *node, *global_index, count, max_text),
        None => json!({
            "exists": false, "renderer": "gpu", "index": position, "count": count,
            "visible": false, "inViewport": false, "enabled": false, "editable": false,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_locator_subset_and_names_the_rest() {
        assert_eq!(parse("button, [role=\"button\"]").unwrap().len(), 2);
        let chain = &parse("[data-testid=\"bar\"]  [role=\"tab\"], a").unwrap()[0];
        assert_eq!(chain.len(), 2);
        assert_eq!(chain[1].attributes[0].1, AttrMatch::Exact("tab".into()));
        assert_eq!(
            parse("[aria-label=\"Pay now\"] button").unwrap()[0][0].attributes[0].1,
            AttrMatch::Exact("Pay now".into())
        );
        assert_eq!(
            parse("[data-testid=\"save \\\"now\\\"\"]").unwrap()[0][0].attributes[0].1,
            AttrMatch::Exact("save \"now\"".into())
        );
        // `CSS.escape` forms: an escaped space, a leading digit as hex, an escaped backslash.
        for (selector, id) in [
            (r#"[data-testid="row\ 1"]"#, "row 1"),
            (r#"[data-testid="\31 st"]"#, "1st"),
            (r#"[data-testid="a\\b"]"#, "a\\b"),
            (r#"[data-testid="caf\e9"]"#, "café"),
        ] {
            assert_eq!(
                parse(selector).unwrap()[0][0].attributes[0].1,
                AttrMatch::Exact(id.into()),
                "{selector}"
            );
            assert_eq!(test_id_selector(selector).as_deref(), Some(id));
        }
        assert_eq!(test_id_selector(r#"[data-testid="x"] a"#), None);
        assert_eq!(test_id_selector(r#"[role="tab"]"#), None);
        assert_eq!(
            parse("input[type=\"text\"]").unwrap()[0][0].tag.as_deref(),
            Some("input")
        );
        assert!(parse("a[href]").is_ok());
        let quoted = &parse("[data-testid=\"item[0]\"] [role='x]']").unwrap()[0];
        assert_eq!(
            quoted[0].attributes[0].1,
            AttrMatch::Exact("item[0]".into())
        );
        assert_eq!(quoted[1].attributes[0].1, AttrMatch::Exact("x]".into()));
        assert_eq!(
            parse(r#"[aria-label="a\\"]"#).unwrap()[0][0].attributes[0].1,
            AttrMatch::Exact("a\\".into())
        );
        assert_eq!(
            parse("[aria-label=\"Pay, now\"], button").unwrap()[0][0].attributes[0].1,
            AttrMatch::Exact("Pay, now".into())
        );
        assert_eq!(
            parse("[data-testid^=\"row-\"]").unwrap()[0][0].attributes[0].1,
            AttrMatch::Prefix("row-".into())
        );
        assert_eq!(test_id_selector("[data-testid^=\"row-\"]"), None);
        for selector in [
            "div > span",
            "div ~ span",
            "div + span",
            "div,",
            ", div",
            ".card",
            "#main",
            "li:first-child",
            "[aria-level=2]",
            "[data-State]",
            "*",
        ] {
            assert!(
                parse(selector)
                    .unwrap_err()
                    .starts_with("E_SELECTOR_UNSUPPORTED"),
                "{selector}"
            );
        }
    }
}
