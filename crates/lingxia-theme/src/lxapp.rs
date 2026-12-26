//! What an lxapp may not take from a host's theme: the roles the product draws around its pages.

use std::fmt;

use crate::{Colors, Pack, Problem, ProblemKind, Role};

/// What keeps `pack`, as its author wrote it, from being an lxapp's own theme.
pub fn check_lxapp(pack: &Pack) -> Vec<Problem> {
    let set = &pack.appearance;
    let looks: [(&'static str, Option<&Colors>); 4] = [
        ("light", Some(&set.light)),
        ("dark", Some(&set.dark)),
        ("high-contrast-light", set.high_contrast_light.as_ref()),
        ("high-contrast-dark", set.high_contrast_dark.as_ref()),
    ];
    looks
        .into_iter()
        .flat_map(|(look, colors)| {
            let names = colors.into_iter().flat_map(|colors| colors.keys());
            names
                .filter(|name| is_host_only(name))
                .map(move |name| Problem {
                    kind: ProblemKind::Flaw,
                    appearance: look,
                    places: vec![format!("{look}.{name}")],
                    message: format!(
                        "{name} belongs to the host's theme; leave the page's background out, and use surface for what lies on it"
                    ),
                })
        })
        .collect()
}

/// `pack` without the roles only a host's theme sets.
pub fn without_host_roles(mut pack: Pack) -> Pack {
    let set = &mut pack.appearance;
    for colors in [
        Some(&mut set.light),
        Some(&mut set.dark),
        set.high_contrast_light.as_mut(),
        set.high_contrast_dark.as_mut(),
    ]
    .into_iter()
    .flatten()
    {
        colors.retain(|name, _| !is_host_only(name));
    }
    pack
}

/// The theme an installed lxapp carries, [`without_host_roles`]: no build of ours ships one with
/// them, and left in they would be checked and move its accent. Text that is not a pack is
/// returned as it is, for its reader to refuse.
pub fn lxapp_pack(text: String) -> String {
    if !host_roles().any(|role| text.contains(role.name())) {
        return text;
    }
    serde_json::from_str(&text)
        .map(without_host_roles)
        .and_then(|pack| serde_json::to_string(&pack))
        .unwrap_or(text)
}

fn host_roles() -> impl Iterator<Item = Role> {
    Role::ALL.into_iter().filter(|role| role.host_only())
}

fn is_host_only(name: &str) -> bool {
    Role::from_name(name).is_some_and(Role::host_only)
}

/// Where a WebView page's source names a role only a host's theme sets. A View page's compiler
/// refuses one by the color grammar; a browser would paint nothing and say nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostRoleUse {
    /// The byte offset in the source.
    pub offset: usize,
    prefix: String,
    role: Role,
}

impl fmt::Display for HostRoleUse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (prefix, role) = (&self.prefix, self.role.name());
        write!(
            f,
            "{prefix}{role} paints nothing: {role} belongs to the host's theme; paint the page's floor with {prefix}canvas and what lies on it with {prefix}surface"
        )
    }
}

/// Tailwind utilities that take a color. The gradient stops are left out: `to-shell` is as likely
/// a message's name.
const COLOR_UTILITIES: [&str; 12] = [
    "accent",
    "bg",
    "border",
    "caret",
    "decoration",
    "divide",
    "fill",
    "outline",
    "ring",
    "shadow",
    "stroke",
    "text",
];

/// The first host role `source` names as a variable (`--lx-<role>`) or, with `classes`, as a
/// color utility.
pub fn host_role_use(source: &str, classes: bool) -> Option<HostRoleUse> {
    let quoted = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`');
    host_roles()
        .flat_map(|role| {
            source
                .match_indices(role.name())
                .map(move |(at, _)| (at, role))
        })
        .filter_map(|(at, role)| {
            let (before, after) = (
                &source[..at],
                source[at + role.name().len()..].chars().next(),
            );
            if after.is_some_and(|c| c.is_alphanumeric() || matches!(c, '-' | '_')) {
                return None;
            }
            let start = before
                .rfind(|c: char| !(c.is_ascii_lowercase() || c == '-'))
                .map_or(0, |at| {
                    at + before[at..].chars().next().map_or(0, char::len_utf8)
                });
            let prefix = &before[start..];
            let utility = classes
                && before[..start]
                    .chars()
                    .next_back()
                    .is_none_or(|c| quoted(c) || matches!(c, ':' | '!'))
                && after.is_none_or(|c| quoted(c) || c == '/')
                && prefix.strip_suffix('-').is_some_and(|name| {
                    let side = name
                        .strip_prefix("border-")
                        .is_some_and(|side| side.len() == 1);
                    side || COLOR_UTILITIES.contains(&name)
                });
            (prefix == "--lx-" || utility).then(|| HostRoleUse {
                offset: start,
                prefix: prefix.to_owned(),
                role,
            })
        })
        .min_by_key(|found| found.offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST_THEME: &str = r##"{"name":"brand","version":1,"accent":{"seed":"#0f9d58","derive":true},"appearance":{
        "light":{"canvas":"#fbf7f0","shell":"#20242c"},"high-contrast-dark":{"shell":"#ffffff"}}}"##;

    #[test]
    fn an_lxapps_theme_with_the_hosts_role_is_refused_in_each_look_that_writes_it() {
        let pack: Pack = serde_json::from_str(HOST_THEME).unwrap();
        let problems: Vec<String> = check_lxapp(&pack).iter().map(ToString::to_string).collect();
        assert_eq!(
            problems,
            [
                "light: shell belongs to the host's theme; leave the page's background out, and use surface for what lies on it",
                "high-contrast-dark: shell belongs to the host's theme; leave the page's background out, and use surface for what lies on it",
            ]
        );
        assert_eq!(check_lxapp(&crate::default_pack()), vec![]);
    }

    #[test]
    fn an_installed_lxapps_theme_with_the_hosts_role_renders_as_if_it_had_none() {
        // The dark shell fails every pair, which would cost the lxapp its whole theme.
        let text = lxapp_pack(HOST_THEME.to_owned());
        let without = without_host_roles(serde_json::from_str(HOST_THEME).unwrap());
        assert_eq!(serde_json::from_str::<Pack>(&text).unwrap(), without);
        assert_eq!(check_lxapp(&without), vec![]);
        assert_eq!(crate::check(&crate::complete(without)), vec![]);

        // Anything else is passed on byte for byte.
        for text in [r#"{ "name": "plain", "version": 1 }"#, "{ shell"] {
            assert_eq!(lxapp_pack(text.to_owned()), text);
        }
    }

    #[test]
    fn a_webview_page_that_names_the_hosts_role_is_told_where_and_what_instead() {
        let found = |source: &str, classes| {
            host_role_use(source, classes).map(|found| (found.offset, found.to_string()))
        };
        let css = "main { background: var(--lx-shell); }";
        assert_eq!(
            found(css, false),
            Some((
                css.find("--lx-shell").unwrap(),
                "--lx-shell paints nothing: shell belongs to the host's theme; paint the page's floor with --lx-canvas and what lies on it with --lx-surface".to_owned()
            ))
        );
        let jsx = r#"<main className="p-4 dark:bg-shell/40">"#;
        let (at, message) = found(jsx, true).unwrap();
        assert_eq!(at, jsx.find("bg-shell").unwrap());
        assert!(message.starts_with("bg-shell paints nothing"), "{message}");
        assert!(message.contains("bg-canvas"), "{message}");
        assert!(found("`border-b-shell`", true).is_some());

        // Without the role classes a page's `bg-shell` is its own, and so are these names.
        assert_eq!(found(jsx, false), None);
        for own in [
            "--lx-shell-width",
            "import './app-shell'",
            "postMessage('to-shell')",
            "<div id=\"shell\">",
            "'text-shell-title'",
            "nutshell",
        ] {
            assert_eq!(found(own, true), None, "{own}");
        }
    }
}
