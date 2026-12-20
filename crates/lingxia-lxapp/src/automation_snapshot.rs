//! A page's outline in the browser snapshot's grammar: one line per node,
//! `role "name" [ref=eN] [state]…: "value"`, refs to act on, `since: last` diffs.
//! A GPU page answers from its semantics tree; a WebView page from the browser's page script.
use super::gpu::GpuPageAutomation;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

const DEFAULT_MAX_NODES: u32 = 2000;
const DEFAULT_MAX_CHARS: u32 = 40000;
const MAX_TEXT: usize = 160;

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SnapshotOptions {
    /// `text` (default), `json`, or `both`.
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default)]
    pub max_nodes: Option<u32>,
    #[serde(default)]
    pub max_chars: Option<u32>,
    /// `last`: only what changed since the previous snapshot of the same scope.
    #[serde(default)]
    pub since: Option<String>,
    /// With `since`, the full snapshot as well.
    #[serde(default)]
    pub full: bool,
    /// Only nodes of this role, flat, without their children.
    #[serde(default)]
    pub role: Option<String>,
    /// Only nodes whose accessible name is exactly this, flat.
    #[serde(default)]
    pub name: Option<String>,
}

impl SnapshotOptions {
    pub fn validate(&self) -> Result<(), String> {
        if let Some(format) = self.format.as_deref()
            && !matches!(format, "text" | "json" | "both")
        {
            return Err("E_INVALID_ARG: format must be text, json, or both".into());
        }
        if let Some(since) = self.since.as_deref()
            && since != "last"
        {
            return Err("E_INVALID_ARG: since must be \"last\"".into());
        }
        Ok(())
    }

    /// Whether `role` or `name` narrows the snapshot to matching nodes.
    pub fn filtered(&self) -> bool {
        self.role.is_some() || self.name.is_some()
    }
}

/// Each scope's previous lines, for `since: last`: keyed by page instance and root.
static PREVIOUS: LazyLock<Mutex<HashMap<String, Vec<String>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
/// Scopes remembered at once; instances come and go without telling this module.
const MAX_SCOPES: usize = 32;

/// Snapshot a GPU page (or the feedback layer), `root` a ref or selector to start from.
/// `instance` keys the `since: last` history.
pub async fn gpu_snapshot(
    page: &dyn GpuPageAutomation,
    instance: &str,
    root: Option<(&str, Option<usize>)>,
    options: &SnapshotOptions,
) -> Result<Value, String> {
    options.validate()?;
    let tree = page.tree().await?;
    let mut nodes: Vec<Value> = tree["nodes"]
        .as_array()
        .map(|roots| roots.iter().map(gpu_node).collect())
        .unwrap_or_default();
    let viewport = gpu_viewport(&tree);
    let scope = match root {
        None => "page".to_owned(),
        Some((css, index)) => {
            let found = page.query(css, index, false, Some(0)).await?;
            let reference = found["ref"]
                .as_str()
                .ok_or_else(|| format!("E_NOT_FOUND: {css} has no node in the semantics tree"))?
                .to_owned();
            nodes = find_ref(&nodes, &reference)
                .map(|node| vec![node.clone()])
                .ok_or_else(|| format!("E_NOT_FOUND: {css} is not in the semantics tree"))?;
            format!("root:{reference}")
        }
    };
    let mut result = render(&nodes, options, &format!("{instance}\u{0}{scope}"));
    result.insert("renderer".into(), json!("gpu"));
    result.insert("viewport".into(), viewport);
    Ok(Value::Object(result))
}

/// Render browser-shaped nodes: lines, truncation, counts, the diff, filters.
pub fn render(nodes: &[Value], options: &SnapshotOptions, history: &str) -> Map<String, Value> {
    let max_nodes = options
        .max_nodes
        .filter(|n| *n > 0)
        .unwrap_or(DEFAULT_MAX_NODES) as usize;
    let max_chars = options
        .max_chars
        .filter(|n| *n > 0)
        .unwrap_or(DEFAULT_MAX_CHARS) as usize;
    let selected: Vec<Value>;
    let nodes = if options.filtered() {
        let mut found = Vec::new();
        collect_matches(nodes, options, &mut found);
        selected = found;
        &selected[..]
    } else {
        nodes
    };
    let mut walk = Walk {
        max_nodes,
        max_chars,
        lines: Vec::new(),
        chars: 0,
        taken: 0,
        refs: 0,
        cut: false,
        over_budget: false,
    };
    let kept = walk.nodes(nodes, 0);
    let truncated = walk.cut || walk.over_budget;
    if truncated {
        walk.lines.push(format!(
            "- … [truncated: snapshot exceeded {}; pass root to snapshot a subtree]",
            if walk.cut { "max_chars" } else { "max_nodes" }
        ));
    }
    let mut result = Map::new();
    result.insert("truncated".into(), json!(truncated));
    result.insert("node_count".into(), json!(walk.taken));
    result.insert("ref_count".into(), json!(walk.refs));
    let previous = {
        let mut scopes = PREVIOUS.lock().unwrap_or_else(|e| e.into_inner());
        if scopes.len() >= MAX_SCOPES && !scopes.contains_key(history) {
            scopes.clear();
        }
        scopes.insert(history.to_owned(), walk.lines.clone())
    };
    if options.since.as_deref() == Some("last") {
        match previous {
            None => {
                result.insert("diff".into(), Value::Null);
                result.insert("diff_reason".into(), json!("no_previous_snapshot"));
            }
            Some(before) => {
                let (added, removed) = line_diff(&before, &walk.lines);
                let text = removed
                    .iter()
                    .map(|l| format!("- {}", l.trim_start()))
                    .chain(added.iter().map(|l| format!("+ {}", l.trim_start())))
                    .collect::<Vec<_>>()
                    .join("\n");
                result.insert(
                    "diff".into(),
                    json!({
                        "unchanged": added.is_empty() && removed.is_empty(),
                        "added": added,
                        "removed": removed,
                        "text": text,
                    }),
                );
                if !options.full {
                    return result;
                }
            }
        }
    }
    let format = options.format.as_deref().unwrap_or("text");
    if matches!(format, "text" | "both") {
        result.insert("text".into(), json!(walk.lines.join("\n")));
    }
    if matches!(format, "json" | "both") {
        result.insert("nodes".into(), Value::Array(kept));
    }
    result
}

struct Walk {
    max_nodes: usize,
    max_chars: usize,
    lines: Vec<String>,
    chars: usize,
    taken: usize,
    refs: usize,
    cut: bool,
    over_budget: bool,
}

impl Walk {
    /// Lines for `nodes` at `depth`; answers the JSON nodes that fit.
    fn nodes(&mut self, nodes: &[Value], depth: usize) -> Vec<Value> {
        let mut kept = Vec::new();
        for node in nodes {
            if self.cut {
                break;
            }
            if self.taken >= self.max_nodes {
                self.over_budget = true;
                break;
            }
            let line = format!("{}- {}", "  ".repeat(depth), node_line(node));
            if self.chars + line.len() + 1 > self.max_chars {
                self.cut = true;
                break;
            }
            self.chars += line.len() + 1;
            self.lines.push(line);
            self.taken += 1;
            if node.get("ref").is_some() {
                self.refs += 1;
            }
            let mut out = node.clone();
            if let Some(children) = node["children"].as_array() {
                let children = self.nodes(children, depth + 1);
                if let Some(object) = out.as_object_mut() {
                    object.insert("children".into(), Value::Array(children));
                }
            }
            kept.push(out);
        }
        kept
    }
}

fn quote(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default()
}

/// One node as `browser snapshot` prints it.
pub fn node_line(node: &Value) -> String {
    let role = node["role"].as_str().unwrap_or_default();
    let name = node["name"].as_str().unwrap_or_default();
    if role == "text" {
        return format!("text: {}", quote(name));
    }
    let mut line = role.to_owned();
    if !name.is_empty() {
        line += &format!(" {}", quote(name));
    }
    if let Some(reference) = node["ref"].as_str() {
        line += &format!(" [ref={reference}]");
    }
    if let Some(level) = node["level"].as_u64() {
        line += &format!(" [level={level}]");
    }
    let states = &node["states"];
    match &states["checked"] {
        Value::Bool(true) => line += " [checked]",
        Value::Bool(false) => line += " [unchecked]",
        Value::String(mixed) if mixed == "mixed" => line += " [checked=mixed]",
        _ => {}
    }
    let on = |key: &str| states[key] == true;
    if on("selected") {
        line += " [selected]";
    }
    match states["expanded"] {
        Value::Bool(true) => line += " [expanded]",
        Value::Bool(false) => line += " [collapsed]",
        _ => {}
    }
    for (key, label) in [
        ("pressed", " [pressed]"),
        ("disabled", " [disabled]"),
        ("required", " [required]"),
        ("readonly", " [readonly]"),
        ("invalid", " [invalid]"),
        ("focused", " [focused]"),
        ("busy", " [busy]"),
    ] {
        if on(key) {
            line += label;
        }
    }
    if let Some(drag) = node["drag"].as_object() {
        line += &format!(
            " [drag={}:{}/{}]",
            drag.get("axis").and_then(Value::as_str).unwrap_or("y"),
            drag.get("index").and_then(Value::as_u64).unwrap_or(0),
            drag.get("count").and_then(Value::as_u64).unwrap_or(0),
        );
    }
    if node["offscreen"] == true {
        line += " [offscreen]";
    }
    if node["frame"] == "cross-origin" {
        line += " [cross-origin: contents unavailable]";
    }
    if let Some(url) = node["url"].as_str() {
        line += &format!(" [url={url}]");
    }
    if let Some(description) = node["description"].as_str() {
        line += &format!(" [description={}]", quote(description));
    }
    if let Some(value) = node["value"].as_str() {
        line += &format!(": {}", quote(value));
    }
    line
}

fn collect_matches(nodes: &[Value], options: &SnapshotOptions, found: &mut Vec<Value>) {
    for node in nodes {
        let role_ok = options
            .role
            .as_deref()
            .is_none_or(|role| node["role"] == role);
        let name_ok = options
            .name
            .as_deref()
            .is_none_or(|name| node["name"] == name);
        if role_ok && name_ok {
            let mut flat = node.clone();
            if let Some(object) = flat.as_object_mut() {
                object.remove("children");
            }
            found.push(flat);
        }
        if let Some(children) = node["children"].as_array() {
            collect_matches(children, options, found);
        }
    }
}

fn find_ref<'a>(nodes: &'a [Value], reference: &str) -> Option<&'a Value> {
    nodes.iter().find_map(|node| {
        if node["ref"] == reference {
            return Some(node);
        }
        find_ref(node["children"].as_array()?, reference)
    })
}

fn clip(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() > MAX_TEXT {
        let mut clipped: String = collapsed.chars().take(MAX_TEXT - 1).collect();
        clipped.push('…');
        clipped
    } else {
        collapsed
    }
}

/// A GPU semantics node in the browser snapshot's shape.
fn gpu_node(node: &Value) -> Value {
    let role = node["role"].as_str().unwrap_or_default();
    let name = clip(node["name"].as_str().unwrap_or_default());
    let mut out = Map::new();
    out.insert("role".into(), json!(role));
    if role == "text" {
        out.insert("name".into(), json!(name));
        return Value::Object(out);
    }
    if !name.is_empty() {
        out.insert("name".into(), json!(name));
    }
    if let Some(reference) = node["ref"].as_str() {
        out.insert("ref".into(), json!(reference));
    }
    if let Some(level) = node["level"].as_u64() {
        out.insert("level".into(), json!(level));
    }
    let value = match &node["value"] {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Object(range) => range
            .get("text")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .or_else(|| range.get("now").map(Value::to_string)),
        _ => None,
    };
    if let Some(value) = value.filter(|value| !value.is_empty()) {
        out.insert("value".into(), json!(clip(&value)));
    }
    if let Some(description) = node["description"]
        .as_str()
        .map(clip)
        .filter(|text| !text.is_empty())
    {
        out.insert("description".into(), json!(description));
    }
    if node["offscreen"] == true {
        out.insert("offscreen".into(), json!(true));
    }
    let mut states = Map::new();
    if node["mixed"] == true {
        states.insert("checked".into(), json!("mixed"));
    } else if let Some(checked) = node["checked"].as_bool() {
        states.insert("checked".into(), json!(checked));
    }
    if let Some(expanded) = node["expanded"].as_bool() {
        states.insert("expanded".into(), json!(expanded));
    }
    for key in [
        "selected", "pressed", "disabled", "required", "invalid", "focused", "busy",
    ] {
        if node[key] == true {
            states.insert(key.into(), json!(true));
        }
    }
    if !states.is_empty() {
        out.insert("states".into(), Value::Object(states));
    }
    if node["drag"].is_object() {
        out.insert("drag".into(), node["drag"].clone());
    }
    if let Some(test_id) = node["testId"].as_str() {
        out.insert("testId".into(), json!(test_id));
    }
    if let Some(children) = node["children"].as_array() {
        out.insert(
            "children".into(),
            Value::Array(children.iter().map(gpu_node).collect()),
        );
    }
    Value::Object(out)
}

/// The extent of the tree's roots; a GPU page scrolls inside its scroll views, never itself.
fn gpu_viewport(tree: &Value) -> Value {
    let (mut width, mut height) = (0.0f64, 0.0f64);
    for root in tree["nodes"].as_array().into_iter().flatten() {
        if let Some([x, y, w, h]) = root["bounds"]
            .as_array()
            .and_then(|b| <[Value; 4]>::try_from(b.clone()).ok())
            .map(|b| b.map(|v| v.as_f64().unwrap_or(0.0)))
        {
            width = width.max(x + w);
            height = height.max(y + h);
        }
    }
    json!({ "width": width, "height": height, "scroll_x": 0, "scroll_y": 0 })
}

/// Lines added and removed, in order (longest common subsequence; a set difference when huge).
fn line_diff(before: &[String], after: &[String]) -> (Vec<String>, Vec<String>) {
    let (n, m) = (before.len(), after.len());
    if n.saturating_mul(m) > 4_000_000 {
        let a: std::collections::HashSet<&String> = before.iter().collect();
        let b: std::collections::HashSet<&String> = after.iter().collect();
        return (
            after.iter().filter(|l| !a.contains(l)).cloned().collect(),
            before.iter().filter(|l| !b.contains(l)).cloned().collect(),
        );
    }
    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if before[i] == after[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let (mut added, mut removed) = (Vec::new(), Vec::new());
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if before[i] == after[j] {
            i += 1;
            j += 1;
        } else if lcs[i + 1][j] >= lcs[i][j + 1] {
            removed.push(before[i].clone());
            i += 1;
        } else {
            added.push(after[j].clone());
            j += 1;
        }
    }
    removed.extend(before[i..].iter().cloned());
    added.extend(after[j..].iter().cloned());
    (added, removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu_tree() -> Value {
        json!({ "renderer": "gpu", "nodes": [{
            "role": "dialog", "name": "Settings", "ref": "e1", "bounds": [0, 0, 390, 844],
            "children": [
                { "role": "heading", "name": "Account", "ref": "e2", "level": 2, "bounds": [0, 0, 1, 1] },
                { "role": "checkbox", "name": "Sync", "ref": "e3", "checked": false, "description": "Uses  mobile\ndata", "bounds": [0, 0, 1, 1] },
                { "role": "checkbox", "name": "Some", "ref": "e4", "mixed": true, "bounds": [0, 0, 1, 1] },
                { "role": "textbox", "name": "Email", "ref": "e5", "value": "a@b.c", "focused": true, "required": true, "description": "We send the receipt here.", "bounds": [0, 0, 1, 1] },
                { "role": "button", "name": "Save", "ref": "e6", "disabled": true, "offscreen": true, "testId": "save", "bounds": [0, 0, 1, 1] },
                { "role": "view", "name": "Sheet", "ref": "e7", "drag": { "axis": "y", "index": 1, "count": 3 }, "bounds": [0, 0, 1, 1] },
                { "role": "text", "name": "  Signed   in ", "ref": "e8", "bounds": [0, 0, 1, 1] },
                { "role": "progressbar", "name": "Upload", "ref": "e9", "value": { "now": 40, "min": 0, "max": 100, "text": "40%" }, "bounds": [0, 0, 1, 1] }
            ]
        }]})
    }

    fn nodes() -> Vec<Value> {
        gpu_tree()["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(gpu_node)
            .collect()
    }

    #[test]
    fn a_gpu_tree_prints_in_the_browser_snapshot_grammar() {
        let out = render(&nodes(), &SnapshotOptions::default(), "grammar\u{0}page");
        assert_eq!(
            out["text"],
            [
                "- dialog \"Settings\" [ref=e1]",
                "  - heading \"Account\" [ref=e2] [level=2]",
                "  - checkbox \"Sync\" [ref=e3] [unchecked] [description=\"Uses mobile data\"]",
                "  - checkbox \"Some\" [ref=e4] [checked=mixed]",
                "  - textbox \"Email\" [ref=e5] [required] [focused] [description=\"We send the receipt here.\"]: \"a@b.c\"",
                "  - button \"Save\" [ref=e6] [disabled] [offscreen]",
                "  - view \"Sheet\" [ref=e7] [drag=y:1/3]",
                "  - text: \"Signed in\"",
                "  - progressbar \"Upload\" [ref=e9]: \"40%\"",
            ]
            .join("\n")
        );
        assert_eq!(out["node_count"], 9);
        assert_eq!(out["ref_count"], 8, "text lines carry no ref");
        assert_eq!(out["truncated"], false);
        assert!(out.get("nodes").is_none());
    }

    #[test]
    fn json_nodes_carry_states_and_test_ids_in_the_browser_shape() {
        let options = SnapshotOptions {
            format: Some("json".into()),
            ..Default::default()
        };
        let out = render(&nodes(), &options, "json\u{0}page");
        let children = &out["nodes"][0]["children"];
        assert_eq!(children[1]["states"], json!({ "checked": false }));
        assert_eq!(children[1]["description"], "Uses mobile data");
        assert!(children[0].get("description").is_none());
        assert_eq!(children[2]["states"], json!({ "checked": "mixed" }));
        assert_eq!(children[4]["testId"], "save");
        assert_eq!(children[4]["states"], json!({ "disabled": true }));
        assert!(out.get("text").is_none());
    }

    #[test]
    fn role_and_name_filters_answer_matching_nodes_flat() {
        let options = SnapshotOptions {
            role: Some("checkbox".into()),
            name: Some("Sync".into()),
            ..Default::default()
        };
        let out = render(&nodes(), &options, "filter\u{0}page");
        assert_eq!(
            out["text"],
            "- checkbox \"Sync\" [ref=e3] [unchecked] [description=\"Uses mobile data\"]"
        );
    }

    #[test]
    fn budgets_cut_the_snapshot_and_say_which() {
        let options = SnapshotOptions {
            max_nodes: Some(3),
            ..Default::default()
        };
        let out = render(&nodes(), &options, "budget\u{0}page");
        assert_eq!(out["truncated"], true);
        assert_eq!(out["node_count"], 3);
        assert!(out["text"].as_str().unwrap().ends_with(
            "- … [truncated: snapshot exceeded max_nodes; pass root to snapshot a subtree]"
        ));
    }

    #[test]
    fn since_last_reports_the_changed_lines_of_the_same_scope() {
        let since = SnapshotOptions {
            since: Some("last".into()),
            ..Default::default()
        };
        let first = render(&nodes(), &since, "diff\u{0}page");
        assert_eq!(first["diff_reason"], "no_previous_snapshot");
        assert!(first["text"].is_string(), "the first one is in full");
        let mut changed = gpu_tree();
        changed["nodes"][0]["children"][1]["checked"] = json!(true);
        let changed: Vec<Value> = changed["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(gpu_node)
            .collect();
        let second = render(&changed, &since, "diff\u{0}page");
        assert_eq!(
            second["diff"]["text"],
            "- - checkbox \"Sync\" [ref=e3] [unchecked] [description=\"Uses mobile data\"]\n+ - checkbox \"Sync\" [ref=e3] [checked] [description=\"Uses mobile data\"]"
        );
        assert!(second.get("text").is_none());
        let other_root = render(&changed, &since, "diff\u{0}root:e1");
        assert_eq!(other_root["diff_reason"], "no_previous_snapshot");
    }
}
