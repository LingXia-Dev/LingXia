//! The authoring contract of roles: what a page must state so its controls and composites work
//! for the keyboard, assistive tech and automation. The engine supplies the behaviour of each
//! role; this reports what the page left out, all at once.
use super::projection::{Projection, Role, SemanticNode};
use crate::interaction::composite::{Composite, Composites};
use crate::interaction::frame::PresentedFrame;
use crate::interaction::keyboard;
use serde::Serialize;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rule {
    /// A control or named container without an accessible name.
    Name,
    /// A composite holding none of its items, or a grid whose rows hold no cells.
    Items,
    /// An item outside the composite its role belongs to.
    Owner,
    /// A role whose required state is missing.
    State,
    /// A tab list or a radio group with several chosen.
    Chosen,
    /// Two sibling controls with the same role and name: neither can be told apart.
    Distinct,
    /// A composite that takes more than one Tab stop.
    TabStops,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Violation {
    pub rule: Rule,
    pub role: Role,
    pub name: String,
    pub test_id: String,
    /// The element's stable path, for nodes without a test id.
    pub identity: String,
    pub tag: &'static str,
    /// The text it shows, cut short.
    pub text: String,
    /// Its node in the frame.
    #[serde(skip)]
    pub index: usize,
    /// Dev builds: where it was written and the components it is in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub message: String,
    /// Logged in dev, never a failure: the page may mean it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub advisory: bool,
}

impl Rule {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Items => "items",
            Self::Owner => "owner",
            Self::State => "state",
            Self::Chosen => "chosen",
            Self::Distinct => "distinct",
            Self::TabStops => "tab-stops",
        }
    }
}

/// `lingxia dev` builds log each violation once per page, under the compiler's `VIEW_A11Y` code,
/// so one log search finds both. Bounded: a page that keeps minting identities stops logging.
#[cfg(feature = "dev")]
pub(crate) fn warn(projection: &Projection, logged: &mut HashSet<(Rule, String, String)>) {
    for violation in review(projection) {
        if logged.len() >= 512 {
            return;
        }
        let key = (
            violation.rule,
            violation.identity.clone(),
            violation.name.clone(),
        );
        if logged.insert(key) {
            let line = line(projection.frame, &violation);
            log::warn!(target: "lingxia_view", "VIEW_A11Y {line}");
        }
    }
}

/// A violation as a dev build logs it: the rule, what is wrong, then the element by its tag,
/// test id and text (without a test id of its own, the nearest one inside it, else above it),
/// and where it was written (its identity when the build records no places).
#[cfg(any(feature = "dev", test))]
pub(crate) fn line(frame: &PresentedFrame, violation: &Violation) -> String {
    let mut element = format!("<{}>", violation.tag);
    if !violation.test_id.is_empty() {
        element.push_str(&format!(" data-testid=\"{}\"", violation.test_id));
    }
    if !violation.text.is_empty() {
        element.push_str(&format!(" \"{}\"", violation.text));
    }
    if let Some(near) = violation
        .test_id
        .is_empty()
        .then(|| near(frame, violation.index))
        .flatten()
    {
        element.push(' ');
        element.push_str(&near);
    }
    format!(
        "{}{}: {}: {element} at {}",
        violation.rule.as_str(),
        if violation.advisory { " (advice)" } else { "" },
        violation.message,
        violation.source.as_deref().unwrap_or(&violation.identity)
    )
}

/// Every contract violation on the page.
pub fn check(projection: &Projection) -> Vec<Violation> {
    let mut found = review(projection);
    found.retain(|violation| !violation.advisory);
    found
}

/// The violations and the advice a dev build logs.
pub(crate) fn review(projection: &Projection) -> Vec<Violation> {
    let frame = projection.frame;
    let composites = Composites::new(frame);
    // The dev problems banner is the session's, not the page's.
    let nodes: Vec<SemanticNode> = projection
        .reading_order()
        .into_iter()
        .filter(|id| *id != crate::semantics::projection::PROBLEMS_ID)
        .filter_map(|id| projection.node(id))
        .collect();
    let mut found = Vec::new();
    // A control with nothing to say is left out of the tree entirely; Tab still reaches it.
    let published: HashSet<usize> = nodes.iter().map(|node| node.index).collect();
    for (index, snapshot) in frame.nodes.iter().enumerate() {
        if published.contains(&index)
            || snapshot.accessibility_hidden == Some(true)
            || !crate::interaction::frame::focusable(snapshot)
            || !crate::interaction::frame::visible(snapshot)
        {
            continue;
        }
        if let Some(node) = projection
            .ids
            .id(index)
            .and_then(|id| projection.acting_node(id))
            .filter(|node| node.name.trim().is_empty())
        {
            found.push(violation(
                frame,
                &node,
                Rule::Name,
                "a focusable control needs an accessible name".into(),
            ));
        }
    }
    for node in &nodes {
        names(frame, node, &mut found);
        states(frame, node, &mut found);
        owners(frame, &composites, node, &mut found);
    }
    for node in &nodes {
        if let Some(kind) = Composite::of(&frame.nodes[node.index]) {
            items(frame, &composites, &nodes, node, kind, &mut found);
        }
    }
    distinct(frame, &nodes, &mut found);
    tab_stops(frame, &composites, &nodes, &mut found);
    found
}

fn violation(
    frame: &PresentedFrame,
    node: &SemanticNode,
    rule: Rule,
    message: String,
) -> Violation {
    let snapshot = &frame.nodes[node.index];
    Violation {
        rule,
        role: node.role,
        name: node.name.clone(),
        test_id: node.test_id.clone(),
        identity: snapshot.identity.to_string(),
        tag: snapshot.tag,
        // A composed control's own text is empty; its words are in its children, which `text` holds.
        text: shown(
            snapshot
                .content
                .as_deref()
                .filter(|content| !content.is_empty())
                .unwrap_or(&snapshot.text),
        ),
        index: node.index,
        source: snapshot.source.as_deref().map(str::to_owned),
        message,
        advisory: false,
    }
}

/// The nearest test id inside node `index` (a descendant's identity is under its ancestor's),
/// else above it.
#[cfg(any(feature = "dev", test))]
fn near(frame: &PresentedFrame, index: usize) -> Option<String> {
    let nodes = &frame.nodes;
    let under = format!("{}/", nodes[index].identity);
    let inside = nodes[index + 1..]
        .iter()
        .find(|node| node.identity.starts_with(&under) && !node.test_id.is_empty());
    if let Some(node) = inside {
        return Some(format!("containing data-testid=\"{}\"", node.test_id));
    }
    let mut identity: &str = &nodes[index].identity;
    while let Some((parent, _)) = identity.rsplit_once('/') {
        identity = parent;
        let found = frame
            .index_of(identity)
            .map(|at| &nodes[at])
            .filter(|node| !node.test_id.is_empty());
        if let Some(node) = found {
            return Some(format!("inside data-testid=\"{}\"", node.test_id));
        }
    }
    None
}

/// `text` on one line, at most 40 characters.
fn shown(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(40) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line,
    }
}

/// The role as the page wrote it, else as the projection gave it.
fn label(frame: &PresentedFrame, node: &SemanticNode) -> String {
    authored(frame, node).map(str::to_owned).unwrap_or_else(|| {
        serde_json::to_value(node.role)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_else(|| format!("{:?}", node.role))
    })
}

fn authored<'a>(frame: &'a PresentedFrame, node: &SemanticNode) -> Option<&'a str> {
    frame.nodes[node.index].role.as_deref()
}

/// Controls a person or agent acts on by name.
fn control(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::CheckBox
            | Role::Switch
            | Role::RadioButton
            | Role::ComboBox
            | Role::TextField
            | Role::Slider
            | Role::Link
            | Role::Tab
            | Role::MenuItem
            | Role::MenuItemCheckBox
            | Role::MenuItemRadio
            | Role::Option
            | Role::TreeItem
    )
}

/// Containers whose name is how a person tells which set they are in. A menu and a tab list
/// usually take theirs from the control that opens or heads them, so they are not required.
fn named_container(role: Role) -> bool {
    matches!(
        role,
        Role::Dialog
            | Role::AlertDialog
            | Role::ListBox
            | Role::RadioGroup
            | Role::Tree
            | Role::Grid
    )
}

fn names(frame: &PresentedFrame, node: &SemanticNode, found: &mut Vec<Violation>) {
    if node.name.trim().is_empty() && (control(node.role) || named_container(node.role)) {
        found.push(violation(
            frame,
            node,
            Rule::Name,
            format!("a {} needs an accessible name", label(frame, node)),
        ));
    }
}

/// Required states of authored roles; native elements always carry theirs.
fn states(frame: &PresentedFrame, node: &SemanticNode, found: &mut Vec<Violation>) {
    if authored(frame, node).is_none() {
        return;
    }
    let missing = match node.role {
        Role::CheckBox
        | Role::Switch
        | Role::RadioButton
        | Role::MenuItemCheckBox
        | Role::MenuItemRadio => node.checked.is_none().then_some("aria-checked"),
        Role::Tab => node.selected.is_none().then_some("aria-selected"),
        Role::ComboBox => node.expanded.is_none().then_some("aria-expanded"),
        _ => None,
    };
    if let Some(state) = missing {
        found.push(violation(
            frame,
            node,
            Rule::State,
            format!("a {} needs {state}", label(frame, node)),
        ));
    }
}

/// The composite an authored item role must sit in.
fn owner_kind(frame: &PresentedFrame, node: &SemanticNode) -> Option<Composite> {
    Some(match authored(frame, node)? {
        "tab" => Composite::TabList,
        "menuitem" | "menuitemcheckbox" | "menuitemradio" => Composite::Menu,
        "option" => Composite::ListBox,
        "radio" => Composite::RadioGroup,
        "treeitem" => Composite::Tree,
        "gridcell" | "columnheader" | "rowheader" => Composite::Grid,
        _ => return None,
    })
}

fn owners(
    frame: &PresentedFrame,
    composites: &Composites,
    node: &SemanticNode,
    found: &mut Vec<Violation>,
) {
    let Some(kind) = owner_kind(frame, node) else {
        return;
    };
    if composites.container_of(node.index).map(|(_, k)| k) != Some(kind) {
        found.push(violation(
            frame,
            node,
            Rule::Owner,
            format!(
                "a {} must sit inside a {}",
                label(frame, node),
                composite_name(kind)
            ),
        ));
    }
}

fn composite_name(kind: Composite) -> &'static str {
    match kind {
        Composite::Menu => "menu",
        Composite::TabList => "tablist",
        Composite::RadioGroup => "radiogroup",
        Composite::Toolbar => "toolbar",
        Composite::ListBox => "listbox",
        Composite::Tree => "tree",
        Composite::Grid => "grid",
    }
}

fn items(
    frame: &PresentedFrame,
    composites: &Composites,
    nodes: &[SemanticNode],
    container: &SemanticNode,
    kind: Composite,
    found: &mut Vec<Violation>,
) {
    let members: Vec<&SemanticNode> = nodes
        .iter()
        .filter(|node| {
            composites
                .container_of(node.index)
                .is_some_and(|(owner, _)| owner == container.index)
        })
        .collect();
    // A list box, tree or grid may be empty for now: no results, an empty folder.
    let never_empty = matches!(
        kind,
        Composite::Menu | Composite::TabList | Composite::RadioGroup | Composite::Toolbar
    );
    if members.is_empty() {
        // Rows without cells: assistive tech hears a grid that arrows cannot move through.
        let rows = kind == Composite::Grid
            && nodes.iter().any(|node| {
                authored(frame, node) == Some("row") && descends(frame, node.index, container.index)
            });
        if rows {
            found.push(violation(
                frame,
                container,
                Rule::Items,
                "a grid's rows need role=\"gridcell\" cells; a read-only table is not a grid"
                    .into(),
            ));
            return;
        }
        if !never_empty {
            return;
        }
        found.push(violation(
            frame,
            container,
            Rule::Items,
            format!("a {} holds none of its items", composite_name(kind)),
        ));
        return;
    }
    match kind {
        Composite::TabList => {
            let selected = members
                .iter()
                .filter(|tab| tab.selected == Some(true))
                .count();
            // None selected is a tab bar whose value matches no tab, which a page may mean.
            if selected > 1 {
                found.push(violation(
                    frame,
                    container,
                    Rule::Chosen,
                    format!("a tablist selects at most one tab; it selects {selected}"),
                ));
            } else if selected == 0 {
                found.push(Violation {
                    advisory: true,
                    ..violation(
                        frame,
                        container,
                        Rule::Chosen,
                        "a tablist selects none of its tabs".into(),
                    )
                });
            }
        }
        Composite::RadioGroup => {
            let checked = members
                .iter()
                .filter(|radio| radio.checked == Some(true))
                .count();
            if checked > 1 {
                found.push(violation(
                    frame,
                    container,
                    Rule::Chosen,
                    format!("a radiogroup checks at most one radio; it checks {checked}"),
                ));
            }
        }
        _ => {}
    }
}

/// Identity of a node's direct parent element.
fn parent(identity: &str) -> &str {
    identity.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn distinct(frame: &PresentedFrame, nodes: &[SemanticNode], found: &mut Vec<Violation>) {
    let mut seen = HashSet::new();
    for node in nodes {
        if !control(node.role) || !node.enabled || node.name.trim().is_empty() {
            continue;
        }
        let key = (
            parent(&frame.nodes[node.index].identity),
            label(frame, node),
            node.name.as_str(),
        );
        if !seen.insert(key) {
            found.push(violation(
                frame,
                node,
                Rule::Distinct,
                format!(
                    "two {}s beside each other are both named \"{}\"",
                    label(frame, node),
                    node.name
                ),
            ));
        }
    }
}

fn descends(frame: &PresentedFrame, index: usize, ancestor: usize) -> bool {
    let node: &str = &frame.nodes[index].identity;
    let ancestor: &str = &frame.nodes[ancestor].identity;
    node.len() > ancestor.len()
        && node.starts_with(ancestor)
        && node.as_bytes()[ancestor.len()] == b'/'
}

/// Charges each Tab stop to its nearest composite, so a radio group inside a toolbar counts
/// toward the group alone. Menus keep every item a stop and composites without items are not
/// roved, so neither is reported.
fn tab_stops(
    frame: &PresentedFrame,
    composites: &Composites,
    nodes: &[SemanticNode],
    found: &mut Vec<Violation>,
) {
    let containers: Vec<(&SemanticNode, Composite)> = nodes
        .iter()
        .filter_map(|node| Composite::of(&frame.nodes[node.index]).map(|kind| (node, kind)))
        .collect();
    if containers.is_empty() {
        return;
    }
    // The stops a Tab walk visits, found in one pass: each composite elects one.
    let scope = keyboard::active_dialog(frame);
    let mut counts = vec![0usize; containers.len()];
    for index in 0..frame.nodes.len() {
        let stop = scope.is_none_or(|scope| descends(frame, index, scope))
            && keyboard::candidate(frame, index, |_| true)
            && composites.tab_stop(frame, index, |_| None, |_| true);
        if !stop {
            continue;
        }
        let nearest = containers
            .iter()
            .enumerate()
            .filter(|(_, (container, _))| descends(frame, index, container.index))
            .max_by_key(|(_, (container, _))| frame.nodes[container.index].identity.len());
        if let Some((slot, _)) = nearest {
            counts[slot] += 1;
        }
    }
    for ((container, kind), count) in containers.iter().zip(counts) {
        let roved = *kind != Composite::Menu
            && nodes.iter().any(|node| {
                composites
                    .container_of(node.index)
                    .is_some_and(|(owner, _)| owner == container.index)
            });
        if count > 1 && roved {
            found.push(violation(
                frame,
                container,
                Rule::TabStops,
                format!(
                    "a {} takes one Tab stop; it takes {count}",
                    composite_name(*kind)
                ),
            ));
        }
    }
}
