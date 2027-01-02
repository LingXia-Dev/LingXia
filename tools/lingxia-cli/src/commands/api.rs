//! `lingxia api <query>`: the Logic (`@lingxia/logic`) and View (`@lingxia/view`) API catalogues,
//! each the package's `api.json`, one entry at a time.

use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const EMBEDDED: &str = include_str!("../../../../packages/lingxia-logic/api.json");
const EMBEDDED_VIEW: &str = include_str!("../../../../packages/lingxia-view/api.json");
const SUPPORTED_SCHEMA: u64 = 1;
const MAX_LINES: usize = 60;
const MAX_FIELDS: usize = 10;
const MAX_TYPES: usize = 3;

#[derive(Deserialize)]
struct Member {
    path: String,
    kind: String,
    entry: String,
    summary: String,
    description: String,
    signatures: Vec<Signature>,
    #[serde(rename = "type")]
    value_type: Option<String>,
    types: Vec<String>,
    #[serde(default)]
    tags: Tags,
    #[serde(default)]
    examples: Vec<String>,
    source: Option<String>,
    /// Caller set from the Logic catalogue.
    #[serde(default)]
    audience: Option<String>,
}

#[derive(Deserialize)]
struct Signature {
    text: String,
    parameters: Vec<Parameter>,
    #[serde(default)]
    returns: String,
    /// This overload's own sentence, when every overload has one.
    doc: Option<String>,
}

#[derive(Deserialize)]
struct Parameter {
    name: String,
    #[serde(rename = "type")]
    param_type: String,
    required: bool,
}

#[derive(Deserialize, Default)]
struct Tags {
    #[serde(default)]
    throws: Vec<Throws>,
    #[serde(default)]
    platform: Vec<String>,
    #[serde(default)]
    permission: Vec<String>,
    #[serde(default)]
    supports: Vec<String>,
    default: Option<String>,
}

#[derive(Deserialize)]
struct Throws {
    code: Option<String>,
    when: String,
}

#[derive(Deserialize)]
struct TypeEntry {
    name: String,
    summary: String,
    description: String,
    text: Option<String>,
    fields: Vec<Field>,
    source: Option<String>,
}

#[derive(Deserialize)]
struct Field {
    name: String,
    #[serde(rename = "type")]
    field_type: String,
    required: bool,
    summary: String,
    default: Option<String>,
    #[serde(default)]
    tags: Tags,
}

pub struct Catalogue {
    package: String,
    version: String,
    /// The project file it was read from; `None` for the copy this CLI carries.
    origin: Option<PathBuf>,
    members: Vec<Member>,
    raw_members: Vec<Value>,
    types: Vec<TypeEntry>,
    raw_types: Vec<Value>,
    aliases: BTreeMap<String, Vec<String>>,
    /// Web globals Logic has: name → declaration line (` — note` when the d.ts has one).
    globals: BTreeMap<String, String>,
    /// Names Logic does not have: name → what to use instead.
    absent: BTreeMap<String, String>,
}

impl Catalogue {
    fn parse(text: &str, origin: Option<PathBuf>) -> Result<Self> {
        Self::from_value(
            &serde_json::from_str(text).context("parse api.json")?,
            origin,
        )
    }

    fn from_value(value: &Value, origin: Option<PathBuf>) -> Result<Self> {
        let schema = value["schema"].as_u64().unwrap_or(0);
        anyhow::ensure!(
            schema <= SUPPORTED_SCHEMA,
            "api.json schema {schema} is newer than this CLI reads ({SUPPORTED_SCHEMA})"
        );
        let raw_members = value["members"].as_array().cloned().unwrap_or_default();
        let raw_types = value["types"].as_array().cloned().unwrap_or_default();
        Ok(Self {
            package: value["package"]
                .as_str()
                .unwrap_or("@lingxia/logic")
                .to_string(),
            version: value["version"].as_str().unwrap_or("unknown").to_string(),
            origin,
            members: raw_members
                .iter()
                .map(|m| serde_json::from_value(m.clone()))
                .collect::<Result<_, _>>()
                .context("read api.json members")?,
            types: raw_types
                .iter()
                .map(|t| serde_json::from_value(t.clone()))
                .collect::<Result<_, _>>()
                .context("read api.json types")?,
            aliases: serde_json::from_value(value["aliases"].clone()).unwrap_or_default(),
            globals: serde_json::from_value(value["globals"].clone()).unwrap_or_default(),
            absent: serde_json::from_value(value["absent"].clone()).unwrap_or_default(),
            raw_members,
            raw_types,
        })
    }

    pub fn embedded() -> Self {
        Self::parse(EMBEDDED, None).expect("the embedded api.json parses")
    }

    fn member(&self, path: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.path == path)
    }

    fn type_entry(&self, name: &str) -> Option<&TypeEntry> {
        self.types.iter().find(|t| t.name == name)
    }

    fn children(&self, path: &str) -> Vec<&Member> {
        let prefix = format!("{path}.");
        self.members
            .iter()
            .filter(|m| {
                m.path
                    .strip_prefix(&prefix)
                    .is_some_and(|rest| !rest.contains('.'))
            })
            .collect()
    }
}

#[derive(Deserialize)]
struct Element {
    name: String,
    kind: String,
    tag: String,
    summary: String,
    description: String,
    props: Vec<ElementProp>,
    styles: Vec<String>,
}

#[derive(Deserialize)]
struct ElementProp {
    name: String,
    #[serde(rename = "type")]
    prop_type: String,
    required: bool,
    #[serde(default)]
    doc: String,
}

#[derive(Deserialize)]
struct Prop {
    name: String,
    variants: Vec<Variant>,
}

#[derive(Deserialize)]
struct Variant {
    #[serde(rename = "type")]
    prop_type: String,
    required: bool,
    #[serde(default)]
    doc: String,
    /// Element names; `*` is every element.
    elements: Vec<String>,
}

#[derive(Deserialize)]
struct ErrorCode {
    name: String,
    stages: Vec<String>,
    severity: String,
    when: String,
    fix: String,
}

#[derive(Deserialize)]
struct Style {
    name: String,
    #[serde(rename = "type")]
    style_type: String,
    css: Vec<String>,
    doc: String,
    #[serde(default)]
    paint: bool,
    elements: Vec<String>,
    classes: Vec<String>,
}

#[derive(Deserialize)]
struct Utility {
    name: String,
    section: Option<String>,
    classes: Vec<String>,
    count: usize,
    keys: Vec<String>,
    refused: Option<String>,
}

/// `@lingxia/view`'s catalogue: its exports and types read as a `Catalogue`, plus the language.
pub struct View {
    api: Catalogue,
    elements: Vec<Element>,
    props: Vec<Prop>,
    errors: Vec<ErrorCode>,
    styles: Vec<Style>,
    utilities: Vec<Utility>,
    /// Names `@lingxia/view` re-exports: name → the module they come from.
    reexports: BTreeMap<String, String>,
    raw: Value,
}

impl View {
    fn parse(text: &str, origin: Option<PathBuf>) -> Result<Self> {
        let raw: Value = serde_json::from_str(text).context("parse api.json")?;
        let section = |name: &str| raw[name].clone();
        Ok(Self {
            api: Catalogue::from_value(&raw, origin)?,
            elements: serde_json::from_value(section("elements")).context("read elements")?,
            props: serde_json::from_value(section("props")).context("read props")?,
            errors: serde_json::from_value(section("errors")).context("read errors")?,
            styles: serde_json::from_value(section("styles")).context("read styles")?,
            utilities: serde_json::from_value(section("utilities")).context("read utilities")?,
            reexports: serde_json::from_value(section("reexports")).unwrap_or_default(),
            raw,
        })
    }

    pub fn embedded() -> Self {
        Self::parse(EMBEDDED_VIEW, None).expect("the embedded View api.json parses")
    }

    fn raw_entry(&self, entry: &ViewRef) -> Value {
        let at = |section: &str, i: usize| self.raw[section][i].clone();
        match *entry {
            ViewRef::Element(i) => at("elements", i),
            ViewRef::Prop(i) => at("props", i),
            ViewRef::Member(i) => self.api.raw_members[i].clone(),
            ViewRef::Type(i) => self.api.raw_types[i].clone(),
            ViewRef::Error(i) => at("errors", i),
            ViewRef::Style(i) => at("styles", i),
            ViewRef::Utility(i) => at("utilities", i),
        }
    }

    /// Name, kind and one-line summary, for a list row.
    fn row(&self, entry: &ViewRef) -> (String, String, String) {
        match *entry {
            ViewRef::Element(i) => {
                let e = &self.elements[i];
                (format!("<{}>", e.name), e.kind.clone(), e.summary.clone())
            }
            ViewRef::Prop(i) => {
                let p = &self.props[i];
                let doc = p.variants.first().map_or("", |v| v.doc.as_str());
                (p.name.clone(), "prop".into(), summary(doc))
            }
            ViewRef::Member(i) => {
                let m = &self.api.members[i];
                (m.path.clone(), head(m), m.summary.clone())
            }
            ViewRef::Type(i) => {
                let t = &self.api.types[i];
                (t.name.clone(), "type".into(), t.summary.clone())
            }
            ViewRef::Error(i) => {
                let e = &self.errors[i];
                (e.name.clone(), "error".into(), summary(&e.when))
            }
            ViewRef::Style(i) => {
                let s = &self.styles[i];
                (s.name.clone(), "style".into(), summary(&s.doc))
            }
            ViewRef::Utility(i) => {
                let u = &self.utilities[i];
                let note = match &u.section {
                    Some(section) => format!("{} ({} classes)", section, u.count),
                    None => "not supported".to_string(),
                };
                (u.name.clone(), "classes".into(), note)
            }
        }
    }

    /// Every entry with its name, summary and the rest of its text, for word search.
    fn searchable(&self) -> Vec<(ViewRef, String, String, String)> {
        let mut out = Vec::new();
        for (i, e) in self.elements.iter().enumerate() {
            out.push((
                ViewRef::Element(i),
                e.name.clone(),
                e.summary.clone(),
                e.description.clone(),
            ));
        }
        for (i, p) in self.props.iter().enumerate() {
            let docs: Vec<&str> = p.variants.iter().map(|v| v.doc.as_str()).collect();
            out.push((
                ViewRef::Prop(i),
                p.name.clone(),
                summary(docs.first().copied().unwrap_or("")),
                docs.join(" "),
            ));
        }
        for (i, m) in self.api.members.iter().enumerate() {
            out.push((
                ViewRef::Member(i),
                m.path.clone(),
                m.summary.clone(),
                m.description.clone(),
            ));
        }
        for (i, e) in self.errors.iter().enumerate() {
            out.push((
                ViewRef::Error(i),
                e.name.clone(),
                e.when.clone(),
                e.fix.clone(),
            ));
        }
        for (i, s) in self.styles.iter().enumerate() {
            out.push((
                ViewRef::Style(i),
                s.name.clone(),
                summary(&s.doc),
                s.doc.clone(),
            ));
        }
        for (i, u) in self.utilities.iter().enumerate() {
            out.push((
                ViewRef::Utility(i),
                u.name.clone(),
                String::new(),
                String::new(),
            ));
        }
        out
    }

    /// Names a near miss may offer.
    fn names(&self) -> impl Iterator<Item = &str> {
        self.elements
            .iter()
            .map(|e| e.name.as_str())
            .chain(self.api.members.iter().map(|m| m.path.as_str()))
            .chain(self.api.types.iter().map(|t| t.name.as_str()))
            .chain(self.props.iter().map(|p| p.name.as_str()))
            .chain(self.errors.iter().map(|e| e.name.as_str()))
            .chain(self.styles.iter().map(|s| s.name.as_str()))
    }

    fn element(&self, name: &str) -> Option<usize> {
        let name = name.trim_start_matches('<').trim_end_matches('>');
        self.elements
            .iter()
            .position(|e| e.name == name || e.tag == name)
    }
}

/// Both catalogues `lingxia api` answers from.
pub struct Catalogues {
    logic: Catalogue,
    view: View,
    /// UI parts the project's component catalogues offer (`lingxia ui info`): name, package.
    parts: Vec<(String, String)>,
}

impl Catalogues {
    #[cfg(test)]
    fn embedded() -> Self {
        Self {
            logic: Catalogue::embedded(),
            view: View::embedded(),
            parts: Vec::new(),
        }
    }

    fn part(&self, name: &str) -> Option<&(String, String)> {
        self.parts
            .iter()
            .find(|(part, _)| part.eq_ignore_ascii_case(name))
    }
}

/// A developer's word for what the API names otherwise; matched after exact names, words stemmed.
const WORDS: &[(&str, &[&str])] = &[
    ("request", &["fetch"]),
    ("http request", &["fetch"]),
    ("http", &["fetch"]),
    ("ajax", &["fetch"]),
    ("xhr", &["fetch"]),
    ("dark mode", &["lx.app.appearance", "Env"]),
    ("color scheme", &["lx.app.appearance", "Env"]),
    ("reorder", &["onReorder"]),
    ("drag reorder", &["onReorder"]),
    ("sortable", &["onReorder"]),
    ("state", &["useLocal"]),
    ("usestate", &["useLocal"]),
    ("settimeout", &["useTimer"]),
    ("setinterval", &["useEvery"]),
    ("flatlist", &["List"]),
    ("virtual list", &["List"]),
    ("recyclerview", &["List"]),
    ("text field", &["input", "textarea"]),
    ("text input", &["input", "textarea"]),
    ("modal", &["dialog"]),
    ("click", &["onClick"]),
    ("tap", &["onClick"]),
    ("i18n", &["t", "lx.app.t"]),
    ("navigate", &["lx.nav.go", "link"]),
];

/// A word without a plain inflection: `reorders`, `reordering`, `reordered` → `reorder`.
fn stem(word: &str) -> &str {
    for suffix in ["ing", "ed", "es", "s"] {
        if let Some(stem) = word.strip_suffix(suffix)
            && stem.len() >= 3
        {
            return stem;
        }
    }
    word
}

/// The targets of a developer's word for the query, if the table has it.
fn words_for(query: &str) -> Option<&'static [&'static str]> {
    let normal = |text: &str| -> Vec<String> {
        text.split_whitespace()
            .map(|w| stem(&w.to_lowercase()).to_string())
            .collect()
    };
    let query = normal(query);
    WORDS
        .iter()
        .find(|(word, _)| normal(word) == query)
        .map(|(_, targets)| *targets)
}

#[derive(Clone, Copy, PartialEq)]
enum ViewRef {
    Element(usize),
    Prop(usize),
    Member(usize),
    Type(usize),
    Error(usize),
    Style(usize),
    Utility(usize),
}

/// The first sentence: a stop inside a code span or before a lower-case word does not end it.
fn summary(text: &str) -> String {
    let prose = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = prose.chars().collect();
    let mut in_code = false;
    for i in 0..chars.len() {
        match chars[i] {
            '`' => in_code = !in_code,
            '.' | '!' | '?' if !in_code => {
                let ends = i + 1 == chars.len()
                    || (chars[i + 1] == ' '
                        && !chars
                            .get(i + 2)
                            .is_some_and(|c| c.is_lowercase() || matches!(c, '(' | '`')));
                if ends {
                    return chars[..=i].iter().collect();
                }
            }
            _ => {}
        }
    }
    prose
}

/// The project's installed `@lingxia/logic` catalogue, nearest the working directory first.
fn project_catalogue(start: &Path) -> Option<PathBuf> {
    start.ancestors().find_map(|dir| {
        [
            dir.join("node_modules"),
            dir.join("lxapp").join("node_modules"),
        ]
        .into_iter()
        .map(|base| base.join("@lingxia/logic/api.json"))
        .find(|file| file.is_file())
    })
}

/// The project's installed `@lingxia/view` package directory, nearest the working directory first.
fn project_view(start: &Path) -> Option<PathBuf> {
    start.ancestors().find_map(|dir| {
        [
            dir.join("node_modules"),
            dir.join("lxapp").join("node_modules"),
        ]
        .into_iter()
        .map(|base| base.join("@lingxia/view"))
        .find(|package| package.join("package.json").is_file())
    })
}

pub enum Outcome {
    Found(String),
    Miss(String),
}

/// Answer a query; the text is what `lingxia api` prints.
pub fn answer(catalogues: &Catalogues, query: &str, json: bool) -> Outcome {
    let query = query.trim();
    let catalogue = &catalogues.logic;
    let hits = resolve(catalogues, query);
    if let Hits::Redirect(target) = &hits {
        return match answer(catalogues, target, json) {
            Outcome::Found(text) if !json => {
                Outcome::Found(format!("\"{query}\" → {target}\n{text}"))
            }
            outcome => outcome,
        };
    }
    let part = catalogues.part(query);
    // A View member that Logic also has as a web global (`fetch`): answer for both runtimes.
    let logic_global = match &hits {
        Hits::View(ViewRef::Member(i)) => {
            let path = &catalogues.view.api.members[*i].path;
            catalogue.globals.contains_key(path).then(|| path.clone())
        }
        _ => None,
    };
    if json {
        let elsewhere = |entry: Value| serde_json::to_string_pretty(&[entry]).unwrap_or_default();
        return match &hits {
            Hits::Miss(nearest) => {
                let mut entry =
                    serde_json::json!({ "name": query, "kind": "miss", "nearest": nearest });
                if let Some((name, package)) = part {
                    entry["part"] = serde_json::json!({ "name": name, "package": package });
                }
                Outcome::Miss(elsewhere(entry))
            }
            Hits::Global(name) => Outcome::Found(elsewhere(serde_json::json!({
                "name": name,
                "kind": "global",
                "summary": catalogue.globals[name],
                "types": "@lingxia/logic/globals",
            }))),
            Hits::Absent(name) => Outcome::Miss(elsewhere(serde_json::json!({
                "name": name,
                "kind": "absent",
                "note": catalogue.absent[name],
            }))),
            _ => {
                let mut entries = json_entries(catalogues, &hits);
                if let Some(name) = &logic_global {
                    entries.push(serde_json::json!({
                        "name": name,
                        "kind": "global",
                        "summary": catalogue.globals[name],
                        "types": "@lingxia/logic/globals",
                    }));
                }
                Outcome::Found(serde_json::to_string_pretty(&entries).unwrap_or_default())
            }
        };
    }
    let view = &catalogues.view;
    match hits {
        Hits::Root => Outcome::Found(render_root(catalogues)),
        Hits::Member(i) => {
            let member = &catalogue.members[i];
            let mut text = if member.kind == "namespace" {
                render_namespace(catalogue, member)
            } else {
                render_member(catalogue, member)
            };
            if let Some(module) = view.reexports.get(&member.path) {
                text.push_str(&format!(
                    "Also        re-exported by '@lingxia/view' (from '{module}')\n"
                ));
            }
            Outcome::Found(text)
        }
        Hits::Type(i) => Outcome::Found(render_type(catalogue, &catalogue.types[i], &[])),
        Hits::View(entry) => {
            let mut text = render_view(view, entry);
            if let Some((name, package)) = part {
                text.push_str(&format!(
                    "Also        UI part {name} in {package} (`lingxia ui info {name}`)\n"
                ));
            }
            if let Some(name) = &logic_global {
                text.push('\n');
                text.push_str(&render_global(catalogue, name));
            }
            Outcome::Found(text)
        }
        Hits::ElementProp(element, prop) => Outcome::Found(render_prop(view, prop, Some(element))),
        Hits::List(title, entries) => Outcome::Found(render_list(catalogues, &title, &entries)),
        Hits::Global(name) => Outcome::Found(render_global(catalogue, &name)),
        Hits::Absent(name) => Outcome::Miss(format!(
            "\"{name}\" is not in the Logic API. {}",
            catalogue.absent[&name]
        )),
        Hits::Miss(_) if part.is_some() => {
            let (name, package) = part.expect("checked");
            Outcome::Miss(format!(
                "\"{query}\" is not in the Logic or View API; it is a UI part in {package}: `lingxia ui info {name}`"
            ))
        }
        Hits::Redirect(_) => unreachable!("answered above"),
        Hits::Miss(nearest) if nearest.is_empty() => Outcome::Miss(format!(
            "\"{query}\" is not in the Logic or View API. `lingxia api` lists what is."
        )),
        Hits::Miss(nearest) => Outcome::Miss(format!(
            "\"{query}\" is not in the Logic or View API. Nearest: {}",
            nearest.join(", ")
        )),
    }
}

enum Hits {
    Root,
    Member(usize),
    Type(usize),
    View(ViewRef),
    /// A prop as one element takes it: element, prop.
    ElementProp(usize, usize),
    List(String, Vec<Entry>),
    /// A web global Logic has, outside `lx`.
    Global(String),
    /// A name Logic does not have.
    Absent(String),
    /// A developer's word for one API name: answer that name.
    Redirect(String),
    Miss(Vec<String>),
}

#[derive(Clone, PartialEq)]
enum Entry {
    Logic(String),
    View(ViewRef),
}

fn resolve(catalogues: &Catalogues, query: &str) -> Hits {
    if query.is_empty() {
        return Hits::Root;
    }
    let catalogue = &catalogues.logic;
    let position = |path: &str| catalogue.members.iter().position(|m| m.path == path);
    if let Some(i) = position(query) {
        return Hits::Member(i);
    }
    if let Some(i) = position(&format!("lx.{query}"))
        && catalogue.members[i].kind == "namespace"
    {
        return Hits::Member(i);
    }
    if let Some(i) = catalogue.types.iter().position(|t| t.name == query) {
        return Hits::Type(i);
    }
    if let Some(hit) = view_exact(&catalogues.view, query) {
        return hit;
    }
    if let Some(i) = catalogue
        .members
        .iter()
        .position(|m| m.path.eq_ignore_ascii_case(query))
    {
        return Hits::Member(i);
    }
    if let Some(hit) = view_ignoring_case(&catalogues.view, query) {
        return hit;
    }
    if let Some(targets) = words_for(query) {
        return match targets {
            [target] => Hits::Redirect(target.to_string()),
            _ => Hits::List(
                format!("\"{query}\" in this API"),
                targets
                    .iter()
                    .filter_map(|target| match resolve(catalogues, target) {
                        Hits::Member(i) => Some(Entry::Logic(catalogue.members[i].path.clone())),
                        Hits::View(entry) => Some(Entry::View(entry)),
                        _ => None,
                    })
                    .collect(),
            ),
        };
    }
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.len() == 1 && !query.contains('.') {
        let last_is = |m: &&Member, exact: bool| {
            m.path.rsplit('.').next().is_some_and(|last| {
                if exact {
                    last == query
                } else {
                    last.eq_ignore_ascii_case(query)
                }
            })
        };
        let mut named: Vec<String> = catalogue
            .members
            .iter()
            .filter(|m| last_is(m, true))
            .map(|m| m.path.clone())
            .collect();
        if named.is_empty() {
            named = catalogue
                .members
                .iter()
                .filter(|m| last_is(m, false))
                .map(|m| m.path.clone())
                .collect();
        }
        match named.len() {
            0 => {}
            1 => return Hits::Member(position(&named[0]).unwrap_or_default()),
            _ => {
                return Hits::List(
                    format!("\"{query}\" names {} members", named.len()),
                    named.into_iter().map(Entry::Logic).collect(),
                );
            }
        }
    }
    let last = query.rsplit('.').next().unwrap_or(query);
    if words.len() == 1 && alias(catalogue, last).is_some() {
        return Hits::Miss(nearest(catalogues, query, 3));
    }
    if words.len() == 1
        && !query.contains('.')
        && let Some(hits) = elsewhere(catalogue, query)
    {
        return hits;
    }
    let found = free_text(catalogues, &words);
    if !found.is_empty() {
        return Hits::List(format!("best matches for \"{query}\""), found);
    }
    Hits::Miss(nearest(catalogues, query, 3))
}

/// A View name: `useLocal`, `textarea`, `onReorder`, `VIEW_PROP`, `cursor`, `rounded-lg`, or a
/// prop of one element (`textarea.maxLength`, `textarea maxLength`). `style width`, `prop …`,
/// `type …` and `class …` pick one kind where a name has several.
fn view_exact(view: &View, query: &str) -> Option<Hits> {
    let pair = query
        .split_once(char::is_whitespace)
        .map(|(a, b)| (a, b.trim()))
        .or_else(|| query.split_once('.'));
    if let Some((first, second)) = pair {
        let only =
            |found: Option<usize>, hit: fn(usize) -> ViewRef| found.map(|i| Hits::View(hit(i)));
        match first {
            "style" => {
                return only(
                    view.styles.iter().position(|s| s.name == second),
                    ViewRef::Style,
                );
            }
            "prop" => {
                return only(
                    view.props.iter().position(|p| p.name == second),
                    ViewRef::Prop,
                );
            }
            "type" => {
                return only(
                    view.api.types.iter().position(|t| t.name == second),
                    ViewRef::Type,
                );
            }
            "class" => return only(utility(view, second), ViewRef::Utility),
            _ => {}
        }
        if let Some(element) = view.element(first) {
            let name = &view.elements[element].name;
            let found = view
                .props
                .iter()
                .position(|p| {
                    p.name.eq_ignore_ascii_case(second)
                        && p.variants
                            .iter()
                            .any(|v| v.elements.iter().any(|e| e == "*" || e == name))
                })
                .map(|prop| Hits::ElementProp(element, prop));
            // `checkbox.checked` names a prop; `list reorder` may be words.
            if found.is_none() && query.contains('.') {
                return Some(Hits::Miss(element_nearest(view, element, second)));
            }
            return found;
        }
    }
    let hit = |entry| Some(Hits::View(entry));
    if let Some(i) = view.api.members.iter().position(|m| m.path == query) {
        // `List` is the element first; its component function comes with it.
        if let Some(e) = view.element(query) {
            return hit(ViewRef::Element(e));
        }
        return hit(ViewRef::Member(i));
    }
    if let Some(i) = view.element(query) {
        return hit(ViewRef::Element(i));
    }
    if let Some(i) = view.api.types.iter().position(|t| t.name == query) {
        return hit(ViewRef::Type(i));
    }
    if let Some(i) = view
        .errors
        .iter()
        .position(|e| e.name.eq_ignore_ascii_case(query))
    {
        return hit(ViewRef::Error(i));
    }
    if let Some(i) = view.props.iter().position(|p| p.name == query) {
        return hit(ViewRef::Prop(i));
    }
    if let Some(i) = view
        .styles
        .iter()
        .position(|s| s.name == query || s.css.iter().any(|c| c == query))
    {
        return hit(ViewRef::Style(i));
    }
    if let Some(i) = view
        .elements
        .iter()
        .position(|e| e.name.eq_ignore_ascii_case(query))
    {
        return hit(ViewRef::Element(i));
    }
    utility(view, query).map(|i| Hits::View(ViewRef::Utility(i)))
}

/// A View hook, function, type or prop whose name differs from the query only in case.
fn view_ignoring_case(view: &View, query: &str) -> Option<Hits> {
    let same = |name: &str| name.eq_ignore_ascii_case(query);
    if let Some(i) = view.api.members.iter().position(|m| same(&m.path)) {
        return Some(Hits::View(ViewRef::Member(i)));
    }
    if let Some(i) = view.api.types.iter().position(|t| same(&t.name)) {
        return Some(Hits::View(ViewRef::Type(i)));
    }
    view.props
        .iter()
        .position(|p| same(&p.name))
        .map(|i| Hits::View(ViewRef::Prop(i)))
}

/// What an element offers in place of a prop it lacks: close names, else its value props.
fn element_nearest(view: &View, element: usize, prop: &str) -> Vec<String> {
    let element = &view.elements[element];
    let wanted = prop.to_lowercase();
    let within = (wanted.chars().count() / 3).max(1);
    let mut ranked: Vec<(usize, &str)> = element
        .props
        .iter()
        .map(|p| (distance(&wanted, &p.name.to_lowercase()), p.name.as_str()))
        .filter(|(edits, _)| *edits <= within)
        .collect();
    ranked.sort();
    let mut names: Vec<&str> = ranked.into_iter().map(|(_, name)| name).collect();
    if names.is_empty() {
        names = element
            .props
            .iter()
            .map(|p| p.name.as_str())
            .filter(|name| {
                matches!(
                    *name,
                    "value" | "values" | "bind" | "defaultValue" | "onChange" | "onInput"
                )
            })
            .collect();
    }
    names
        .into_iter()
        .take(4)
        .map(|name| format!("{}.{name}", element.name))
        .collect()
}

/// A class family by name, or the family a class belongs to (`rounded-lg` → `rounded`).
fn utility(view: &View, query: &str) -> Option<usize> {
    let query = query.trim_start_matches('-');
    view.utilities
        .iter()
        .enumerate()
        .filter(|(_, u)| {
            query == u.name
                || (query
                    .strip_prefix(u.name.as_str())
                    .is_some_and(|rest| rest.starts_with('-'))
                    && u.section.is_some())
        })
        .max_by_key(|(_, u)| u.name.len())
        .map(|(i, _)| i)
}

/// A name that lives outside the Logic API: a web global or a known absentee.
fn elsewhere(catalogue: &Catalogue, query: &str) -> Option<Hits> {
    let named = |map: &BTreeMap<String, String>| {
        map.get_key_value(query)
            .or_else(|| {
                map.iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case(query))
            })
            .map(|(name, _)| name.clone())
    };
    named(&catalogue.globals)
        .map(Hits::Global)
        .or_else(|| named(&catalogue.absent).map(Hits::Absent))
}

fn alias<'a>(catalogue: &'a Catalogue, name: &str) -> Option<&'a Vec<String>> {
    let name = name.to_lowercase();
    catalogue
        .aliases
        .iter()
        .find(|(alias, _)| alias.to_lowercase() == name)
        .map(|(_, targets)| targets)
}

const STOP_WORDS: &[&str] = &[
    "a", "an", "the", "to", "of", "and", "or", "for", "in", "on", "with", "from", "is", "it",
];

/// Lowercase whole words, camelCase split: `lx.pick.readText` → lx, pick, read, text.
fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        let mut current = String::new();
        let mut previous_lower = false;
        for c in word.chars() {
            if c.is_uppercase() && previous_lower && !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            previous_lower = c.is_lowercase() || c.is_ascii_digit();
            current.extend(c.to_lowercase());
        }
        if !current.is_empty() {
            out.push(current);
        }
    }
    out
}

/// How well a name, summary and description hold the words, as whole words; `None` below half.
fn score(words: &[String], name: &str, summary: &str, description: &str) -> Option<usize> {
    let texts = [
        (tokens(name), 3),
        (tokens(summary), 2),
        (tokens(description), 1),
    ];
    let mut matched = 0;
    let mut score = 0;
    for word in words {
        // An inflection still matches: `reorder` finds "reorders", "reordering".
        let holds = |text: &Vec<String>| text.iter().any(|t| t == word || stem(t) == stem(word));
        let hit = texts
            .iter()
            .filter(|(text, _)| holds(text))
            .map(|(_, weight)| weight)
            .sum::<usize>();
        if hit > 0 {
            matched += 1;
            score += hit;
        }
    }
    (matched >= words.len().div_ceil(2)).then_some(score)
}

/// Up to six entries across both catalogues whose name and docs hold most of the words.
fn free_text(catalogues: &Catalogues, words: &[&str]) -> Vec<Entry> {
    let words: Vec<String> = words
        .iter()
        .map(|w| w.to_lowercase())
        .filter(|w| !STOP_WORDS.contains(&w.as_str()))
        .collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(usize, String, Entry)> = catalogues
        .logic
        .members
        .iter()
        .filter_map(|m| {
            score(&words, &m.path, &m.summary, &m.description)
                .map(|s| (s, m.path.clone(), Entry::Logic(m.path.clone())))
        })
        .collect();
    {
        let view = &catalogues.view;
        scored.extend(view.searchable().into_iter().filter_map(
            |(entry, name, summary, description)| {
                score(&words, &name, &summary, &description).map(|s| (s, name, Entry::View(entry)))
            },
        ));
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().take(6).map(|(_, _, e)| e).collect()
}

fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut previous = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let current = row[j];
            let cost = usize::from(a[i - 1] != b[j - 1]);
            row[j] = (row[j] + 1).min(row[j - 1] + 1).min(previous + cost);
            previous = current;
        }
    }
    row[b.len()]
}

/// The alias table first, then edit distance on the last segment, as the docs check ranks them.
/// Only close names qualify: within a quarter of the query's length, or contained in it under
/// the parent the query names (`lx.device.getDeviceInfo` → `lx.device.info`).
fn nearest_logic(catalogue: &Catalogue, query: &str, count: usize) -> Vec<String> {
    let (parent, last) = match query.rsplit_once('.') {
        Some((parent, last)) => (parent, last.to_lowercase()),
        None => ("", query.to_lowercase()),
    };
    let aliased = alias(catalogue, &last).cloned().unwrap_or_default();
    let within = last.chars().count() / 4;
    let mut ranked: Vec<(isize, &str)> = catalogue
        .members
        .iter()
        .filter(|m| !aliased.contains(&m.path))
        .filter_map(|m| {
            let (candidate_parent, name) = m.path.rsplit_once('.').unwrap_or(("", m.path.as_str()));
            let name = name.to_lowercase();
            let named_parent = !parent.is_empty() && candidate_parent == parent;
            let contained = named_parent
                && name.chars().count() >= 3
                && (last.contains(&name) || name.contains(&last));
            let edits = distance(&last, &name);
            // Under another parent than the query names, only the same name qualifies.
            let limit = if parent.is_empty() || named_parent {
                within
            } else {
                0
            };
            if edits > limit && !contained {
                return None;
            }
            let same_parent = parent.is_empty() || named_parent;
            let bonus: isize = if contained { 3 } else { 0 };
            let penalty: isize = if same_parent { 0 } else { 3 };
            Some((edits as isize - bonus + penalty, m.path.as_str()))
        })
        .collect();
    ranked.sort();
    aliased
        .into_iter()
        .chain(ranked.into_iter().map(|(_, p)| p.to_string()))
        .take(count)
        .collect()
}

/// Logic's nearest members first, then View names as close.
/// The member a dotted query runs past (`lx.device.location.get` → `lx.device.location`) and
/// members within a few edits of the whole path come first; then the last segment's ranking.
fn nearest(catalogues: &Catalogues, query: &str, count: usize) -> Vec<String> {
    let members = &catalogues.logic.members;
    let mut out: Vec<String> = members
        .iter()
        .filter(|m| {
            m.kind != "namespace"
                && query
                    .strip_prefix(m.path.as_str())
                    .is_some_and(|rest| rest.starts_with('.'))
        })
        .max_by_key(|m| m.path.len())
        .map(|m| m.path.clone())
        .into_iter()
        .collect();
    if query.contains('.') {
        let within = (query.chars().count() / 10).max(1);
        let mut close: Vec<(usize, &str)> = members
            .iter()
            .map(|m| (distance(query, &m.path), m.path.as_str()))
            .filter(|(edits, _)| *edits <= within)
            .collect();
        close.sort();
        out.extend(close.into_iter().map(|(_, path)| path.to_string()));
    }
    for path in nearest_logic(&catalogues.logic, query, count) {
        if !out.contains(&path) {
            out.push(path);
        }
    }
    out.truncate(count);
    if !query.contains('.') {
        let view = &catalogues.view;
        let query = query.to_lowercase();
        let within = query.chars().count() / 4;
        let mut ranked: Vec<(usize, &str)> = view
            .names()
            .filter_map(|name| {
                let edits = distance(&query, &name.to_lowercase());
                (edits <= within).then_some((edits, name))
            })
            .collect();
        ranked.sort();
        for (_, name) in ranked {
            if out.len() >= count {
                break;
            }
            if !out.iter().any(|o| o == name) {
                out.push(name.to_string());
            }
        }
    }
    out
}

fn json_entries(catalogues: &Catalogues, hits: &Hits) -> Vec<Value> {
    let catalogue = &catalogues.logic;
    let view = &catalogues.view;
    let member_entry = |path: &str| {
        catalogue
            .members
            .iter()
            .position(|m| m.path == path)
            .map(|i| catalogue.raw_members[i].clone())
    };
    let type_entries = |catalogue: &Catalogue, types: Vec<&TypeEntry>| -> Vec<Value> {
        types
            .iter()
            .filter_map(|t| {
                catalogue
                    .types
                    .iter()
                    .position(|e| e.name == t.name)
                    .map(|i| catalogue.raw_types[i].clone())
            })
            .collect()
    };
    match hits {
        Hits::Root => {
            let mut out: Vec<Value> = catalogue
                .members
                .iter()
                .enumerate()
                .filter(|(_, m)| is_root_entry(m))
                .map(|(i, _)| catalogue.raw_members[i].clone())
                .collect();
            out.extend((0..view.elements.len()).map(|i| view.raw_entry(&ViewRef::Element(i))));
            out.extend(view.api.raw_members.iter().cloned());
            out
        }
        Hits::Member(i) => {
            let member = &catalogue.members[*i];
            let mut out = vec![catalogue.raw_members[*i].clone()];
            if member.kind == "namespace" {
                out.extend(
                    catalogue
                        .children(&member.path)
                        .iter()
                        .filter_map(|c| member_entry(&c.path)),
                );
            } else {
                out.extend(type_entries(catalogue, direct_types(catalogue, member)));
            }
            out
        }
        Hits::Type(i) => vec![catalogue.raw_types[*i].clone()],
        Hits::View(entry) => {
            let mut out = vec![view.raw_entry(entry)];
            match *entry {
                ViewRef::Member(i) => out.extend(type_entries(
                    &view.api,
                    direct_types(&view.api, &view.api.members[i]),
                )),
                ViewRef::Prop(i) => {
                    let types = prop_types(view, view.props[i].variants.iter().collect());
                    out.extend(type_entries(&view.api, types));
                }
                _ => {}
            }
            out
        }
        Hits::ElementProp(element, prop) => {
            let variants = element_variants(view, *prop, *element);
            let mut entry = view.raw_entry(&ViewRef::Prop(*prop));
            let name = &view.elements[*element].name;
            if let Some(list) = entry["variants"].as_array_mut() {
                list.retain(|v| {
                    v["elements"]
                        .as_array()
                        .is_some_and(|e| e.iter().any(|e| e == "*" || e == name.as_str()))
                });
            }
            let mut out = vec![entry];
            out.extend(type_entries(&view.api, prop_types(view, variants)));
            out
        }
        Hits::List(_, entries) => entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Logic(path) => member_entry(path),
                Entry::View(entry) => Some(view.raw_entry(entry)),
            })
            .collect(),
        Hits::Global(_) | Hits::Absent(_) | Hits::Redirect(_) | Hits::Miss(_) => Vec::new(),
    }
}

fn is_root_entry(member: &Member) -> bool {
    let depth = member.path.matches('.').count();
    (member.path.starts_with("lx.") && depth == 1)
        || (!member.path.starts_with("lx.") && depth == 0)
        || member.path == "page"
}

fn head(member: &Member) -> String {
    let name = member.path.rsplit('.').next().unwrap_or(&member.path);
    // The last overload is the general one.
    match member.signatures.last() {
        Some(signature) => {
            let params: Vec<String> = signature
                .parameters
                .iter()
                .map(|p| format!("{}{}", p.name, if p.required { "" } else { "?" }))
                .collect();
            format!("{name}({})", params.join(", "))
        }
        None => member.kind.clone(),
    }
}

/// Name, shape and summary of one list line.
type Row = (String, String, String);

fn aligned(rows: &[Row]) -> Vec<String> {
    let first = rows.iter().map(|r| r.0.len()).max().unwrap_or(0);
    let second = rows.iter().map(|r| r.1.len()).max().unwrap_or(0).min(36);
    rows.iter()
        .map(|(a, b, c)| {
            format!("  {a:first$}  {b:second$}  {c}")
                .trim_end()
                .to_string()
        })
        .collect()
}

fn render_namespace(catalogue: &Catalogue, member: &Member) -> String {
    let mut lines = header(&[catalogue], &member.path);
    if !member.summary.is_empty() {
        lines.push(member.summary.clone());
    }
    lines.push(String::new());
    let rows: Vec<_> = catalogue
        .children(&member.path)
        .into_iter()
        .map(|child| {
            let shape = if child.kind == "namespace" {
                format!("namespace ({})", catalogue.children(&child.path).len())
            } else {
                head(child)
            };
            (child.path.clone(), shape, child.summary.clone())
        })
        .collect();
    lines.extend(aligned(&rows));
    finish(lines)
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max - 1).collect();
    format!("{cut}…")
}

/// The named types a member's own signatures mention, and its inline option and result objects.
/// Ordered as they appear, the general (last) overload first.
fn direct_types<'a>(catalogue: &'a Catalogue, member: &Member) -> Vec<&'a TypeEntry> {
    let text: String = member
        .signatures
        .iter()
        .rev()
        .map(|s| s.text.as_str())
        .chain(member.value_type.as_deref())
        .collect::<Vec<_>>()
        .join(" ");
    let inline = format!("{}(", member.path);
    let mut names: Vec<&str> = Vec::new();
    for word in text.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
        if !names.contains(&word) && member.types.iter().any(|t| t == word) {
            names.push(word);
        }
    }
    names.extend(
        member
            .types
            .iter()
            .filter(|t| t.starts_with(&inline))
            .map(String::as_str),
    );
    let entries: Vec<&TypeEntry> = names
        .into_iter()
        .filter_map(|name| catalogue.type_entry(name))
        .filter(|t| !t.fields.is_empty() || t.text.is_some())
        .collect();
    // An inline result that is a named type's fields over again (`lx.network.sse()`) adds nothing.
    let fields = |t: &TypeEntry| t.fields.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
    entries
        .iter()
        .filter(|t| {
            !t.name.starts_with(&inline)
                || !entries
                    .iter()
                    .any(|named| !named.name.starts_with(&inline) && fields(named) == fields(t))
        })
        .copied()
        .collect()
}

/// What a type is to the member: `Options  DownloadOptions`, `Returns  DownloadTask`.
fn role(member: &Member, entry: &TypeEntry) -> String {
    if let Some(rest) = entry.name.strip_prefix(&member.path) {
        return match rest.strip_prefix("()") {
            Some(suffix) => format!("Returns{suffix}"),
            None => {
                let (param, suffix) = rest.split_once(')').unwrap_or((rest, ""));
                format!("Options {param}){suffix}")
            }
        };
    }
    let in_parameters = member.signatures.iter().any(|s| {
        s.parameters.iter().any(|p| {
            p.param_type
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .any(|w| w == entry.name)
        })
    });
    let kind = if member.signatures.is_empty() {
        "Type"
    } else if in_parameters {
        "Options"
    } else {
        "Returns"
    };
    format!("{kind}  {}", entry.name)
}

fn field_rows(fields: &[Field], max: usize) -> Vec<String> {
    let rows: Vec<_> = fields
        .iter()
        .take(max)
        .map(|f| {
            let mut note = f.summary.clone();
            if let Some(default) = &f.default {
                note.push_str(&format!(" Default: {default}."));
            }
            for platform in &f.tags.platform {
                note.push_str(&format!(" Platform: {platform}"));
            }
            (
                format!("{}{}", f.name, if f.required { "" } else { "?" }),
                shorten(
                    if f.required {
                        &f.field_type
                    } else {
                        f.field_type
                            .strip_suffix(" | undefined")
                            .unwrap_or(&f.field_type)
                    },
                    36,
                ),
                note,
            )
        })
        .collect();
    let mut lines = aligned(&rows);
    if fields.len() > max {
        lines.push(format!("  … {} more fields", fields.len() - max));
    }
    lines
}

fn description_body(summary: &str, description: &str) -> Vec<String> {
    let rest = description
        .strip_prefix(summary)
        .unwrap_or(description)
        .trim();
    if rest.is_empty() {
        return Vec::new();
    }
    // Rejoin wrapped prose; keep lists, code and blank lines as they are.
    let mut lines: Vec<String> = Vec::new();
    let mut fenced = false;
    for line in rest.lines() {
        let starts_block =
            line.is_empty() || line.starts_with(['-', '*', ' ', '|']) || line.starts_with("```");
        let joins = !fenced
            && !starts_block
            && lines
                .last()
                .is_some_and(|l| !l.is_empty() && !l.starts_with("```"));
        if line.starts_with("```") {
            fenced = !fenced;
        }
        match lines.last_mut() {
            Some(last) if joins => {
                last.push(' ');
                last.push_str(line);
            }
            _ => lines.push(line.to_string()),
        }
    }
    lines.truncate(12);
    lines.push(String::new());
    lines
}

fn render_member(catalogue: &Catalogue, member: &Member) -> String {
    let mut lines = header(&[catalogue], &member.path);
    lines.push(member.summary.clone());
    lines.push(String::new());
    let shown = member.signatures.len().min(4);
    for signature in &member.signatures[..shown] {
        lines.push(format!("  {}", signature.text));
        if let Some(doc) = &signature.doc {
            lines.push(format!(
                "      {}",
                doc.split_whitespace().collect::<Vec<_>>().join(" ")
            ));
        }
    }
    if member.signatures.len() > shown {
        lines.push(format!(
            "  … {} more overloads",
            member.signatures.len() - shown
        ));
    }
    if let Some(value_type) = &member.value_type {
        lines.push(format!(
            "  {}: {}",
            member.path.rsplit('.').next().unwrap_or_default(),
            value_type
        ));
    }
    lines.push(String::new());
    // The description joins the overloads' sentences; the hidden overloads' stay in it.
    let mut description = member.description.clone();
    for signature in &member.signatures[..shown] {
        if let Some(doc) = signature.doc.as_deref().filter(|d| !d.is_empty()) {
            description = description.replacen(doc, "", 1);
        }
    }
    let description = description.trim();
    let summary = if description.starts_with(member.summary.as_str()) {
        member.summary.as_str()
    } else {
        ""
    };
    lines.extend(description_body(summary, description));

    let types = direct_types(catalogue, member);
    for entry in types.iter().take(MAX_TYPES) {
        let label = role(member, entry);
        match &entry.text {
            Some(text) if entry.fields.is_empty() => {
                lines.push(format!("{label} = {}", shorten(text, 160)));
            }
            _ => {
                let summary = if entry.summary.is_empty() {
                    String::new()
                } else {
                    format!("  {}", entry.summary)
                };
                lines.push(format!("{label}{summary}"));
                lines.extend(field_rows(&entry.fields, MAX_FIELDS));
            }
        }
    }
    let shown_names: Vec<&str> = types
        .iter()
        .take(MAX_TYPES)
        .map(|t| t.name.as_str())
        .collect();
    let more: Vec<&str> = member
        .types
        .iter()
        .map(String::as_str)
        .filter(|name| !shown_names.contains(name) && !name.contains('('))
        .collect();
    if !more.is_empty() {
        lines.push(format!("Types       {}", more.join(", ")));
    }
    if !types.is_empty() || !more.is_empty() {
        lines.push(String::new());
    }

    let tags = &member.tags;
    if !tags.platform.is_empty() {
        lines.push(format!("Platforms   {}", tags.platform.join(" · ")));
    }
    if !tags.permission.is_empty() {
        lines.push(format!("Permission  {}", tags.permission.join(" · ")));
    }
    if !tags.supports.is_empty() {
        lines.push(format!(
            "Supports    lx.supports('{}')",
            tags.supports.join("') · lx.supports('")
        ));
    }
    match member.audience.as_deref() {
        Some("controlApp") => lines.push("Callers     the Control app only".to_string()),
        Some("controlAppOrSurfaceOrNativePluginPage") => lines.push(
            "Callers     the Control app, control surfaces and a plugin page that native code opened".to_string(),
        ),
        Some("controlAppOrSurface") => {
            lines.push("Callers     the Control app and control surfaces".to_string())
        }
        _ => {}
    }
    if let Some(default) = &tags.default {
        lines.push(format!("Default     {default}"));
    }
    if !tags.throws.is_empty() {
        let rejects: Vec<String> = tags
            .throws
            .iter()
            .map(|t| {
                format!("{} {}", t.code.as_deref().unwrap_or(""), t.when)
                    .trim()
                    .to_string()
            })
            .collect();
        // A synchronous call throws; only a promise rejects.
        let promised = |sig: &Signature| sig.returns.trim_start().starts_with("Promise<");
        let label = if member.signatures.iter().all(promised) {
            "Rejects"
        } else if member.signatures.iter().any(promised) {
            "Errors"
        } else {
            "Throws"
        };
        lines.push(format!("{label:<11} {}", rejects.join(" · ")));
    }
    if let Some(example) = member.examples.first() {
        lines.push("Example".to_string());
        lines.extend(example.lines().take(12).map(|l| format!("  {l}")));
    }
    if member.entry != "global" && !member.path.contains('.') {
        lines.push(format!(
            "Import      import {{ {} }} from '{}'",
            member.path, member.entry
        ));
    }
    let children = catalogue.children(&member.path);
    if !children.is_empty() {
        let names: Vec<&str> = children.iter().map(|c| c.path.as_str()).collect();
        lines.push(format!("Members     {}", names.join(", ")));
    }
    if let Some(source) = &member.source {
        lines.push(format!("Source      {}", source_path(catalogue, source)));
    }
    finish(lines)
}

fn render_global(catalogue: &Catalogue, name: &str) -> String {
    let mut lines = header(&[catalogue], name);
    lines.push("A web standard global in Logic, not an lx member.".to_string());
    lines.push(String::new());
    let declaration = &catalogue.globals[name];
    let (line, note) = declaration
        .split_once(" — ")
        .map_or((declaration.as_str(), None), |(line, note)| {
            (line, Some(note))
        });
    lines.push(format!("  {line}"));
    if let Some(note) = note {
        lines.push(format!("      {note}"));
    }
    lines.push(String::new());
    lines.push("Types       @lingxia/logic/globals".to_string());
    finish(lines)
}

/// `props`: the View props whose type names this one.
fn render_type(catalogue: &Catalogue, entry: &TypeEntry, props: &[String]) -> String {
    let mut lines = header(&[catalogue], &entry.name);
    if !entry.summary.is_empty() {
        lines.push(entry.summary.clone());
    }
    lines.push(String::new());
    lines.extend(description_body(&entry.summary, &entry.description));
    if let Some(text) = &entry.text {
        lines.push(format!("  {}", shorten(text, 600)));
        lines.push(String::new());
    }
    if !entry.fields.is_empty() {
        lines.extend(field_rows(&entry.fields, MAX_FIELDS));
        lines.push(String::new());
    }
    let users: Vec<&str> = catalogue
        .members
        .iter()
        .filter(|m| m.types.contains(&entry.name))
        .map(|m| m.path.as_str())
        .take(8)
        .collect();
    if !users.is_empty() {
        lines.push(format!("Used by     {}", users.join(", ")));
    }
    if !props.is_empty() {
        lines.push(format!("Props       {}", props.join(", ")));
    }
    if let Some(source) = &entry.source {
        lines.push(format!("Source      {}", source_path(catalogue, source)));
    }
    finish(lines)
}

/// A source line inside the catalogue's package, found from the install it came from.
fn source_path(catalogue: &Catalogue, source: &str) -> String {
    match catalogue
        .origin
        .as_deref()
        .and_then(Path::parent)
        .filter(|dir| dir.join(source).is_file())
    {
        Some(dir) => dir.join(source).display().to_string(),
        None => format!("{}/{source}", catalogue.package),
    }
}

fn finish(mut lines: Vec<String>) -> String {
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    if lines.len() > MAX_LINES {
        let cut = lines.len() - (MAX_LINES - 1);
        lines.truncate(MAX_LINES - 1);
        lines.push(format!("… {cut} more lines (--json for everything)"));
    }
    lines.join("\n") + "\n"
}

fn header(sources: &[&Catalogue], title: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let named = |c: &&Catalogue| format!("{} {}", c.package, c.version);
    let fallback: Vec<String> = sources
        .iter()
        .filter(|c| c.origin.is_none())
        .map(named)
        .collect();
    if !fallback.is_empty() {
        lines.push(format!(
            "note: no project catalogue found; showing {}",
            fallback.join(", ")
        ));
    }
    let tag = sources.iter().map(named).collect::<Vec<_>>().join(" · ");
    let width = 64usize.saturating_sub(title.len()).max(2);
    lines.push(format!("{title}{}{tag}", " ".repeat(width)));
    lines
}

/// `label  a, b, c` wrapped to about 100 columns, continuation lines under the first name.
fn wrapped(label: &str, names: &[&str]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = format!("  {label:<11} ");
    let indent = line.len();
    for (i, name) in names.iter().enumerate() {
        let item = if i + 1 < names.len() {
            format!("{name},")
        } else {
            name.to_string()
        };
        if line.len() + item.len() > 100 && line.len() > indent {
            lines.push(line.trim_end().to_string());
            line = " ".repeat(indent);
        }
        line.push_str(&item);
        line.push(' ');
    }
    lines.push(line.trim_end().to_string());
    lines
}

fn render_root(catalogues: &Catalogues) -> String {
    let catalogue = &catalogues.logic;
    let mut lines = header(&[catalogue], "Logic API");
    lines.push(
        "Query a member (lx.nav.go), a namespace (lx.network), a type, or words.".to_string(),
    );
    lines.push(String::new());
    let rows: Vec<_> = catalogue
        .members
        .iter()
        .filter(|m| is_root_entry(m))
        .map(|m| (m.path.clone(), m.kind.clone(), m.summary.clone()))
        .collect();
    lines.extend(aligned(&rows));
    {
        let view = &catalogues.view;
        lines.push(String::new());
        lines.extend(header(&[&view.api], "View API"));
        lines.push("Query an element (textarea), a prop (onReorder, textarea.maxLength), a hook (useLocal), a VIEW_* code, a style key or class (cursor), or words.".to_string());
        lines.push(String::new());
        let elements: Vec<&str> = view.elements.iter().map(|e| e.name.as_str()).collect();
        lines.extend(wrapped("Elements", &elements));
        for (label, kind) in [
            ("Hooks", "hook"),
            ("Components", "component"),
            ("Functions", "function"),
            ("Values", "property"),
        ] {
            let names: Vec<&str> = view
                .api
                .members
                .iter()
                .filter(|m| m.kind == kind && !m.path.contains('.'))
                .map(|m| m.path.as_str())
                .collect();
            if !names.is_empty() {
                lines.extend(wrapped(label, &names));
            }
        }
        lines.push(format!(
            "  {:<11} {} props, {} types, {} error codes, {} style keys, {} class families",
            "Also",
            view.props.len(),
            view.api.types.len(),
            view.errors.len(),
            view.styles.len(),
            view.utilities.len()
        ));
    }
    finish(lines)
}

fn render_list(catalogues: &Catalogues, title: &str, entries: &[Entry]) -> String {
    let logic = entries.iter().any(|e| matches!(e, Entry::Logic(_)));
    let view = &catalogues.view;
    let mut sources = Vec::new();
    if logic {
        sources.push(&catalogues.logic);
    }
    if entries.iter().any(|e| matches!(e, Entry::View(_))) {
        sources.push(&view.api);
    }
    let mut lines = header(&sources, title);
    let row = |entry: &Entry| match entry {
        Entry::Logic(path) => catalogues
            .logic
            .member(path)
            .map(|m| (m.path.clone(), head(m), m.summary.clone())),
        Entry::View(entry) => Some(view.row(entry)),
    };
    // Grouped by catalogue, the one with the best match first.
    let mut groups: Vec<(&str, Vec<Row>)> = Vec::new();
    for entry in entries {
        let label = match entry {
            Entry::Logic(_) => "Logic",
            Entry::View(_) => "View",
        };
        let Some(row) = row(entry) else { continue };
        match groups.iter_mut().find(|(l, _)| *l == label) {
            Some((_, rows)) => rows.push(row),
            None => groups.push((label, vec![row])),
        }
    }
    let all: Vec<_> = groups.iter().flat_map(|(_, rows)| rows.clone()).collect();
    let mut rendered = aligned(&all).into_iter();
    for (label, rows) in &groups {
        lines.push(if groups.len() > 1 {
            label.to_string()
        } else {
            String::new()
        });
        lines.extend(rendered.by_ref().take(rows.len()));
    }
    finish(lines)
}

fn render_view(view: &View, entry: ViewRef) -> String {
    match entry {
        ViewRef::Element(i) => render_element(view, i),
        ViewRef::Prop(i) => render_prop(view, i, None),
        ViewRef::Member(i) => {
            let mut text = render_member(&view.api, &view.api.members[i]);
            text.push_str(&also(view, &view.api.members[i].path, entry));
            text
        }
        ViewRef::Type(i) => {
            let name = &view.api.types[i].name;
            let users: Vec<String> = view
                .props
                .iter()
                .filter(|p| {
                    p.variants
                        .iter()
                        .any(|v| names_in(&v.prop_type).contains(&name.as_str()))
                })
                .map(|p| p.name.clone())
                .collect();
            render_type(&view.api, &view.api.types[i], &users)
        }
        ViewRef::Error(i) => render_error(view, i),
        ViewRef::Style(i) => render_style(view, i),
        ViewRef::Utility(i) => render_utility(view, i),
    }
}

/// Other kinds of View entry with the same name, and the query that reaches each.
fn also(view: &View, name: &str, shown: ViewRef) -> String {
    let mut others = Vec::new();
    let mut add = |entry: ViewRef, kind: &str, query: String| {
        if entry != shown {
            others.push(format!("{kind} {name} (`lingxia api {query}`)"));
        }
    };
    if let Some(i) = view.element(name) {
        add(ViewRef::Element(i), "element", name.to_string());
    }
    if let Some(i) = view.api.members.iter().position(|m| m.path == name)
        && view.element(name).is_none()
    {
        add(ViewRef::Member(i), "export", name.to_string());
    }
    if let Some(i) = view.props.iter().position(|p| p.name == name) {
        add(ViewRef::Prop(i), "prop", format!("prop {name}"));
    }
    if let Some(i) = view.styles.iter().position(|s| s.name == name) {
        add(ViewRef::Style(i), "style", format!("style {name}"));
    }
    if let Some(i) = view.utilities.iter().position(|u| u.name == name) {
        add(ViewRef::Utility(i), "classes", format!("class {name}"));
    }
    if others.is_empty() {
        String::new()
    } else {
        format!("Also        {}\n", others.join(" · "))
    }
}

/// Capitalised words of a type that name a catalogue type.
fn names_in(text: &str) -> Vec<&str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| w.starts_with(|c: char| c.is_ascii_uppercase()))
        .collect()
}

/// Where a prop applies: `every element` or `<view> <scroll>`.
fn on(view: &View, elements: &[String]) -> String {
    if elements.iter().any(|e| e == "*") {
        return "every element".to_string();
    }
    let total = view.elements.len();
    if elements.len() > total / 2 && elements.len() < total {
        let missing: Vec<String> = view
            .elements
            .iter()
            .filter(|e| !elements.contains(&e.name))
            .map(|e| format!("<{}>", e.name))
            .collect();
        return format!("all but {}", missing.join(" "));
    }
    if elements.len() == total {
        return "every element".to_string();
    }
    elements
        .iter()
        .map(|e| format!("<{e}>"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn render_element(view: &View, i: usize) -> String {
    let element = &view.elements[i];
    let mut lines = header(&[&view.api], &format!("<{}>", element.name));
    lines.push(element.summary.clone());
    lines.push(String::new());
    lines.extend(description_body("", &element.description));
    if element.props.is_empty() {
        lines.push("No props of its own.".to_string());
    } else {
        let fields: Vec<Field> = element
            .props
            .iter()
            .map(|p| Field {
                name: p.name.clone(),
                field_type: p.prop_type.clone(),
                required: p.required,
                summary: summary(&p.doc),
                default: None,
                tags: Tags::default(),
            })
            .collect();
        lines.push("Props".to_string());
        lines.extend(field_rows(&fields, usize::MAX));
    }
    lines.push(String::new());
    lines.push("Common      the props every element takes: `lingxia api Props`".to_string());
    lines.push(format!("Styles      {}", element.styles.join(" · ")));
    if element.kind == "component" {
        lines.push(format!(
            "Import      import {{ {} }} from '@lingxia/view'",
            element.name
        ));
    }
    let mut text = finish(lines);
    text.push_str(&also(view, &element.name, ViewRef::Element(i)));
    text
}

/// A prop's forms on one element (the element's own, else the one every element takes).
fn element_variants(view: &View, prop: usize, element: usize) -> Vec<&Variant> {
    let name = &view.elements[element].name;
    let variants = &view.props[prop].variants;
    let own: Vec<&Variant> = variants
        .iter()
        .filter(|v| v.elements.contains(name))
        .collect();
    if own.is_empty() {
        variants
            .iter()
            .filter(|v| v.elements.iter().any(|e| e == "*"))
            .collect()
    } else {
        own
    }
}

/// Catalogue types a prop's forms name, with fields or a text to show.
fn prop_types<'a>(view: &'a View, variants: Vec<&Variant>) -> Vec<&'a TypeEntry> {
    let mut out: Vec<&TypeEntry> = Vec::new();
    for variant in variants {
        for name in names_in(&variant.prop_type) {
            if let Some(entry) = view.api.type_entry(name)
                && (!entry.fields.is_empty() || entry.text.is_some())
                && !out.iter().any(|t| t.name == entry.name)
            {
                out.push(entry);
            }
        }
    }
    out
}

fn render_prop(view: &View, i: usize, element: Option<usize>) -> String {
    let prop = &view.props[i];
    let variants: Vec<&Variant> = match element {
        Some(e) => element_variants(view, i, e),
        None => prop.variants.iter().collect(),
    };
    let title = match element {
        Some(e) => format!("<{}> {}", view.elements[e].name, prop.name),
        None => prop.name.clone(),
    };
    let mut lines = header(&[&view.api], &title);
    let declaration = |v: &Variant| {
        format!(
            "  {}{}: {}",
            prop.name,
            if v.required { "" } else { "?" },
            v.prop_type
        )
    };
    if let [variant] = variants.as_slice() {
        let first = summary(&variant.doc);
        lines.push(first.clone());
        lines.push(String::new());
        lines.push(declaration(variant));
        if element.is_none() {
            lines.push(format!("On          {}", on(view, &variant.elements)));
        }
        lines.push(String::new());
        lines.extend(description_body(&first, &variant.doc));
    } else {
        lines.push(format!("{} forms, by element.", variants.len()));
        lines.push(String::new());
        for variant in &variants {
            lines.push(declaration(variant));
            lines.push(format!("      on {}", on(view, &variant.elements)));
            if !variant.doc.is_empty() {
                lines.push(format!(
                    "      {}",
                    variant.doc.split_whitespace().collect::<Vec<_>>().join(" ")
                ));
            }
        }
        lines.push(String::new());
    }
    for entry in prop_types(view, variants.clone())
        .into_iter()
        .take(MAX_TYPES)
    {
        let handler = variants
            .iter()
            .any(|v| v.prop_type.starts_with(&format!("(event: {}", entry.name)));
        let label = format!("{}  {}", if handler { "Event" } else { "Type" }, entry.name);
        match &entry.text {
            Some(text) if entry.fields.is_empty() => {
                lines.push(format!("{label} = {}", shorten(text, 160)));
            }
            _ => {
                let note = if entry.summary.is_empty() {
                    String::new()
                } else {
                    format!("  {}", entry.summary)
                };
                lines.push(format!("{label}{note}"));
                lines.extend(field_rows(&entry.fields, MAX_FIELDS));
            }
        }
    }
    let mut text = finish(lines);
    if element.is_none() {
        text.push_str(&also(view, &prop.name, ViewRef::Prop(i)));
    }
    text
}

fn render_error(view: &View, i: usize) -> String {
    let error = &view.errors[i];
    let mut lines = header(&[&view.api], &error.name);
    lines.push(format!(
        "A View {}, raised at {}.",
        error.severity,
        error.stages.join(", ")
    ));
    lines.push(String::new());
    lines.push(format!("When        {}", error.when));
    lines.push(format!("Fix         {}", error.fix));
    finish(lines)
}

fn render_style(view: &View, i: usize) -> String {
    let style = &view.styles[i];
    let mut lines = header(&[&view.api], &style.name);
    let first = summary(&style.doc);
    lines.push(first.clone());
    lines.push(String::new());
    lines.push(format!(
        "  style={{{{ {}: {} }}}}",
        style.name, style.style_type
    ));
    lines.push(String::new());
    lines.extend(description_body(&first, &style.doc));
    if !style.css.is_empty() {
        lines.push(format!("CSS         {}", style.css.join(", ")));
    }
    lines.push(format!("On          {}", on(view, &style.elements)));
    if style.paint {
        lines.push("Paint       focus:, active: and hover: may change it".to_string());
    }
    for (n, family) in style.classes.iter().enumerate() {
        let Some(utility) = view.utilities.iter().find(|u| &u.name == family) else {
            continue;
        };
        let label = if n == 0 { "Classes" } else { "" };
        lines.push(format!("{label:<11} {}", class_sample(utility)));
    }
    let mut text = finish(lines);
    text.push_str(&also(view, &style.name, ViewRef::Style(i)));
    text
}

fn class_sample(utility: &Utility) -> String {
    let more = if utility.count > utility.classes.len() {
        format!(", … ({})", utility.count)
    } else {
        String::new()
    };
    format!("{}{more}", utility.classes.join(", "))
}

fn render_utility(view: &View, i: usize) -> String {
    let utility = &view.utilities[i];
    let mut lines = header(&[&view.api], &format!("{} classes", utility.name));
    match &utility.section {
        Some(section) => {
            lines.push(format!("A Tailwind class family: {section}."));
            lines.push(String::new());
            lines.push(format!("Classes     {}", class_sample(utility)));
            lines.push(format!("Sets        {}", utility.keys.join(", ")));
            if let Some(refused) = &utility.refused {
                lines.push(format!("Refused     {refused}"));
            }
        }
        None => {
            lines.push("A Tailwind class family the View does not support.".to_string());
            lines.push(String::new());
            if let Some(refused) = &utility.refused {
                lines.push(format!("Refused     {refused}"));
            }
        }
    }
    let mut text = finish(lines);
    text.push_str(&also(view, &utility.name, ViewRef::Utility(i)));
    text
}

/// Load the catalogues `lingxia api` answers from: the project's installs, else this CLI's copies.
pub fn load(start: &Path) -> Result<Catalogues> {
    Ok(Catalogues {
        logic: load_logic(start)?,
        view: load_view(start),
        parts: super::ui::part_names(start),
    })
}

fn load_view(start: &Path) -> View {
    let embedded = View::embedded();
    let Some(package) = project_view(start) else {
        return embedded;
    };
    let file = package.join("api.json");
    let parsed = std::fs::read_to_string(&file)
        .map_err(anyhow::Error::from)
        .and_then(|text| View::parse(&text, Some(file.clone())));
    match parsed {
        Ok(project) => {
            if project.api.version != embedded.api.version {
                eprintln!(
                    "note: the project has @lingxia/view {}; this CLI carries {}. Showing the project's.",
                    project.api.version, embedded.api.version
                );
            }
            project
        }
        Err(err) => {
            eprintln!(
                "note: {} unreadable ({err:#}); showing this CLI's copy",
                file.display()
            );
            embedded
        }
    }
}

fn load_logic(start: &Path) -> Result<Catalogue> {
    let embedded = Catalogue::embedded();
    let Some(file) = project_catalogue(start) else {
        return Ok(embedded);
    };
    let text =
        std::fs::read_to_string(&file).with_context(|| format!("read {}", file.display()))?;
    match Catalogue::parse(&text, Some(file.clone())) {
        Ok(project) => {
            if project.version != embedded.version {
                eprintln!(
                    "note: the project has @lingxia/logic {}; this CLI carries {}. Showing the project's.",
                    project.version, embedded.version
                );
            }
            Ok(project)
        }
        Err(err) => {
            eprintln!(
                "note: {} unreadable ({err:#}); showing this CLI's copy",
                file.display()
            );
            Ok(embedded)
        }
    }
}

pub fn execute(query: &[String], json: bool) -> Result<()> {
    let catalogues = load(&std::env::current_dir()?)?;
    match answer(&catalogues, &query.join(" "), json) {
        Outcome::Found(text) => {
            print!("{text}");
            if json {
                println!();
            }
            Ok(())
        }
        Outcome::Miss(text) => {
            if json {
                println!("{text}");
            } else {
                eprintln!("{text}");
            }
            Err(crate::cli::SilentExit(1).into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(query: &str) -> String {
        match answer(&Catalogues::embedded(), query, false) {
            Outcome::Found(text) => text,
            Outcome::Miss(text) => panic!("{query}: {text}"),
        }
    }

    fn missed(query: &str) -> String {
        match answer(&Catalogues::embedded(), query, false) {
            Outcome::Miss(text) => text,
            Outcome::Found(text) => panic!("{query} found:\n{text}"),
        }
    }

    #[test]
    fn a_member_path_prints_its_signature_and_option_type() {
        let text = found("lx.network.download");
        assert!(text.contains("download(url: string"), "{text}");
        assert!(text.contains("Options  DownloadOptions"), "{text}");
        assert!(text.contains("Returns  DownloadTask"), "{text}");
        assert!(
            found("lx.pick.directory").contains("Returns"),
            "inline result object labelled"
        );
        assert!(!text.contains("no platform notes"), "{text}");
        let lines = text.lines().count();
        assert!((10..=60).contains(&lines), "{lines} lines:\n{text}");
    }

    #[test]
    fn only_the_language_preference_lists_native_plugin_pages() {
        for method in ["get", "set", "watch"] {
            let text = found(&format!("lx.control.preferences.language.{method}"));
            assert!(
                text.contains("Callers     the Control app, control surfaces and a plugin page"),
                "{text}"
            );
        }
        assert!(!found("lx.control.preferences.appearance.set").contains("plugin"));
    }

    #[test]
    fn a_namespace_lists_its_members_one_line_each() {
        let text = found("lx.network");
        assert!(text.contains("lx.network.download"), "{text}");
        assert!(text.contains("lx.network.upload"), "{text}");
        assert_eq!(text, found("network"));
    }

    #[test]
    fn a_bare_name_resolves_to_its_member() {
        let catalogue = Catalogue::embedded();
        let entry = &catalogue.member("definePage").unwrap().entry;
        let import = format!("Import      import {{ definePage }} from '{entry}'");
        assert!(found("definePage").contains(&import));
        assert!(found("download").starts_with(&found("lx.network.download")));
    }

    #[test]
    fn a_type_name_prints_its_fields_and_users() {
        let text = found("DownloadsDownloadOptions");
        assert!(text.contains("Used by     lx.network.download"), "{text}");
    }

    #[test]
    fn words_rank_members_by_their_docs() {
        let text = found("pick a file");
        assert!(text.contains("lx.pick.file"), "{text}");
        assert!(text.lines().count() <= 12, "{text}");
    }

    #[test]
    fn a_miss_names_the_nearest_members_and_known_aliases() {
        assert!(missed("showModal").contains("Nearest: lx.ui.confirm, lx.ui.alert"));
        assert!(missed("lx.ui.showModal").contains("lx.ui.confirm"));
        assert!(missed("lx.device.getDeviceInfo").contains("lx.device.info"));
        assert_eq!(
            missed("qqqqzzzz"),
            "\"qqqqzzzz\" is not in the Logic or View API. `lingxia api` lists what is."
        );
    }

    #[test]
    fn a_near_typo_still_names_the_member() {
        assert_eq!(
            missed("lx.ui.tost"),
            "\"lx.ui.tost\" is not in the Logic or View API. Nearest: lx.ui.toast"
        );
        assert!(missed("lx.ui.download").contains("Nearest: lx.network.download"));
    }

    #[test]
    fn a_far_name_offers_no_nearest() {
        let text = missed("frobnicateWidget");
        assert!(!text.contains("Nearest"), "{text}");
    }

    #[test]
    fn words_match_whole_words_only() {
        // "ddress" sits inside "address"; it is not a word of the docs.
        let text = missed("ddress");
        assert!(
            text.starts_with("\"ddress\" is not in the Logic or View API."),
            "{text}"
        );
        assert!(!text.contains("best matches"), "{text}");
        assert_eq!(
            tokens("lx.clipboard.readText"),
            ["lx", "clipboard", "read", "text"]
        );
    }

    #[test]
    fn a_web_global_says_where_it_comes_from() {
        let text = found("fetch");
        assert!(text.contains("web standard global in Logic"), "{text}");
        assert!(text.contains("fetch(url: RequestInfo | URL"), "{text}");
        assert!(text.contains("@lingxia/logic/globals"), "{text}");
        assert!(!text.contains("lx.audio"), "{text}");
        assert!(found("URL").contains("new URL(url: string"));
    }

    #[test]
    fn an_absent_name_says_what_to_use() {
        assert_eq!(
            missed("process"),
            "\"process\" is not in the Logic API. Logic has no Node globals."
        );
        assert!(found("WebSocket").contains("lx.network.webSocket"));
        assert!(missed("localStorage").contains("`lx.storage`"));
        assert!(Catalogue::embedded().member("lx.storage").is_some());
    }

    #[test]
    fn json_gives_a_structured_entry_for_a_name_elsewhere() {
        let Outcome::Found(text) = answer(&Catalogues::embedded(), "fetch", true) else {
            panic!("a global is a hit");
        };
        let entries: Vec<Value> = serde_json::from_str(&text).unwrap();
        // The View's own fetch, then Logic's web global.
        assert!(
            entries.iter().any(|entry| entry["kind"] == "global"),
            "{text}"
        );
        let Outcome::Found(text) = answer(&Catalogues::embedded(), "useLocal", true) else {
            panic!("a View hook is a hit");
        };
        let entries: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert_eq!(entries[0]["kind"], "hook");
        assert!(entries.iter().any(|e| e["name"] == "Local"), "{text}");
    }

    #[test]
    fn each_overload_shows_its_own_sentence() {
        let text = found("lx.ui.toast");
        let lines: Vec<&str> = text.lines().collect();
        let at = lines
            .iter()
            .position(|l| l.trim_start().starts_with("toast("))
            .unwrap();
        assert!(
            lines[at + 1].starts_with("      Show a short message"),
            "{text}"
        );
    }

    #[test]
    fn no_query_lists_the_namespaces() {
        let text = found("");
        assert!(text.contains("lx.network "), "{text}");
        assert!(text.contains("definePage "), "{text}");
        assert!(!text.contains("lx.network.download"), "{text}");
    }

    #[test]
    fn json_returns_catalogue_entries_and_an_empty_array_on_a_miss() {
        let Outcome::Found(text) = answer(&Catalogues::embedded(), "lx.network.download", true)
        else {
            panic!("expected a hit");
        };
        let entries: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert_eq!(entries[0]["path"], "lx.network.download");
        assert!(
            entries
                .iter()
                .any(|e| e["name"] == "DownloadsDownloadOptions")
        );
        let Outcome::Miss(text) = answer(&Catalogues::embedded(), "showModal", true) else {
            panic!("a miss");
        };
        let entries: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert_eq!(entries[0]["kind"], "miss");
        assert_eq!(entries[0]["nearest"][0], "lx.ui.confirm");
    }

    #[test]
    fn the_project_install_wins_over_the_embedded_copy() {
        let dir = tempfile::tempdir().unwrap();
        let package = dir.path().join("lxapp/node_modules/@lingxia/logic");
        std::fs::create_dir_all(&package).unwrap();
        let mut value: Value = serde_json::from_str(EMBEDDED).unwrap();
        value["version"] = Value::from("9.9.9");
        std::fs::write(package.join("api.json"), value.to_string()).unwrap();
        let nested = dir.path().join("lxapp/pages/home");
        std::fs::create_dir_all(&nested).unwrap();
        let catalogues = load(&nested).unwrap();
        assert_eq!(catalogues.logic.version, "9.9.9");
        assert!(found_in(&catalogues, "lx.nav.go").contains("@lingxia/logic 9.9.9"));
        assert!(!found_in(&catalogues, "lx.nav.go").contains("note:"));
    }

    #[test]
    fn a_project_with_only_lingxia_logic_finds_its_catalogue() {
        let dir = tempfile::tempdir().unwrap();
        let package = dir.path().join("node_modules/@lingxia/logic");
        std::fs::create_dir_all(&package).unwrap();
        let mut value: Value = serde_json::from_str(EMBEDDED).unwrap();
        value["version"] = Value::from("8.8.8");
        std::fs::write(package.join("api.json"), value.to_string()).unwrap();
        let catalogues = load(&dir.path().join("pages")).unwrap();
        assert_eq!(catalogues.logic.version, "8.8.8");
        assert!(found_in(&catalogues, "definePage").contains("from '@lingxia/logic'"));
    }

    #[test]
    fn an_element_lists_its_props_and_binding() {
        let text = found("textarea");
        assert!(text.contains("<textarea>"), "{text}");
        assert!(text.contains("maxLength?"), "{text}");
        assert!(text.contains("Binding: `bind={local}`"), "{text}");
        assert_eq!(found("<List>"), found("list"));
        assert!(found("List").contains("Import      import { List } from '@lingxia/view'"));
    }

    #[test]
    fn a_prop_shows_where_it_applies_and_its_event() {
        let text = found("onReorder");
        assert!(
            text.contains("onReorder?: (event: ReorderEvent) => void"),
            "{text}"
        );
        assert!(
            text.contains("On          <view> <scroll> <List>"),
            "{text}"
        );
        assert!(text.contains("Event  ReorderEvent"), "{text}");
        assert!(text.contains("timeStamp"), "inherited fields: {text}");
        let one = found("textarea.maxLength");
        assert!(
            one.starts_with("<textarea> maxLength") || one.contains("\n<textarea> maxLength"),
            "{one}"
        );
        assert_eq!(one, found("textarea maxLength"));
        assert!(
            found("input id").contains("<input> id"),
            "a prop every element takes"
        );
    }

    #[test]
    fn a_hook_prints_its_signature_result_and_import() {
        let text = found("useLocal");
        assert!(text.contains("useLocal<T>(initial: T"), "{text}");
        assert!(text.contains("Local"), "{text}");
        assert!(
            text.contains("Import      import { useLocal } from '@lingxia/view'"),
            "{text}"
        );
        assert!(found("useTimer").contains("after"), "the handle's members");
    }

    #[test]
    fn an_error_code_says_when_and_how_to_fix() {
        let text = found("VIEW_PROP");
        assert!(
            text.contains("When        An element received a prop"),
            "{text}"
        );
        assert!(text.contains("Fix "), "{text}");
        assert_eq!(text, found("view_prop"));
    }

    #[test]
    fn a_style_key_names_its_classes_and_the_family_it_shares_a_name_with() {
        let text = found("cursor");
        assert!(text.contains("Classes     cursor-auto"), "{text}");
        assert!(text.contains("`lingxia api class cursor`"), "{text}");
        assert!(found("class cursor").contains("cursor classes"));
        assert_eq!(found("rounded-lg"), found("rounded"));
    }

    #[test]
    fn words_search_both_catalogues_and_label_them() {
        let text = found("list reorder");
        assert!(text.contains("onReorder"), "{text}");
        let text = found("clipboard text");
        assert!(
            text.lines().any(|l| l == "View") && text.lines().any(|l| l == "Logic"),
            "{text}"
        );
    }

    #[test]
    fn no_query_lists_logic_and_view() {
        let text = found("");
        assert!(text.contains("View API"), "{text}");
        assert!(text.contains("useLocal"), "{text}");
        assert!(text.contains("textarea"), "{text}");
    }

    #[test]
    fn an_unreadable_view_catalogue_shows_this_clis_copy() {
        let dir = tempfile::tempdir().unwrap();
        let package = dir.path().join("node_modules/@lingxia/view");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join("package.json"), r#"{"version":"0.31.0"}"#).unwrap();
        let catalogues = load(dir.path()).unwrap();
        assert!(catalogues.view.api.origin.is_none());
        let text = found_in(&catalogues, "useLocal");
        assert!(
            text.contains("note: no project catalogue found; showing @lingxia/view"),
            "{text}"
        );
        // A catalogue newer than this CLI reads falls back the same way.
        std::fs::write(package.join("api.json"), r#"{"schema":99}"#).unwrap();
        assert!(load(dir.path()).unwrap().view.api.origin.is_none());
    }

    #[test]
    fn the_project_view_catalogue_wins() {
        let dir = tempfile::tempdir().unwrap();
        let package = dir.path().join("node_modules/@lingxia/view");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join("package.json"), "{}").unwrap();
        let mut value: Value = serde_json::from_str(EMBEDDED_VIEW).unwrap();
        value["version"] = Value::from("9.9.9");
        std::fs::write(package.join("api.json"), value.to_string()).unwrap();
        let text = found_in(&load(dir.path()).unwrap(), "textarea");
        assert!(text.contains("@lingxia/view 9.9.9"), "{text}");
    }

    #[test]
    fn json_gives_view_entries() {
        let Outcome::Found(text) = answer(&Catalogues::embedded(), "textarea maxLength", true)
        else {
            panic!("a hit");
        };
        let entries: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert_eq!(entries[0]["kind"], "prop");
        assert_eq!(entries[0]["variants"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn a_bound_control_lists_its_value_props() {
        let text = found("slider");
        for prop in [
            "bind?",
            "value?",
            "defaultValue?",
            "onChange?",
            "values?",
            "thumbLabels?",
        ] {
            assert!(text.contains(prop), "{prop}: {text}");
        }
        assert!(found("slider.values").contains("readonly [number, number]"));
        assert!(found("input.bind").contains("Local<string>"));
        assert!(
            found("input onChange").contains("(value: string, event: TextChangeEvent) => void")
        );
        let text = missed("checkbox.checked");
        assert!(
            text.contains("Nearest: checkbox.bind, checkbox.value"),
            "{text}"
        );
    }

    #[test]
    fn names_match_in_any_case_and_paths_suggest_the_member_they_run_past() {
        assert!(found("SSE").contains("sse(url"));
        assert!(found("uselocal").contains("useLocal<T>("));
        let text = missed("lx.device.location.get");
        assert!(text.contains("Nearest: lx.device.location"), "{text}");
    }

    #[test]
    fn a_developers_word_answers_with_the_api_name() {
        let text = found("http request");
        assert!(text.starts_with("\"http request\" → fetch"), "{text}");
        assert!(text.contains("fetch(url"), "{text}");
        assert!(found("reorders").contains("onReorder?: (event: ReorderEvent)"));
        assert!(found("dark mode").contains("lx.app.appearance"));
        for (word, targets) in WORDS {
            for target in *targets {
                let hit = resolve(&Catalogues::embedded(), target);
                assert!(
                    !matches!(hit, Hits::Miss(_) | Hits::List(..)),
                    "{word} → {target}"
                );
            }
        }
    }

    #[test]
    fn an_inline_result_repeating_a_named_type_shows_once() {
        let text = found("lx.network.sse");
        let returns = text.lines().filter(|l| l.starts_with("Returns")).count();
        assert_eq!(returns, 1, "{text}");
    }

    #[test]
    fn a_ui_part_is_named_on_a_miss_and_beside_an_element() {
        let catalogues = Catalogues {
            parts: vec![
                ("Card".into(), "@liulidesign/core".into()),
                ("Button".into(), "@liulidesign/core".into()),
            ],
            ..Catalogues::embedded()
        };
        let Outcome::Miss(text) = answer(&catalogues, "Card", false) else {
            panic!("Card is no API name");
        };
        assert!(
            text.contains("a UI part in @liulidesign/core: `lingxia ui info Card`"),
            "{text}"
        );
        let text = found_in(&catalogues, "Button");
        assert!(text.contains("<button>"), "{text}");
        assert!(
            text.contains("Also        UI part Button in @liulidesign/core"),
            "{text}"
        );
    }

    fn found_in(catalogues: &Catalogues, query: &str) -> String {
        match answer(catalogues, query, false) {
            Outcome::Found(text) => text,
            Outcome::Miss(text) => panic!("{text}"),
        }
    }
}
