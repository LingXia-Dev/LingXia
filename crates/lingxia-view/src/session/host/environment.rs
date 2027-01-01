use crate::protocol::env::{self, Environment};
use lingxia_theme::{ThemeLooks, Worn};
use serde::Deserialize;
use std::sync::Arc;

/// Environment the runtime pushes and the platform cannot measure; each kind keeps its newest revision.
#[derive(Default)]
pub(super) struct HostEnvironment {
    /// Revision, display language, and the lxapp's narrowing of it.
    language: Option<(u64, String, Option<String>)>,
    /// Revision, IANA time zone, hour cycle, and ISO first weekday (1 = Monday .. 7 = Sunday).
    region: Option<(u64, String, env::HourCycle, u8)>,
    surface: Option<(u64, SurfaceContext)>,
    /// The capsule's box over the page, or `None` under a navigation bar.
    chrome: Option<(u64, Option<Capsule>)>,
    /// The lxapp's theme in its four looks, shared by the pages that wear it, and its scales push.
    theme: Option<(u64, Arc<ThemeLooks>, serde_json::Value)>,
    /// The View's last run read a host-context key, so a surface push must rebuild it.
    ignores_host_context: bool,
    /// The View's last run did not depend on the appearance, so a theme change only repaints.
    ignores_appearance: bool,
    /// The View's last run did not depend on the viewport, so a resize lays out natively without JS.
    ignores_viewport: bool,
    /// The View's last run did not read `env.capsule`, so a capsule move needs no rebuild.
    ignores_capsule: bool,
    /// A test run's override (`view.environment`); only automation sets it.
    test: Option<TestOverride>,
    /// What the device a dev host simulates shows, in place of this computer.
    #[cfg(feature = "dev")]
    simulated_glass: Option<crate::scene::glass::GlassTier>,
    /// The largest factor the system text size may scale text by, as the lxapp and page allow.
    max_text_scale: Option<f32>,
    /// Revision and whether the user asked the product for more contrast than the system's.
    contrast: Option<(u64, bool)>,
    /// The page's own light or dark, which the measured appearance does not reach.
    pin: Option<env::Appearance>,
    /// The page lies over others, as a sheet, drawer or dialog.
    floats: bool,
}

/// The text scale held to before the lxapp's limit arrives, and when it names none.
const DEFAULT_MAX_TEXT_SCALE: f32 = 2.0;

/// What a test run pins for a page: its theme, stillness (no motion, a steady caret, a stopped
/// clock), the system text size, the contrast setting and the clock. `None` leaves a fact as measured.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct TestOverride {
    /// `Some(true)` dark, `Some(false)` light.
    pub(super) dark: Option<bool>,
    pub(super) still: bool,
    /// Every text size multiplied by this.
    pub(super) text_scale: Option<f32>,
    pub(super) high_contrast: Option<bool>,
    /// The clock `useNow` and event `timeStamp`s read, epoch ms; it stands still.
    pub(super) now: Option<u64>,
    /// The glass tier the page and its bar keep, in place of the device's.
    #[cfg(feature = "dev")]
    pub(super) glass: Option<crate::scene::glass::GlassTier>,
}

/// The text sizes a test may pin, as factors of the default.
pub(super) const TEXT_SCALES: std::ops::RangeInclusive<f64> = 0.5..=3.0;

/// The environment without what only changes colours, which the renderer resolves.
fn without_appearance(env: &Environment) -> Environment {
    Environment {
        appearance: env::Appearance::Light,
        high_contrast: None,
        palette: None,
        ..env.clone()
    }
}

/// Whether two environments show the same scheme, contrast and palette.
pub(super) fn same_appearance(a: &Environment, b: &Environment) -> bool {
    (a.appearance, a.high_contrast, &a.palette) == (b.appearance, b.high_contrast, &b.palette)
}

/// The appearance an environment shows, for logs.
pub(super) fn appearance_label(env: &Environment) -> String {
    let contrast = if env.high_contrast == Some(true) {
        " high-contrast"
    } else {
        ""
    };
    format!("{}{contrast}", env.appearance.as_str())
}

/// The environment without what a surface push sets and only the View reads.
fn without_host_context(env: &Environment) -> Environment {
    Environment {
        size_class: None,
        can_dock: false,
        ..env.clone()
    }
}

/// The environment without the floating capsule box, which only author JS reads.
fn without_capsule(env: &Environment) -> Environment {
    Environment {
        capsule: None,
        ..env.clone()
    }
}

/// The lxapp's adaptive context, as Logic's `page.env` reads it, plus pixels.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SurfaceContext {
    size_class: env::SizeClass,
    can_dock: bool,
    width: f64,
    height: f64,
}

/// The host capsule's box in page coordinates, points.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Capsule {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Update {
    Language {
        revision: u64,
        language: String,
        #[serde(default, rename = "contentLanguage")]
        content: Option<String>,
    },
    Region {
        revision: u64,
        #[serde(rename = "timeZone")]
        time_zone: String,
        #[serde(rename = "hourCycle")]
        hour_cycle: env::HourCycle,
        #[serde(rename = "firstWeekday")]
        first_weekday: u8,
    },
    Surface {
        revision: u64,
        context: SurfaceContext,
    },
    Theme {
        revision: u64,
        pack: Box<lingxia_theme::Pack>,
        /// Files of this device, of which a pack can name none.
        #[serde(default)]
        fonts: lingxia_theme::Fonts<std::path::PathBuf>,
    },
    Chrome {
        revision: u64,
        capsule: Option<Capsule>,
    },
    #[serde(rename = "textScaleLimit")]
    TextScaleLimit {
        max: f32,
    },
    Contrast {
        revision: u64,
        more: bool,
    },
    /// How the page is on screen now, so no revision.
    Floats {
        floats: bool,
    },
    /// Static page config, so no revision: the newest push is the page's.
    Appearance {
        pin: Option<env::Appearance>,
    },
}

impl HostEnvironment {
    /// Seeded with the theme the lxapp of `worker`'s app session registered.
    pub(super) fn for_worker(worker: Option<&str>) -> Self {
        let mut host = Self::default();
        if let Some(worn) = worker.and_then(lingxia_theme::app_theme) {
            match theme(worn, 0) {
                Ok(theme) => host.theme = Some(theme),
                Err(error) => {
                    log::warn!(target: "lingxia_view", "{error}; the default theme applies")
                }
            }
        }
        host
    }

    /// True when the update is newer than what this host holds and this page must redraw.
    pub(super) fn update(&mut self, update: &str) -> Result<bool, String> {
        let update: Update =
            serde_json::from_str(update).map_err(|e| format!("VIEW_ENVIRONMENT: {e}"))?;
        let newer = |held: Option<u64>, revision| held.is_none_or(|held| revision > held);
        Ok(match update {
            Update::Language {
                revision,
                language,
                content,
            } => {
                let invalid = |l: &str| l.is_empty() || l.len() > 128;
                if invalid(&language) || content.as_deref().is_some_and(invalid) {
                    return Err("VIEW_ENVIRONMENT: invalid display language".into());
                }
                let newer = newer(self.language.as_ref().map(|l| l.0), revision);
                if newer {
                    self.language = Some((revision, language, content));
                }
                newer
            }
            Update::Region {
                revision,
                time_zone,
                hour_cycle,
                first_weekday,
            } => {
                if time_zone.is_empty() || time_zone.len() > 128 {
                    return Err("VIEW_ENVIRONMENT: invalid time zone".into());
                }
                if !(1..=7).contains(&first_weekday) {
                    return Err("VIEW_ENVIRONMENT: invalid first weekday".into());
                }
                let newer = newer(self.region.as_ref().map(|r| r.0), revision);
                let changed = newer
                    && self.region.as_ref().is_none_or(|r| {
                        r.1 != time_zone || r.2 != hour_cycle || r.3 != first_weekday
                    });
                if newer {
                    self.region = Some((revision, time_zone, hour_cycle, first_weekday));
                }
                changed
            }
            Update::Surface { revision, context } => {
                let newer = newer(self.surface.as_ref().map(|s| s.0), revision);
                if newer {
                    self.surface = Some((revision, context));
                }
                // A View that never read the host context waits for its next frame to see it.
                newer && !self.ignores_host_context
            }
            Update::Chrome { revision, capsule } => {
                if capsule.is_some_and(|c| {
                    ![c.x, c.y, c.width, c.height].iter().all(|v| v.is_finite())
                        || c.width < 0.0
                        || c.height < 0.0
                }) {
                    return Err("VIEW_ENVIRONMENT: invalid capsule".into());
                }
                let newer = newer(self.chrome.as_ref().map(|c| c.0), revision);
                let changed = newer && self.chrome.as_ref().is_none_or(|c| c.1 != capsule);
                if newer {
                    self.chrome = Some((revision, capsule));
                }
                changed && !self.ignores_capsule
            }
            Update::TextScaleLimit { max } => {
                if !(1.0..=3.0).contains(&max) {
                    return Err("VIEW_ENVIRONMENT: invalid text scale limit".into());
                }
                self.max_text_scale.replace(max) != Some(max)
            }
            Update::Theme {
                revision,
                pack,
                fonts,
            } => {
                let newer = newer(self.theme.as_ref().map(|t| t.0), revision);
                if newer {
                    self.theme = Some(theme(Worn::new(*pack, fonts), revision)?);
                }
                newer
            }
            Update::Contrast { revision, more } => {
                let held = self.contrast;
                let newer = newer(held.map(|c| c.0), revision);
                if newer {
                    self.contrast = Some((revision, more));
                }
                // No setting yet asks for no more contrast than the system's.
                newer && held.is_some_and(|c| c.1) != more
            }
            Update::Floats { floats } => std::mem::replace(&mut self.floats, floats) != floats,
            Update::Appearance { pin } => std::mem::replace(&mut self.pin, pin) != pin,
        })
    }

    /// Replace the test override; true when it changed.
    pub(super) fn set_test(&mut self, test: Option<TestOverride>) -> bool {
        std::mem::replace(&mut self.test, test) != test
    }

    /// The largest text scale this page allows.
    pub(super) fn max_text_scale(&self) -> f32 {
        self.max_text_scale.unwrap_or(DEFAULT_MAX_TEXT_SCALE)
    }

    pub(super) fn test(&self) -> Option<TestOverride> {
        self.test
    }

    /// The glass tier a dev run locked; a product build has no lock.
    pub(super) fn glass_lock(&self) -> Option<crate::scene::glass::GlassTier> {
        #[cfg(feature = "dev")]
        return self.test.and_then(|test| test.glass);
        #[cfg(not(feature = "dev"))]
        None
    }

    /// Replace the simulated device's look; true when it changed.
    #[cfg(feature = "dev")]
    pub(super) fn simulate_glass(&mut self, look: Option<crate::scene::glass::GlassTier>) -> bool {
        std::mem::replace(&mut self.simulated_glass, look) != look
    }

    /// The tier that stands in for this device's own, and who a solid one is by.
    pub(super) fn held_glass(&self) -> Option<(crate::scene::glass::GlassTier, &'static str)> {
        let held = self.glass_lock().map(|tier| (tier, "test"));
        #[cfg(feature = "dev")]
        let held = held.or(self.simulated_glass.map(|tier| (tier, "device")));
        held
    }

    pub(super) fn still(&self) -> bool {
        self.test.is_some_and(|test| test.still)
    }

    pub(super) fn set_reads_host_context(&mut self, reads: bool) {
        self.ignores_host_context = !reads;
    }

    pub(super) fn set_reads_appearance(&mut self, reads: bool) {
        self.ignores_appearance = !reads;
    }

    pub(super) fn set_reads_viewport(&mut self, reads: bool) {
        self.ignores_viewport = !reads;
    }

    pub(super) fn set_reads_capsule(&mut self, reads: bool) {
        self.ignores_capsule = !reads;
    }

    fn strip_ignored(&self, env: &Environment, strip_appearance: bool) -> Environment {
        let mut env = if strip_appearance {
            without_appearance(env)
        } else {
            env.clone()
        };
        if self.ignores_host_context {
            env = without_host_context(&env);
        }
        if self.ignores_capsule {
            env = without_capsule(&env);
        }
        env
    }

    /// `a` and `b` differ only in the floor, or in the appearance and this page's View does not
    /// depend on it: the page repaints in the new colours without running its View.
    pub(super) fn repaints_only(
        &self,
        a: &crate::platform::FrameEnvironment,
        b: &crate::platform::FrameEnvironment,
    ) -> bool {
        if (a.width, a.height, a.scale) != (b.width, b.height, b.scale) {
            return false;
        }
        // No View reads whether it floats.
        if a.floats == b.floats && !self.ignores_appearance {
            return false;
        }
        self.strip_ignored(&a.value, self.ignores_appearance)
            == self.strip_ignored(&b.value, self.ignores_appearance)
    }

    /// `a` and `b` differ only in `(width, height)` (and ignored fields) while this page's View
    /// does not depend on the viewport: native layout places the committed records without JS.
    pub(super) fn relayouts_only(
        &self,
        a: &crate::platform::FrameEnvironment,
        b: &crate::platform::FrameEnvironment,
    ) -> bool {
        if !self.ignores_viewport
            || a.scale != b.scale
            || (a.width, a.height) == (b.width, b.height)
        {
            return false;
        }
        if !self.ignores_host_context
            && a.value.size_class.is_none()
            && b.value.size_class.is_none()
            && ((f32::from(a.width) / a.scale) < 600.0) != ((f32::from(b.width) / b.scale) < 600.0)
        {
            return false;
        }
        self.strip_ignored(&a.value, self.ignores_appearance)
            == self.strip_ignored(&b.value, self.ignores_appearance)
    }

    /// Whether transitioning from `a` to `b` can reuse the committed View records without JS.
    pub(super) fn without_view(
        &self,
        a: &crate::platform::FrameEnvironment,
        b: &crate::platform::FrameEnvironment,
    ) -> bool {
        // A tab selection is host paint. Even a View that read appearance can reuse its records.
        (a.tab_bar != b.tab_bar
            && (a.width, a.height, a.scale) == (b.width, b.height, b.scale)
            && a.value == b.value)
            || self.repaints_only(a, b)
            || self.relayouts_only(a, b)
    }

    /// `a` and `b` are the same for this page: host-context and capsule keys count only once its
    /// View read one, so a surface or chrome push leaves other pages as they are.
    pub(super) fn same(
        &self,
        a: &crate::platform::FrameEnvironment,
        b: &crate::platform::FrameEnvironment,
    ) -> bool {
        a.tab_bar == b.tab_bar && self.same_at_rest(a, b)
    }

    /// [`Self::same`] for a page off screen: the bar over it draws its selected cell only while
    /// that slides, so one at rest elsewhere makes the same picture.
    pub(super) fn same_at_rest(
        &self,
        a: &crate::platform::FrameEnvironment,
        b: &crate::platform::FrameEnvironment,
    ) -> bool {
        Self::same_as_read(a, b, !self.ignores_host_context, !self.ignores_capsule)
    }

    /// `a` and `b` are the same for a View run with the given read flags.
    pub(super) fn same_as_read(
        a: &crate::platform::FrameEnvironment,
        b: &crate::platform::FrameEnvironment,
        reads_host_context: bool,
        reads_capsule: bool,
    ) -> bool {
        if a == b {
            return true;
        }
        // A moving selection still schedules the next paint via same(). Allow the frame
        // in flight to land or a slide faster than the GPU can starve presentation.
        let plate = |bar: crate::platform::ChromeShape| (bar.rect, bar.radius, bar.solid);
        if a.tab_bar.map(plate) != b.tab_bar.map(plate) || a.floats != b.floats {
            return false;
        }
        if (a.width, a.height, a.scale) != (b.width, b.height, b.scale) {
            return false;
        }
        let strip = |env: &Environment| {
            let env = if reads_host_context {
                env.clone()
            } else {
                without_host_context(env)
            };
            if reads_capsule {
                env
            } else {
                without_capsule(&env)
            }
        };
        strip(&a.value) == strip(&b.value)
    }

    /// A frame built for `built` still fits a target measuring `now`: same size and scale,
    /// and the same environment as far as this page's View read it.
    pub(super) fn still_fits(
        &self,
        built: Option<&crate::platform::FrameEnvironment>,
        now: Option<crate::platform::FrameEnvironment>,
    ) -> bool {
        let (Some(built), Some(mut now)) = (built, now) else {
            return false;
        };
        self.complete(&mut now);
        self.same(built, &now)
    }

    /// The `measured` environment as this page has it: where it is shown, and every pushed value.
    pub(super) fn complete(&self, measured: &mut crate::platform::FrameEnvironment) {
        measured.floats = self.floats;
        self.apply(&mut measured.value);
    }

    /// Overlays pushed values on the measured `env`; `canDock` is false until a surface push.
    fn apply(&self, env: &mut Environment) {
        if let Some(pin) = self.pin
            && env.appearance != pin
        {
            env.appearance = pin;
            // A measured palette was resolved for the measured appearance.
            env.palette = None;
        }
        if self.contrast.is_some_and(|c| c.1) && env.high_contrast != Some(true) {
            env.high_contrast = Some(true);
            // A pushed palette was resolved for the measured contrast.
            env.palette = None;
        }
        if let Some(test) = self.test {
            if let Some(dark) = test.dark {
                let appearance = if dark {
                    env::Appearance::Dark
                } else {
                    env::Appearance::Light
                };
                if env.appearance != appearance {
                    env.appearance = appearance;
                    // A pushed palette was resolved for the measured appearance.
                    env.palette = None;
                }
            }
            if let Some(high) = test.high_contrast
                && (env.high_contrast == Some(true)) != high
            {
                env.high_contrast = Some(high);
                env.palette = None;
            }
            if let Some(scale) = test.text_scale {
                env.text_scale = Some(serde_json::json!([[0.0, 0.0], [16384.0, 16384.0 * scale]]));
            }
            if test.still {
                env.reduced_motion = Some(true);
            }
        }
        self.limit_text_scale(env);
        if let Some((_, language, content)) = &self.language {
            // Until the host narrows it to the lxapp's languages, the page reads the host's.
            env.language = content
                .as_deref()
                .filter(|tag| !tag.is_empty())
                .unwrap_or(language)
                .to_owned();
        }
        if let Some((_, time_zone, hour_cycle, first_weekday)) = &self.region {
            env.time_zone = Some(time_zone.clone());
            env.hour_cycle = Some(*hour_cycle);
            env.first_weekday = Some(*first_weekday);
        }
        let surface = self.surface.as_ref().map(|s| &s.1);
        if let Some(context) = surface {
            env.size_class = Some(context.size_class);
        }
        env.can_dock = surface.is_some_and(|c| c.can_dock);
        if let Some((_, capsule)) = &self.chrome {
            env.capsule = capsule.map(|c| env::Capsule {
                x: c.x,
                y: c.y,
                width: c.width,
                height: c.height,
            });
        }
        // A palette the platform pushes (the host's theme) wins over the lxapp's own pack.
        if let Some((revision, looks, _)) = &self.theme
            && env.palette.is_none()
        {
            let dark = env.appearance == env::Appearance::Dark;
            env.palette = Some(palette(
                looks,
                *revision,
                dark,
                env.high_contrast == Some(true),
            ));
        }
        if let Some((_, _, scales)) = &self.theme
            && env.scales.is_none()
        {
            env.scales = Some(scales.clone());
        }
    }
}

impl HostEnvironment {
    /// Caps the measured text size mapping at the allowed factor. Capped at its points, the
    /// mapping stays rising and stays under the cap between them.
    fn limit_text_scale(&self, env: &mut Environment) {
        let max = self.max_text_scale();
        let Some(rows) = env.text_scale.as_mut().and_then(|rows| rows.as_array_mut()) else {
            return;
        };
        for row in rows {
            let (Some(x), Some(y)) = (row[0].as_f64(), row[1].as_f64()) else {
                continue;
            };
            let capped = x * f64::from(max);
            if y > capped {
                row[1] = capped.into();
            }
        }
    }
}

/// The pack's looks and its scales push, at `revision`. A push may hand over an installed theme, so
/// it is held to no more than one: its flaws are drawn.
fn theme(worn: Worn, revision: u64) -> Result<(u64, Arc<ThemeLooks>, serde_json::Value), String> {
    let (pack, fonts) = worn.into_parts();
    let looks = lingxia_theme::installed_looks(pack)
        .map_err(|error| format!("VIEW_ENVIRONMENT: {error}"))?;
    let scales = crate::protocol::scales::Scales::from_pack(looks.pack(), &fonts, revision)?;
    Ok((revision, looks, scales.push()))
}

/// One look as a palette push, from the same resolution host chrome paints with.
fn palette(
    looks: &ThemeLooks,
    revision: u64,
    dark: bool,
    high_contrast: bool,
) -> serde_json::Value {
    let colors: Vec<String> = looks
        .palette(dark, high_contrast)
        .iter()
        .map(|color| color.hex())
        .collect();
    let app: serde_json::Map<String, serde_json::Value> = looks
        .app_colors(dark, high_contrast)
        .iter()
        .map(|(name, color)| (name.clone(), color.hex().into()))
        .collect();
    if let Some(glass) = looks.pack().glass {
        return serde_json::json!({ "revision": revision, "colors": colors, "app": app, "glass": glass });
    }
    serde_json::json!({ "revision": revision, "colors": colors, "app": app })
}

impl<A: crate::platform::PlatformAdapter> super::Inner<A> {
    /// Whether motion runs instantly, with the overrides automation set taken into account.
    pub(super) fn reduced_motion(&self) -> bool {
        let Some(mut env) = self.adapter.environment() else {
            return false;
        };
        self.main().host_environment.complete(&mut env);
        env.value.reduced_motion == Some(true) || env.value.motion_scale == Some(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::test_environment as env_with;
    use serde_json::json;

    #[test]
    fn a_test_override_pins_the_theme_and_stills_motion_until_cleared() {
        let mut host = HostEnvironment::default();
        let measured = env_with(
            json!({"appearance": "light", "reducedMotion": false, "palette": {"revision": 1, "colors": []}}),
        );
        let applied = |host: &HostEnvironment| {
            let mut env = measured.clone();
            host.apply(&mut env);
            env
        };
        assert_eq!(applied(&host).palette.unwrap()["revision"], 1);
        let dark = TestOverride {
            dark: Some(true),
            still: true,
            ..Default::default()
        };
        assert!(host.set_test(Some(dark)));
        assert!(!host.set_test(Some(dark)));
        let env = applied(&host);
        assert_eq!(
            (env.appearance, env.reduced_motion),
            (env::Appearance::Dark, Some(true))
        );
        // The platform's palette was for light; the dark look resolves its own.
        assert!(env.palette.is_none());
        assert!(host.still());
        // Pinning the measured theme keeps its palette.
        host.set_test(Some(TestOverride {
            dark: Some(false),
            ..Default::default()
        }));
        let env = applied(&host);
        assert_eq!(
            (
                env.appearance,
                env.reduced_motion,
                env.palette.unwrap()["revision"].as_i64()
            ),
            (env::Appearance::Light, Some(false), Some(1))
        );
        assert!(host.set_test(None));
        assert_eq!(applied(&host).appearance, env::Appearance::Light);
        assert!(!host.still());
    }

    #[test]
    fn a_chrome_push_sets_the_capsule_and_refuses_a_malformed_one() {
        let mut host = HostEnvironment::default();
        let chrome = |revision: u64, capsule: serde_json::Value| {
            json!({"kind": "chrome", "revision": revision, "capsule": capsule}).to_string()
        };
        let applied = |host: &HostEnvironment| {
            let mut env = env_with(json!({}));
            host.apply(&mut env);
            env.capsule
        };
        assert!(applied(&host).is_none());
        let rect = json!({"x": 280.0, "y": 50.0, "width": 87.0, "height": 32.0});
        assert!(host.update(&chrome(1, rect.clone())).unwrap());
        assert_eq!(
            applied(&host),
            serde_json::from_value(rect.clone()).unwrap()
        );
        assert!(!host.update(&chrome(2, rect.clone())).unwrap(), "unchanged");
        assert!(!host.update(&chrome(1, json!(null))).unwrap(), "older");
        assert!(host.update(&chrome(3, json!(null))).unwrap());
        assert_eq!(applied(&host), None);
        for bad in [
            json!({"x": 0.0, "y": 0.0, "width": -1.0, "height": 32.0}),
            json!({"x": 0.0, "y": 0.0, "width": 87.0}),
        ] {
            assert!(host.update(&chrome(4, bad)).is_err());
        }
    }

    #[test]
    fn pushes_overlay_the_measured_environment_by_revision() {
        let mut host = HostEnvironment::default();
        let mut env = env_with(json!({"language": "en-US", "canDock": true}));
        host.apply(&mut env);
        assert_eq!(
            (env.language.as_str(), env.size_class, env.can_dock),
            ("en-US", None, false)
        );

        let surface = |revision: u64, size: &str, dock: bool| {
            json!({"kind": "surface", "revision": revision,
                "context": {"sizeClass": size, "canDock": dock, "width": 360.0, "height": 780.0}})
            .to_string()
        };
        assert!(host.update(&surface(2, "regular", true)).unwrap());
        assert!(
            !host.update(&surface(1, "compact", false)).unwrap(),
            "stale"
        );
        assert!(
            host.update(r#"{"kind":"language","revision":5,"language":"zh-Hans-CN"}"#)
                .unwrap()
        );
        host.apply(&mut env);
        assert_eq!(
            (env.language.as_str(), env.size_class, env.can_dock),
            ("zh-Hans-CN", Some(env::SizeClass::Regular), true)
        );
        assert!(
            host.update(
                r#"{"kind":"language","revision":6,"language":"zh-Hans-CN","contentLanguage":"en"}"#
            )
            .unwrap()
        );
        host.apply(&mut env);
        assert_eq!(
            env.language, "en",
            "the page reads the lxapp's narrowing of the host language"
        );
    }

    #[test]
    fn a_sliding_lens_repaints_without_discarding_the_previous_sample() {
        let host = HostEnvironment::default();
        let first = crate::platform::FrameEnvironment {
            floats: false,
            width: 400,
            height: 800,
            scale: 1.0,
            value: env_with(json!({"appearance": "light"})),
            tab_bar: Some(crate::platform::ChromeShape {
                rect: [100., 720., 200., 64.],
                radius: 32.,
                lens: Some([4., 4., 64., 56.]),
                solid: false,
            }),
        };
        let mut next = first.clone();
        next.tab_bar.as_mut().unwrap().lens = Some([68., 4., 64., 56.]);
        assert!(!host.same(&first, &next));
        assert!(host.without_view(&first, &next));
        assert!(HostEnvironment::same_as_read(&first, &next, true, true));
        next.tab_bar.as_mut().unwrap().rect[0] += 10.;
        assert!(!HostEnvironment::same_as_read(&first, &next, true, true));
    }

    #[test]
    fn a_built_frame_fits_until_an_input_its_view_read_differs() {
        let frame =
            |width: u16, scale: f32, value: serde_json::Value| crate::platform::FrameEnvironment {
                width,
                height: 800,
                scale,
                value: env_with(value),
                tab_bar: None,
                floats: false,
            };
        let mut host = HostEnvironment::default();
        let mut built = frame(400, 2.0, json!({"appearance": "light"}));
        host.apply(&mut built.value);
        assert!(host.still_fits(
            Some(&built),
            Some(frame(400, 2.0, json!({"appearance": "light"})))
        ));
        assert!(!host.still_fits(
            Some(&built),
            Some(frame(401, 2.0, json!({"appearance": "light"})))
        ));
        assert!(!host.still_fits(
            Some(&built),
            Some(frame(400, 3.0, json!({"appearance": "light"})))
        ));
        assert!(!host.still_fits(
            Some(&built),
            Some(frame(400, 2.0, json!({"appearance": "dark"})))
        ));
        assert!(
            !host.still_fits(Some(&built), None),
            "an unmeasured target fits nothing"
        );
        assert!(!host.still_fits(None, Some(frame(400, 2.0, json!({"appearance": "light"})))));

        let push = |dock: bool| {
            json!({"kind": "surface", "revision": u64::from(dock) + 1,
                "context": {"sizeClass": "compact", "canDock": dock, "width": 200.0, "height": 400.0}})
            .to_string()
        };
        assert!(host.update(&push(false)).unwrap());
        let now = || Some(frame(400, 2.0, json!({"appearance": "light"})));
        assert!(
            !host.still_fits(Some(&built), now()),
            "a View that reads host context needs the pushed values"
        );
        host.set_reads_host_context(false);
        assert!(
            host.still_fits(Some(&built), now()),
            "a push this View never read leaves its frame current"
        );
        host.set_reads_host_context(true);
        let mut rebuilt = frame(400, 2.0, json!({"appearance": "light"}));
        host.apply(&mut rebuilt.value);
        assert!(
            host.still_fits(Some(&rebuilt), now()),
            "a frame built with the pushed values stays current"
        );
    }

    #[test]
    fn malformed_pushes_are_rejected() {
        let mut host = HostEnvironment::default();
        for bad in [
            r#"{"kind":"surface","revision":1,"context":{"sizeClass":"huge","canDock":true,"width":0,"height":0}}"#,
            r#"{"kind":"surface","revision":1,"context":{"sizeClass":"compact","width":0,"height":0}}"#,
            r#"{"kind":"language","revision":1,"language":""}"#,
            r#"{"kind":"language","revision":1,"language":"en","contentLanguage":""}"#,
            r#"{"kind":"theme","revision":1}"#,
            r#"{"kind":"theme","revision":1,"pack":{"name":"x","version":2}}"#,
            r#"{"kind":"theme","revision":1,"pack":{"name":"x","version":1,"font":{"sans":["/x.ttf"]}}}"#,
        ] {
            assert!(host.update(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_lxapp_pack_becomes_the_palette_unless_the_platform_pushes_one() {
        let mut host = HostEnvironment::default();
        let pack = json!({"kind": "theme", "revision": 1,
            "pack": {"name": "brand", "version": 1, "accent": {"seed": "#0f9d58", "derive": true}}});
        assert!(host.update(&pack.to_string()).unwrap());
        let slot = lingxia_theme::Role::Accent as usize;
        for theme in ["light", "dark"] {
            let mut env = env_with(json!({"appearance": theme}));
            host.apply(&mut env);
            let palette = crate::theme::Palette::decode(&env.palette.unwrap()).unwrap();
            assert_ne!(
                palette.0[slot],
                crate::theme::Palette::builtin(theme == "dark").0[slot]
            );
            assert_eq!(
                palette.role(lingxia_theme::Role::Surface),
                crate::theme::Palette::builtin(theme == "dark").role(lingxia_theme::Role::Surface)
            );
        }
        // The increased-contrast preference picks the pack's high-contrast look.
        let mut base = env_with(json!({"appearance": "light"}));
        let mut high = env_with(json!({"appearance": "light", "highContrast": true}));
        host.apply(&mut base);
        host.apply(&mut high);
        assert_ne!(base.palette, high.palette);
        let mut env = env_with(
            json!({"appearance": "light", "palette": {"revision": 9, "colors": ["#000000"]}}),
        );
        host.apply(&mut env);
        assert_eq!(
            env.palette.unwrap()["revision"],
            9,
            "the platform's palette wins"
        );
    }

    fn worn(pack: serde_json::Value) -> Worn {
        Worn::new(serde_json::from_value(pack).unwrap(), Default::default())
    }

    #[test]
    fn a_theme_with_a_flaw_is_drawn_whether_it_was_installed_or_pushed() {
        let pack = |muted: &str| {
            json!({"name": "older", "version": 1,
                "appearance": {"light": {"text-muted": muted}}})
        };
        let key = "older-theme-worker";
        lingxia_theme::set_app_theme(key, Some(worn(pack("#8f98a8"))));
        let mut host = HostEnvironment::for_worker(Some(key));
        lingxia_theme::set_app_theme(key, None);
        let muted = |host: &HostEnvironment| {
            let mut env = env_with(json!({"appearance": "light"}));
            host.apply(&mut env);
            crate::theme::Palette::decode(&env.palette.unwrap())
                .unwrap()
                .role(lingxia_theme::Role::TextMuted)
        };
        assert_eq!(muted(&host), [0x8f, 0x98, 0xa8, 255]);
        let push = json!({"kind": "theme", "revision": 1, "pack": pack("#99a2b0")});
        assert!(host.update(&push.to_string()).unwrap());
        assert_eq!(muted(&host), [0x99, 0xa2, 0xb0, 255]);
    }

    #[test]
    fn a_second_page_takes_the_looks_the_first_one_resolved() {
        let key = "two-pages-worker";
        let pack = json!({"name": "two-pages", "version": 1,
            "accent": {"seed": "#b4236a", "derive": true}});
        lingxia_theme::set_app_theme(key, Some(worn(pack)));
        let [first, second] =
            [(); 2].map(|()| HostEnvironment::for_worker(Some(key)).theme.unwrap().1);
        lingxia_theme::set_app_theme(key, None);
        assert!(Arc::ptr_eq(&first, &second));
    }

    #[test]
    fn a_packs_app_colours_ride_the_palette_push_for_each_look() {
        let mut host = HostEnvironment::default();
        let pack = json!({"kind": "theme", "revision": 1, "pack": {"name": "brand", "version": 1,
            "colors": {"trend-up": {"light": "#0f7b3f", "dark": "#5bd28a", "use": "text"}}}});
        assert!(host.update(&pack.to_string()).unwrap());
        for (theme, expected) in [
            ("light", [0x0f, 0x7b, 0x3f, 255]),
            ("dark", [0x5b, 0xd2, 0x8a, 255]),
        ] {
            let mut env = env_with(json!({"appearance": theme}));
            host.apply(&mut env);
            let palette = crate::theme::Palette::decode(&env.palette.unwrap()).unwrap();
            assert_eq!(
                palette.resolve("app.trend-up").unwrap(),
                expected,
                "{theme}"
            );
        }
    }

    #[test]
    fn a_pinned_page_shows_its_own_look_and_the_measured_one_no_longer_reaches_it() {
        let mut host = HostEnvironment::default();
        let pack = json!({"kind": "theme", "revision": 1,
            "pack": {"name": "brand", "version": 1, "accent": {"seed": "#0f9d58", "derive": true}}});
        host.update(&pack.to_string()).unwrap();
        let pin = |pin: serde_json::Value| json!({"kind": "appearance", "pin": pin}).to_string();
        let applied = |host: &HostEnvironment, measured: serde_json::Value| {
            let mut env = env_with(measured);
            host.apply(&mut env);
            env
        };
        let looks = host.theme.as_ref().unwrap().1.clone();

        assert!(host.update(&pin(json!("dark"))).unwrap());
        assert!(!host.update(&pin(json!("dark"))).unwrap(), "unchanged");
        // The platform's palette was resolved for the measured look, so the pin's replaces it.
        let env = applied(
            &host,
            json!({"appearance": "light", "palette": {"revision": 9, "colors": []}}),
        );
        assert_eq!(env.appearance, env::Appearance::Dark);
        assert_eq!(env.palette.as_ref(), Some(&palette(&looks, 1, true, false)));
        let chrome = crate::platform::HostChrome::from_environment(&env, false);
        assert!(chrome.dark, "system glyphs follow the pinned look");
        assert_eq!(
            applied(&host, json!({"appearance": "dark"})),
            applied(&host, json!({"appearance": "light"})),
            "a host appearance change does not reach the page"
        );
        // The pin chooses dark; the user's contrast still chooses its high-contrast form.
        let high = applied(&host, json!({"appearance": "light", "highContrast": true}));
        assert_eq!(high.palette.as_ref(), Some(&palette(&looks, 1, true, true)));

        assert!(host.update(&pin(json!(null))).unwrap());
        let env = applied(&host, json!({"appearance": "light"}));
        assert_eq!(env.appearance, env::Appearance::Light);
        assert_eq!(
            env.palette.as_ref(),
            Some(&palette(&looks, 1, false, false))
        );

        assert!(host.update(&pin(json!("auto"))).is_err());
    }

    #[test]
    fn more_contrast_from_the_product_raises_the_page_above_the_system() {
        let mut host = HostEnvironment::default();
        let contrast = |revision: u64, more: bool| {
            json!({"kind": "contrast", "revision": revision, "more": more}).to_string()
        };
        let applied = |host: &HostEnvironment| {
            let mut env = env_with(json!({"appearance": "light", "highContrast": false,
                "palette": {"revision": 1, "colors": []}}));
            host.apply(&mut env);
            env
        };
        assert!(
            !host.update(&contrast(1, false)).unwrap(),
            "auto redraws nothing"
        );
        assert!(host.update(&contrast(2, true)).unwrap());
        let env = applied(&host);
        assert_eq!(env.high_contrast, Some(true));
        assert!(
            env.palette.is_none(),
            "the measured palette was for standard contrast"
        );
        assert!(
            !host.update(&contrast(1, false)).unwrap(),
            "an older revision is dropped"
        );
        assert_eq!(applied(&host).high_contrast, Some(true));
        assert!(host.update(&contrast(3, false)).unwrap());
        assert_eq!(applied(&host).high_contrast, Some(false));
    }

    #[test]
    fn the_text_size_mapping_is_capped_at_the_allowed_scale() {
        let mut host = HostEnvironment::default();
        let measured = json!([[0, 0], [17, 51], [100, 150], [16384, 24576]]);
        let capped = |host: &HostEnvironment| {
            let mut env = env_with(json!({"textScale": measured}));
            host.apply(&mut env);
            env.text_scale.unwrap()
        };
        // 2.0 until the lxapp says otherwise; a point under the cap keeps its size.
        assert_eq!(
            capped(&host),
            json!([[0, 0], [17, 34.0], [100, 150], [16384, 24576]])
        );
        let limit = |max: f64| json!({"kind": "textScaleLimit", "max": max}).to_string();
        assert!(host.update(&limit(3.0)).unwrap());
        assert_eq!(capped(&host), measured);
        assert!(
            !host.update(&limit(3.0)).unwrap(),
            "the same limit redraws nothing"
        );
        assert!(host.update(&limit(1.0)).unwrap());
        assert_eq!(
            capped(&host),
            json!([[0, 0], [17, 17.0], [100, 100.0], [16384, 16384.0]])
        );
        assert!(crate::text::scale::TextScale::decode(Some(&capped(&host))).is_ok());
        for invalid in [0.5, 3.5] {
            assert!(host.update(&limit(invalid)).is_err());
        }
    }

    #[test]
    fn a_region_push_overlays_timezone_clock_and_first_weekday() {
        let mut host = HostEnvironment::default();
        let region = |revision: u64, tz: &str, hc: &str, wd: u8| {
            json!({
                "kind": "region",
                "revision": revision,
                "timeZone": tz,
                "hourCycle": hc,
                "firstWeekday": wd,
            })
            .to_string()
        };
        assert!(host.update(&region(1, "Asia/Shanghai", "h23", 1)).unwrap());
        assert!(
            !host.update(&region(2, "Asia/Shanghai", "h23", 1)).unwrap(),
            "unchanged region redraws nothing"
        );
        assert!(
            !host.update(&region(1, "Europe/Berlin", "h23", 1)).unwrap(),
            "stale revision is dropped"
        );
        assert!(
            host.update(&region(3, "America/New_York", "h12", 7))
                .unwrap()
        );
        let mut env = env_with(json!({"timeZone": "UTC", "hourCycle": "h23", "firstWeekday": 1}));
        host.apply(&mut env);
        assert_eq!(env.time_zone.as_deref(), Some("America/New_York"));
        assert_eq!(env.hour_cycle, Some(env::HourCycle::H12));
        assert_eq!(env.first_weekday, Some(7));
        for bad in [
            region(4, "", "h23", 1),
            region(4, "UTC", "h24", 1),
            region(4, "UTC", "h23", 0),
            region(4, "UTC", "h23", 8),
        ] {
            assert!(host.update(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn resize_and_capsule_moves_relayout_without_view_when_unread() {
        let mut host = HostEnvironment::default();
        host.set_reads_viewport(false);
        host.set_reads_capsule(false);
        host.set_reads_host_context(false);

        let chrome = |revision: u64, x: f64| {
            json!({"kind": "chrome", "revision": revision, "capsule": {"x": x, "y": 8.0, "width": 87.0, "height": 32.0}})
                .to_string()
        };
        assert!(
            !host.update(&chrome(1, 800.0)).unwrap(),
            "moving an unread capsule does not schedule a JS rebuild"
        );

        let mut before = crate::platform::FrameEnvironment {
            width: 900,
            height: 600,
            scale: 1.0,
            tab_bar: None,
            floats: false,
            value: env_with(json!({"appearance": "dark"})),
        };
        host.apply(&mut before.value);

        let _ = host.update(&chrome(2, 920.0)).unwrap();
        let mut resized = crate::platform::FrameEnvironment {
            width: 1020,
            height: 680,
            scale: 1.0,
            tab_bar: None,
            floats: false,
            value: env_with(json!({"appearance": "dark"})),
        };
        host.apply(&mut resized.value);

        assert!(host.relayouts_only(&before, &resized));
        assert!(host.without_view(&before, &resized));

        host.set_reads_viewport(true);
        assert!(!host.relayouts_only(&before, &resized));
    }
}
