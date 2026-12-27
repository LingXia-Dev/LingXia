//! Which place in a theme file decides a color, so a problem can be traced to the file to edit.

use crate::generated::Role;
use crate::{AppColor, Appearance, ColorUse, Colors, Pack, Rgba};

/// The place that decides `role` in `look`, as [`crate::Problem::places`] writes them: where the
/// pack sets it, or for a derived one the place of the color it starts from.
pub(crate) fn of_role(pack: &Pack, look: &str, role: Role) -> String {
    use Role::*;
    let name = role.name();
    if let Some(look) = [look, base_look(look)]
        .into_iter()
        .find(|look| colors(pack, look).is_some_and(|colors| colors.contains_key(name)))
    {
        return format!("{look}.{name}");
    }
    let from = match role {
        Accent => return "accent.seed".to_owned(),
        // These start from the seed itself; without `derive` a written accent is the seed.
        AccentSoft | OnAccentSoft | Hue1 | Hue1Soft | Chart1 => {
            if pack.accent.is_some_and(|accent| accent.derive) {
                return "accent.seed".to_owned();
            }
            Accent
        }
        OnAccent | Focus | AccentSolid => Accent,
        OnAccentSolid | AccentSolidHover | AccentSolidPressed | Knob => AccentSolid,
        Selection => AccentSoft,
        OnDanger | DangerMark | DangerSolid | DangerOnRaised | DangerOnOverlay => Danger,
        OnDangerSolid | DangerSolidHover | DangerSolidPressed => DangerSolid,
        OnSuccess | SuccessMark => Success,
        OnWarning | WarningMark => Warning,
        OnInfo | InfoMark => Info,
        LineOnRaised | LineOnOverlay => Line,
        LineStrongOnRaised | LineStrongOnOverlay => LineStrong,
        SurfaceOverlay => SurfaceRaised,
        Hue8 => TextMuted,
        Shell | NeutralSoft | Scrim | Media | MediaCanvas => Canvas,
        Chart1Text => Chart1,
        // Authored: a pack without one does not resolve.
        Canvas | Surface | SurfaceRaised | SurfaceSunken | Line | LineStrong | Text | TextMuted
        | TextFaint | Danger | Success | Warning | Shadow | OnMedia => {
            return format!("{look}.{name}");
        }
        // Soft fills and the other categorical colors are fitted to the surface.
        _ => Surface,
    };
    of_role(pack, look, from)
}

/// The places of an app color's value and, for a fill, of the `label` on it.
pub(crate) fn of_app_color(
    pack: &Pack,
    look: &str,
    name: &str,
    color: &AppColor,
    label: Option<(Rgba, Rgba)>,
) -> Vec<String> {
    let own = match look {
        "high-contrast-light" => color.high_contrast_light.is_some(),
        "high-contrast-dark" => color.high_contrast_dark.is_some(),
        _ => true,
    };
    let look_of_value = if own { look } else { base_look(look) };
    let mut places = vec![format!("colors.{name}.{look_of_value}")];
    if color.usage == ColorUse::Fill
        && let Some((label, text)) = label
    {
        let written = if base_look(look) == "light" {
            color.label(Appearance::Light)
        } else {
            color.label(Appearance::Dark)
        };
        places.push(if written.is_some() {
            format!("colors.{name}.on-color")
        } else if label == text {
            of_role(pack, look, Role::Text)
        } else {
            of_role(pack, look, Role::OnAccent)
        });
    }
    places
}

fn base_look(look: &str) -> &str {
    look.strip_prefix("high-contrast-").unwrap_or(look)
}

fn colors<'a>(pack: &'a Pack, look: &str) -> Option<&'a Colors> {
    let set = &pack.appearance;
    match look {
        "light" => Some(&set.light),
        "dark" => Some(&set.dark),
        "high-contrast-light" => set.high_contrast_light.as_ref(),
        _ => set.high_contrast_dark.as_ref(),
    }
}
