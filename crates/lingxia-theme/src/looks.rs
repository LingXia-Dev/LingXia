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
    light: Look,
    dark: Look,
    high_contrast_light: Look,
    high_contrast_dark: Look,
}

impl ThemeLooks {
    fn resolve(pack: &Pack) -> Option<Self> {
        let look = |appearance, high_contrast| {
            let prefs = Prefs {
                appearance,
                high_contrast,
                ..Prefs::default()
            };
            crate::resolve(pack, &prefs).ok().map(|theme| Look {
                palette: theme.palette,
                app: theme.app,
            })
        };
        Some(Self {
            light: look(Appearance::Light, false)?,
            dark: look(Appearance::Dark, false)?,
            high_contrast_light: look(Appearance::Light, true)?,
            high_contrast_dark: look(Appearance::Dark, true)?,
        })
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

/// The looks of a pack's JSON, completed and checked as `ViewHost` does, cached by its text;
/// the default pack for `None` or a pack that fails parsing or contrast checks.
pub fn looks(pack: Option<&str>) -> Arc<ThemeLooks> {
    static CACHE: Mutex<Option<HashMap<Option<String>, Arc<ThemeLooks>>>> = Mutex::new(None);
    let key = pack.map(str::to_owned);
    let mut cache = CACHE.lock().unwrap_or_else(|error| error.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    if let Some(looks) = cache.get(&key) {
        return looks.clone();
    }
    let resolved = pack.and_then(|text| match serde_json::from_str::<Pack>(text) {
        Ok(parsed) => {
            let completed = crate::complete(parsed);
            let problems = crate::check(&completed);
            if problems.is_empty() {
                ThemeLooks::resolve(&completed)
            } else {
                let list: Vec<String> = problems.iter().map(ToString::to_string).collect();
                eprintln!(
                    "VIEW_ENVIRONMENT: theme pack {}: {}; the default theme applies",
                    completed.name,
                    list.join("; ")
                );
                None
            }
        }
        Err(error) => {
            eprintln!("VIEW_ENVIRONMENT: theme pack: {error}; the default theme applies");
            None
        }
    });
    let looks = resolved
        .or_else(|| ThemeLooks::resolve(&crate::default_pack()))
        .map(Arc::new)
        .expect("the default theme resolves");
    if cache.len() >= CACHE_LIMIT {
        cache.clear();
    }
    cache.insert(key, looks.clone());
    looks
}
