//! A pack resolved for its four looks, for host chrome and WebView pages that read roles
//! without a View renderer.

use crate::{Appearance, Pack, Prefs, ROLE_COUNT, Rgba, Role};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

/// One look: the roles and the pack's app colors.
#[derive(Debug)]
struct Look {
    palette: [Rgba; ROLE_COUNT],
    app: BTreeMap<String, Rgba>,
}

/// One theme resolved for its four looks.
#[derive(Debug)]
pub struct ThemeLooks {
    pack: Pack,
    light: Look,
    dark: Look,
    high_contrast_light: Look,
    high_contrast_dark: Look,
}

impl ThemeLooks {
    pub(crate) fn resolve(pack: Pack) -> Option<Self> {
        let look = |appearance, high_contrast| {
            let prefs = Prefs {
                appearance,
                high_contrast,
                ..Prefs::default()
            };
            crate::resolve(&pack, &prefs).ok().map(|theme| Look {
                palette: theme.palette,
                app: theme.app,
            })
        };
        Some(Self {
            light: look(Appearance::Light, false)?,
            dark: look(Appearance::Dark, false)?,
            high_contrast_light: look(Appearance::Light, true)?,
            high_contrast_dark: look(Appearance::Dark, true)?,
            pack,
        })
    }

    /// Whether the pack turns glass off.
    pub fn glass_solid(&self) -> bool {
        self.pack.glass == Some(crate::GlassMode::Solid)
    }

    /// The pack they were resolved from, complete.
    pub fn pack(&self) -> &Pack {
        &self.pack
    }

    fn look(&self, dark: bool, high_contrast: bool) -> &Look {
        match (dark, high_contrast) {
            (false, false) => &self.light,
            (true, false) => &self.dark,
            (false, true) => &self.high_contrast_light,
            (true, true) => &self.high_contrast_dark,
        }
    }

    pub fn palette(&self, dark: bool, high_contrast: bool) -> &[Rgba; ROLE_COUNT] {
        &self.look(dark, high_contrast).palette
    }

    /// The pack's app colors by name, `on-<name>` included, in one look.
    pub fn app_colors(&self, dark: bool, high_contrast: bool) -> &BTreeMap<String, Rgba> {
        &self.look(dark, high_contrast).app
    }

    pub fn role(&self, role: Role, dark: bool, high_contrast: bool) -> Rgba {
        self.palette(dark, high_contrast)[role as usize]
    }
}

const CACHE_LIMIT: usize = 64;

type Cache = HashMap<Option<String>, Arc<ThemeLooks>>;

/// What `key` was resolved to before, else what `resolve` makes of it, kept when it succeeds.
fn cached(
    key: Option<&str>,
    resolve: impl FnOnce() -> Result<ThemeLooks, String>,
) -> Result<Arc<ThemeLooks>, String> {
    static CACHE: Mutex<Option<Cache>> = Mutex::new(None);
    let key = key.map(str::to_owned);
    let mut cache = CACHE.lock().unwrap_or_else(|error| error.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    if let Some(looks) = cache.get(&key) {
        return Ok(looks.clone());
    }
    let looks = Arc::new(resolve()?);
    if cache.len() >= CACHE_LIMIT {
        cache.clear();
    }
    cache.insert(key, looks.clone());
    Ok(looks)
}

fn resolved(pack: Pack) -> Result<ThemeLooks, String> {
    let pack = crate::installed(pack)?;
    let name = pack.name.clone();
    ThemeLooks::resolve(pack).ok_or_else(|| format!("theme {name} does not resolve"))
}

/// `pack` as [`crate::installed`] takes it, resolved for its four looks once however many pages
/// ask. An error when nothing can be drawn from it.
pub fn installed_looks(pack: Pack) -> Result<Arc<ThemeLooks>, String> {
    let text = serde_json::to_string(&pack).map_err(|error| format!("theme: {error}"))?;
    cached(Some(&text), || resolved(pack))
}

/// The looks of a pack's JSON as [`crate::installed`] takes it, cached by its text; the default
/// pack's for `None` or a pack nothing can be drawn from.
pub fn looks(pack: Option<&str>) -> Arc<ThemeLooks> {
    cached(pack, || {
        let made = pack.map(|text| {
            serde_json::from_str::<Pack>(text)
                .map_err(|error| format!("theme: {error}"))
                .and_then(resolved)
                .inspect_err(|error| {
                    eprintln!("VIEW_ENVIRONMENT: {error}; the default theme applies");
                })
        });
        match made {
            Some(Ok(looks)) => Ok(looks),
            _ => ThemeLooks::resolve(crate::default_pack())
                .ok_or_else(|| "the default theme does not resolve".to_owned()),
        }
    })
    .expect("the default theme resolves")
}
