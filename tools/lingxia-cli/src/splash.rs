//! Launch-screen (splash) asset generation.
//!
//! Turns the `splash:` section of `lingxia.yaml` into per-platform launch
//! assets at build time. The launch is two frames that must be one picture:
//! the OS launch frame, composed from build-time resources before the process
//! exists, then the app's first frame, which the SDK fills with the same art.
//! Anything chosen at runtime can only disagree with a frame already on
//! screen — that disagreement is what a "white flash" or a mid-launch swap
//! actually is.
//!
//! - Android: a res overlay (staged outside the source tree) with the art
//!   drawables and a splash theme applied to the launcher activity via the
//!   `lxSplashTheme` manifest placeholder. Android is the one platform whose
//!   OS frame cannot carry the art — the 12+ splash offers a colour and an
//!   icon slot and nothing else — so its frame is the ground, and the art
//!   arrives on the app's first frame.
//! - iOS: a launch storyboard naming the art as plain bundle resources —
//!   the only launch mechanism that can fill the screen, and so the only one
//!   that can agree with the layer the SDK draws over it. `UILaunchScreen`'s
//!   `UIImageName` has no content mode and centres the image at its natural
//!   point size instead. The storyboards ship precompiled in the CLI, so a
//!   build needs no Interface Builder.
//! - HarmonyOS: start-window colour, the art as the start window's own
//!   background image on a phone, and a blanked icon slot, synced into the
//!   committed entry module.
//!
//! Which face a window shows is [`Face::choose`], which each SDK repeats.
//!
//! The art is one face in every appearance. The ground is the art's edge
//! colour; without art, the host theme's `canvas`, light and dark, so the
//! launch lands on the first page's own floor.
//!
//! The resource names are looked up at runtime by the SDK splash overlay, so
//! generation here is the single source of truth for them.

use anyhow::{Context, Result, anyhow, bail};
use colored::Colorize;
use image::DynamicImage;
use image::imageops::FilterType;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::config::SplashConfig;

/// Max pixel dimension shipped for the cover.
const SPLASH_MAX_PX: u32 = 2048;

/// The share of an image, in tenths, that aspect-fill must leave in sight where the window is
/// not an upright phone's.
const MIN_VISIBLE_TENTHS: u32 = 7;
/// Marks are authored at three pixels to a point.
const MARK_PX_PER_POINT: u32 = 3;
/// The app icon where a host has no mark, in points.
const APP_ICON_POINTS: u32 = 96;
/// The largest mark that suits a phone and a tablet, in points.
const MARK_MAX_POINTS: u32 = 192;
/// From this many points an upright window is a tablet's, and its image has to suit it.
const WIDE_POINTS: f64 = 600.0;
const UPRIGHT_TABLET: (u32, u32) = (768, 1024);
const SIDEWAYS_TABLET: (u32, u32) = (1024, 768);
/// The largest side of a mark's picture, in pixels: every launch that shows it decodes it.
const MARK_MAX_PX: u32 = 1024;

/// Android resource names — must match the SDK's runtime lookups.
pub const ANDROID_IMAGE_RES: &str = "lingxia_splash_image";
pub const ANDROID_LANDSCAPE_RES: &str = "lingxia_splash_landscape";
pub const ANDROID_MARK_RES: &str = "lingxia_splash_mark";
pub const ANDROID_COLOR_RES: &str = "lingxia_splash_background";
pub const ANDROID_SPLASH_THEME: &str = "Theme.LingXia.Splash";
/// Whether the launch ground is light, so the theme can ask for dark system
/// bar icons over it. A bool resource rather than a style item so the night
/// bucket can flip it without redeclaring the style.
pub const ANDROID_LIGHT_BARS_RES: &str = "lingxia_splash_light_bars";

/// The ground in the asset catalog, light and dark, for the SDK overlay's
/// fallback lookup.
pub const APPLE_COLOR_ASSET: &str = "LingXiaSplashBackground";
/// The launch storyboard in the app, named by `UILaunchStoryboardName`.
pub const APPLE_LAUNCH_STORYBOARD: &str = "LingXiaLaunchScreen";

/// Harmony resource names — the start window points at the color and mark;
/// the SDK overlay loads the cover media by name.
const HARMONY_COLOR_RES: &str = "lingxia_splash_background";
const HARMONY_MARK_RES: &str = "lingxia_splash_mark";
/// A fully transparent icon. `startWindowIcon` is a required manifest field,
/// so blanking the slot — the way Android's splash theme blanks its own when
/// art is configured — has to be a real resource rather than an omission.
const HARMONY_BLANK_RES: &str = "lingxia_splash_blank";
const HARMONY_IMAGE_RES: &str = "lingxia_splash";
const HARMONY_LANDSCAPE_RES: &str = "lingxia_splash_landscape";

/// What a launch frame shows in one window. Android, iOS and HarmonyOS each
/// have this function with the same test cases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Face {
    Image,
    Landscape,
    /// The ground with the centred icon.
    Icon,
}

impl Face {
    /// The window in pixels with `scale` of them to a point, and the image's pixels.
    fn choose(
        window: (u32, u32),
        scale: f64,
        image: Option<(u32, u32)>,
        has_landscape: bool,
    ) -> Self {
        let (width, height) = window;
        if has_landscape && width > height {
            return Self::Landscape;
        }
        let Some((image_width, image_height)) = image else {
            return Self::Icon;
        };
        if width <= height && f64::from(width) / scale < WIDE_POINTS {
            return Self::Image;
        }
        // Whole numbers, so that exactly 70 % counts on every platform.
        let a = u64::from(width) * u64::from(image_height);
        let b = u64::from(height) * u64::from(image_width);
        if 10 * a.min(b) >= u64::from(MIN_VISIBLE_TENTHS) * a.max(b) {
            Self::Image
        } else {
            Self::Icon
        }
    }
}

fn size_of(image: &DynamicImage) -> (u32, u32) {
    (image.width(), image.height())
}

/// The launch ground: the host theme's canvas in each appearance, as `#RRGGBB`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ground {
    pub light: String,
    pub dark: String,
}

/// The launch face, resolved against the project root: images loaded, the
/// ground taken from the host theme. Art is already at the size it ships in.
pub struct ResolvedSplash {
    image: Option<DynamicImage>,
    landscape: Option<DynamicImage>,
    mark: Option<DynamicImage>,
    ground: Ground,
}

impl ResolvedSplash {
    /// `theme_id` is `lingxia.yaml`'s `theme:`, naming one of `themes/<id>.json`.
    pub fn resolve(
        project_root: &Path,
        config: &SplashConfig,
        theme_id: Option<&str>,
    ) -> Result<Self> {
        let open = |rel: &Option<String>, what: &str| -> Result<Option<DynamicImage>> {
            match rel {
                Some(rel) => {
                    let path = project_root.join(rel);
                    Ok(Some(image::open(&path).with_context(|| {
                        format!("Failed to open splash {what} {}", path.display())
                    })?))
                }
                None => Ok(None),
            }
        };

        let image = open(&config.image, "image")?;
        let landscape = open(&config.landscape_image, "landscapeImage")?;
        let (mark, mark_points) = open(&config.mark, "mark")?
            .map(|mark| trim_mark(&mark))
            .transpose()?
            .unzip();
        if let Some(image) = image
            .as_ref()
            .filter(|image| image.width() > image.height())
        {
            bail!(
                "splash.image is {}x{}, wider than high. It is the picture for an upright window; \
                 set a wide one as splash.landscapeImage.",
                image.width(),
                image.height()
            );
        }
        if let Some(image) = landscape
            .as_ref()
            .filter(|image| image.height() > image.width())
        {
            bail!(
                "splash.landscapeImage is {}x{}, higher than wide. It is the picture for a window \
                 wider than high; set an upright one as splash.image.",
                image.width(),
                image.height()
            );
        }

        // Art fills the screen, so the ground has to be its own edge or the art lands as a flash.
        let edges = [&image, &landscape].map(|art| art.as_ref().and_then(edge_color));
        report_once(&diagnostics(
            image.as_ref().map(size_of),
            landscape.is_some(),
            mark_points,
            &edges,
        ));
        let [image_edge, landscape_edge] = edges;
        let ground = match image_edge.or(landscape_edge) {
            Some(edge) => Ground {
                light: edge.clone(),
                dark: edge,
            },
            None => host_ground(project_root, theme_id)?,
        };
        Ok(Self {
            image: image.as_ref().map(fit_splash),
            landscape: landscape.as_ref().map(fit_splash),
            mark,
            ground,
        })
    }

    /// The ground every launch frame is painted with.
    pub fn ground(&self) -> &Ground {
        &self.ground
    }

    pub fn has_art(&self) -> bool {
        self.image.is_some() || self.landscape.is_some()
    }

    pub fn has_mark(&self) -> bool {
        self.mark.is_some()
    }
}

/// What a host should know about its launch art, in plain words.
fn diagnostics(
    image: Option<(u32, u32)>,
    has_landscape: bool,
    mark_points: Option<u32>,
    edges: &[Option<String>; 2],
) -> Vec<String> {
    let mut found = Vec::new();
    let warning = "Warning:".yellow();
    if image.is_some() {
        let icon = if mark_points.is_some() {
            "splash.mark"
        } else {
            "the app icon"
        };
        let shows_icon = |window| Face::choose(window, 1.0, image, has_landscape) == Face::Icon;
        let mut tablet = Vec::new();
        if shows_icon(UPRIGHT_TABLET) {
            tablet.push(format!(
                "{warning} An upright tablet (768x1024) shows {icon}. Use a 9:16 splash.image."
            ));
        }
        if shows_icon(SIDEWAYS_TABLET) {
            tablet.push(format!(
                "{} A sideways tablet (1024x768) shows {icon}. Add splash.landscapeImage to show art.",
                "Note:".cyan()
            ));
        }
        if !tablet.is_empty() {
            found.push(tablet.join(" "));
        }
    }
    if let [Some(image), Some(landscape)] = edges
        && colors_differ(image, landscape)
    {
        found.push(format!(
            "{warning} splash.image has the edge colour {image} and splash.landscapeImage {landscape}. The \
             ground is {image} for both, so the landscape image will appear with a flash."
        ));
    }
    if let Some(points) = mark_points
        && points > MARK_MAX_POINTS
    {
        found.push(format!(
            "{warning} splash.mark is {points} points large, at three pixels to a point. Over \
             {MARK_MAX_POINTS} points it crowds a phone held sideways."
        ));
    }
    found
}

/// A build resolves the splash for each platform, and some of them twice.
fn report_once(messages: &[String]) {
    static REPORTED: AtomicBool = AtomicBool::new(false);
    if messages.is_empty() || REPORTED.swap(true, Ordering::Relaxed) {
        return;
    }
    for message in messages {
        eprintln!("  {message}");
    }
}

/// Trim symmetrically and measure the visible mark in points.
fn trim_mark(mark: &DynamicImage) -> Result<(DynamicImage, u32)> {
    let (width, height) = (mark.width(), mark.height());
    let (mut across, mut down) = (width, height);
    let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
    for (x, y, pixel) in mark.to_rgba8().enumerate_pixels() {
        if pixel.0[3] > 0 {
            across = across.min(x).min(width - 1 - x);
            down = down.min(y).min(height - 1 - y);
        }
        if pixel.0[3] > 12 {
            (left, top) = (left.min(x), top.min(y));
            (right, bottom) = (right.max(x + 1), bottom.max(y + 1));
        }
    }
    if across == width {
        bail!("splash.mark is {width}x{height} and wholly transparent.");
    }
    let (width, height) = (width - 2 * across, height - 2 * down);
    if width.max(height) > MARK_MAX_PX {
        bail!(
            "splash.mark is {width}x{height} without its clear margin. It may be {MARK_MAX_PX} \
             pixels on a side at most; three pixels make a point, so 288 to 576 suit."
        );
    }
    let side = right.saturating_sub(left).max(bottom.saturating_sub(top));
    let points = side.div_ceil(MARK_PX_PER_POINT);
    Ok((mark.crop_imm(across, down, width, height), points))
}

/// Whether two `#RRGGBB` edges are apart enough to see.
fn colors_differ(a: &str, b: &str) -> bool {
    const TOLERANCE: u8 = 16;
    let (Ok(a), Ok(b)) = (
        crate::appicon::parse_hex_color(a),
        crate::appicon::parse_hex_color(b),
    ) else {
        return false;
    };
    a.iter().zip(b).any(|(a, b)| a.abs_diff(b) > TOLERANCE)
}

/// The dominant colour of the image's outer border, as `#RRGGBB`; `None` when the border is
/// transparent. Colours are bucketed so noise and gradients still yield one ground.
fn edge_color(image: &DynamicImage) -> Option<String> {
    use std::collections::HashMap;
    let rgba = image.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let band = (w.min(h) / 50).max(1);
    let mut buckets: HashMap<[u8; 3], (u64, [u64; 3])> = HashMap::new();
    for (x, y, pixel) in rgba.enumerate_pixels() {
        let edge = x < band || y < band || x >= w - band || y >= h - band;
        let [r, g, b, a] = pixel.0;
        if !edge || a < 128 {
            continue;
        }
        let entry = buckets.entry([r >> 4, g >> 4, b >> 4]).or_default();
        entry.0 += 1;
        for (sum, value) in entry.1.iter_mut().zip([r, g, b]) {
            *sum += u64::from(value);
        }
    }
    let (count, sums) = buckets.into_values().max_by_key(|(count, _)| *count)?;
    let [r, g, b] = sums.map(|sum| (sum / count) as u8);
    Some(format!("#{r:02X}{g:02X}{b:02X}"))
}

/// The host theme's canvas, light and dark; the built-in theme's without one.
fn host_ground(project_root: &Path, theme_id: Option<&str>) -> Result<Ground> {
    let pack = match crate::theme::host_theme(project_root, theme_id)? {
        Some(theme) => theme.pack,
        None => crate::theme::load(None)?,
    };
    let canvas = |appearance| -> Result<String> {
        let prefs = lingxia_theme::Prefs {
            appearance,
            ..Default::default()
        };
        let theme = lingxia_theme::resolve(&pack, &prefs)
            .map_err(|error| anyhow!("the host theme does not resolve: {error}"))?;
        normalize_hex_rgb(&theme.color(lingxia_theme::Role::Canvas).hex())
            .context("the host theme's canvas is the launch ground, so it must be opaque")
    };
    Ok(Ground {
        light: canvas(lingxia_theme::Appearance::Light)?,
        dark: canvas(lingxia_theme::Appearance::Dark)?,
    })
}

/// Normalize `#RGB` / `#RRGGBB` to uppercase `#RRGGBB`. Alpha is rejected —
/// launch-window backgrounds are opaque on every platform.
pub fn normalize_hex_rgb(color: &str) -> Result<String> {
    let hex = color.trim().trim_start_matches('#');
    let expanded = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 => hex.to_string(),
        _ => {
            return Err(anyhow!(
                "Invalid splash color '{color}'. Use #RGB or #RRGGBB (no alpha)."
            ));
        }
    };
    if !expanded.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(anyhow!(
            "Invalid splash color '{color}'. Only 0-9 and A-F are allowed."
        ));
    }
    Ok(format!("#{}", expanded.to_ascii_uppercase()))
}

/// Downscale to [`SPLASH_MAX_PX`]; never upscale — the runtime aspect-fills.
fn fit_splash(img: &DynamicImage) -> DynamicImage {
    if img.width().max(img.height()) > SPLASH_MAX_PX {
        img.resize(SPLASH_MAX_PX, SPLASH_MAX_PX, FilterType::Lanczos3)
    } else {
        img.clone()
    }
}

fn save_png(img: &DynamicImage, dest: &Path) -> Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    img.save_with_format(dest, image::ImageFormat::Png)
        .with_context(|| format!("Failed to write {}", dest.display()))
}

fn png_bytes(img: &DynamicImage) -> Result<Vec<u8>> {
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png)
        .context("Failed to encode splash PNG")?;
    Ok(buf.into_inner())
}

/// Write only when content differs, so committed files stay clean on no-op
/// syncs. Returns whether the file changed.
fn write_if_changed(dest: &Path, content: &[u8]) -> Result<bool> {
    if let Ok(existing) = fs::read(dest)
        && existing == content
    {
        return Ok(false);
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(dest, content).with_context(|| format!("Failed to write {}", dest.display()))?;
    Ok(true)
}

// ---------------------------------------------------------------------------
// Android: res overlay staged outside the source tree
// ---------------------------------------------------------------------------

/// Stage the Android splash resources into `res_dir` (an overlay directory
/// merged by Gradle): what the overlay draws as the first frame, and the
/// color themes. The launcher activity picks the theme up through the
/// `lxSplashTheme` manifest placeholder. The mark is only the overlay's — on
/// API 31+ the icon slot belongs to the real app icon, whose launcher-zoom
/// morph the OS composes.
///
/// The art in one bucket; the ground and bar lightness in `values` and
/// `values-night`, which the style's references resolve per appearance.
pub fn stage_android_res(splash: &ResolvedSplash, res_dir: &Path) -> Result<()> {
    for (art, name) in [
        (&splash.image, ANDROID_IMAGE_RES),
        (&splash.landscape, ANDROID_LANDSCAPE_RES),
    ] {
        if let Some(art) = art {
            save_png(art, &res_dir.join(format!("drawable-nodpi/{name}.png")))?;
        }
    }
    // `xxhdpi` is three pixels to a dp, so the system gives the mark its size.
    if splash.has_art()
        && let Some(mark) = &splash.mark
    {
        save_png(
            mark,
            &res_dir.join(format!("drawable-xxhdpi/{ANDROID_MARK_RES}.png")),
        )?;
    }
    let values = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<resources>
    <color name="{ANDROID_COLOR_RES}">{background}</color>
    <bool name="{ANDROID_LIGHT_BARS_RES}">{light_bars}</bool>
    <style name="{ANDROID_SPLASH_THEME}" parent="Theme.AppCompat.DayNight.NoActionBar">
        <item name="android:windowBackground">@color/{ANDROID_COLOR_RES}</item>{bars}
    </style>
</resources>
"#,
        background = splash.ground.light,
        light_bars = is_light_ground(&splash.ground.light)?,
        bars = android_bar_items(),
    );
    let values_path = res_dir.join("values/lingxia_splash.xml");
    fs::create_dir_all(values_path.parent().unwrap())?;
    fs::write(&values_path, values)?;
    // Values only: a second style declaration here would be a duplicate, not an override.
    let night = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<resources>
    <color name="{ANDROID_COLOR_RES}">{background}</color>
    <bool name="{ANDROID_LIGHT_BARS_RES}">{light_bars}</bool>
</resources>
"#,
        background = splash.ground.dark,
        light_bars = is_light_ground(&splash.ground.dark)?,
    );
    let night_path = res_dir.join("values-night/lingxia_splash.xml");
    fs::create_dir_all(night_path.parent().unwrap())?;
    fs::write(&night_path, night)?;

    // API 31+: the system splash window takes over the launch frame and cannot
    // render art, nor tell which art suits the window. With art its icon slot
    // is blanked: an icon ahead of the art would be a second face. Without art
    // nothing else is coming until home is ready, so the slot keeps the
    // launcher icon and its zoom out of the launcher.
    let animated_icon = if splash.has_art() {
        "\n        <item name=\"android:windowSplashScreenAnimatedIcon\">@android:color/transparent</item>"
    } else {
        ""
    };
    // Themes are appearance-agnostic: both reference the same resource names,
    // and the qualified buckets staged above decide what those resolve to. A
    // `values-night` copy of the style would be a second place to keep in
    // sync, for no behavioural difference.
    let v31 = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<resources>
    <style name="{ANDROID_SPLASH_THEME}" parent="Theme.AppCompat.DayNight.NoActionBar">
        <item name="android:windowBackground">@color/{ANDROID_COLOR_RES}</item>
        <item name="android:windowSplashScreenBackground">@color/{ANDROID_COLOR_RES}</item>{animated_icon}{}
    </style>
</resources>
"#,
        android_bar_items()
    );
    let v31_path = res_dir.join("values-v31/lingxia_splash.xml");
    fs::create_dir_all(v31_path.parent().unwrap())?;
    fs::write(&v31_path, v31)?;

    Ok(())
}

/// Style items that keep the system bars part of the launch face.
///
/// The OS splash paints the whole screen — bars included — with the ground,
/// but its exit lands on the bootstrap activity, whose bars otherwise come
/// from AppCompat defaults: a near-black strip top and bottom until the home
/// activity's edge-to-edge chrome takes over. Painting them the ground makes
/// the launch one unbroken surface, and the bool resource derives the icon
/// lightness from that fixed ground without a second style declaration.
fn android_bar_items() -> String {
    format!(
        r#"
        <item name="android:statusBarColor">@color/{ANDROID_COLOR_RES}</item>
        <item name="android:navigationBarColor">@color/{ANDROID_COLOR_RES}</item>
        <item name="android:windowLightStatusBar">@bool/{ANDROID_LIGHT_BARS_RES}</item>
        <item name="android:windowLightNavigationBar">@bool/{ANDROID_LIGHT_BARS_RES}</item>"#
    )
}

/// Whether `#RRGGBB` is a light ground, i.e. wants dark system-bar icons.
fn is_light_ground(hex_rgb: &str) -> Result<bool> {
    let [r, g, b, _] = crate::appicon::parse_hex_color(hex_rgb)?;
    let luminance = 0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b);
    Ok(luminance > 127.5)
}

// ---------------------------------------------------------------------------
// Apple: asset-catalog entries in a staged catalog copy
// ---------------------------------------------------------------------------

/// Ensure a staged `Assets.xcassets` copy carrying the splash color set and
/// mark image set, and return the resources dir to hand to `actool`.
///
/// `staged_resources` is the env-icon staging dir when that overlay already
/// ran — the splash entries are injected there in place. Otherwise the source
/// catalog is copied to `staging_base/overlay/splash/Resources` first.
pub fn stage_apple_splash_resources(
    staging_base: &Path,
    source_resources_dir: &Path,
    staged_resources: Option<PathBuf>,
    splash: &ResolvedSplash,
) -> Result<PathBuf> {
    let resources_dir = match staged_resources {
        Some(dir) => dir,
        None => {
            let source_xcassets = source_resources_dir.join("Assets.xcassets");
            if !source_xcassets.exists() {
                return Err(anyhow!(
                    "Assets.xcassets not found at {} — required for splash generation",
                    source_xcassets.display()
                ));
            }
            let staging_root = staging_base.join("overlay").join("splash");
            let staging_resources = staging_root.join("Resources");
            if staging_root.exists() {
                fs::remove_dir_all(&staging_root)
                    .with_context(|| format!("Failed to clean {}", staging_root.display()))?;
            }
            copy_dir_recursive(&source_xcassets, &staging_resources.join("Assets.xcassets"))?;
            staging_resources
        }
    };

    inject_apple_splash_assets(&resources_dir.join("Assets.xcassets"), splash)?;
    Ok(resources_dir)
}

/// Loose splash image names in the app bundle. The runtime overlay reads
/// only these, never the asset catalog: `actool` is an external tool that
/// can fail (it needs an installed simulator runtime even for device
/// builds), and the overlay must not go missing when it does. The launch
/// storyboard names the same files, so the OS frame and the overlay draw one
/// picture from one source.
pub const APPLE_BUNDLE_IMAGE: &str = "LingXiaSplash.png";
pub const APPLE_BUNDLE_LANDSCAPE: &str = "LingXiaSplashLandscape.png";
pub const APPLE_BUNDLE_MARK: &str = "LingXiaSplashMark.png";
/// The solid brand ground the launch storyboard stretches under the face.
pub const APPLE_BUNDLE_GROUND: &str = "LingXiaSplashGround.png";
/// The mark again, named `@3x` so the storyboard draws it at the point size
/// the overlay gives it; the overlay's own copy stays where it looks.
pub const APPLE_BUNDLE_LAUNCH_MARK: &str = "LingXiaLaunchMark@3x.png";

impl ResolvedSplash {
    /// Without a mark, take the app icon of `xcassets` for it: no launch storyboard and no
    /// bundle resource can name the icon itself.
    pub fn with_apple_app_icon(mut self, xcassets: &Path) -> Result<Self> {
        if self.mark.is_none()
            && let Some(icon) = apple_app_icon(&xcassets.join("AppIcon.appiconset"))?
        {
            let side = APP_ICON_POINTS * MARK_PX_PER_POINT;
            let mut icon = icon
                .resize_exact(side, side, FilterType::Lanczos3)
                .to_rgba8();
            crate::appicon::apply_rounded_corner_mask(
                &mut icon,
                side as f32 * crate::appicon::DOCK_PLATE_CORNER_RATIO,
            );
            self.mark = Some(DynamicImage::ImageRgba8(icon));
        }
        Ok(self)
    }
}

/// The largest plain icon in the set.
fn apple_app_icon(iconset: &Path) -> Result<Option<DynamicImage>> {
    let Ok(entries) = fs::read_dir(iconset) else {
        return Ok(None);
    };
    let contents = iconset.join("Contents.json");
    let catalog: Option<Value> = if contents.is_file() {
        Some(
            serde_json::from_slice(&fs::read(&contents)?)
                .with_context(|| format!("Failed to parse {}", contents.display()))?,
        )
    } else {
        None
    };
    let mut largest: Option<(u32, PathBuf)> = None;
    for entry in entries {
        let path = entry?.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("png") {
            continue;
        }
        if let Some(catalog) = &catalog
            && !catalog["images"].as_array().is_some_and(|images| {
                images.iter().any(|image| {
                    image.get("appearances").is_none()
                        && image["filename"].as_str() == path.file_name().and_then(|s| s.to_str())
                })
            })
        {
            continue;
        }
        let (width, _) = image::image_dimensions(&path)
            .with_context(|| format!("Failed to read {}", path.display()))?;
        if largest.as_ref().is_none_or(|(most, _)| width > *most) {
            largest = Some((width, path));
        }
    }
    largest
        .map(|(_, path)| {
            image::open(&path).with_context(|| format!("Failed to open {}", path.display()))
        })
        .transpose()
}

/// Copy the splash images into a built `.app` as plain bundle resources.
pub fn install_apple_bundle_images(app_bundle: &Path, splash: &ResolvedSplash) -> Result<()> {
    for (image, name) in [
        (&splash.image, APPLE_BUNDLE_IMAGE),
        (&splash.landscape, APPLE_BUNDLE_LANDSCAPE),
        (&splash.mark, APPLE_BUNDLE_MARK),
    ] {
        if let Some(image) = image {
            save_png(image, &app_bundle.join(name))?;
        }
    }
    Ok(())
}

/// The launch storyboards, compiled once by `assets/apple/launch/compile.sh`.
/// They name only the bundle images above, so one compiled copy serves every
/// app and a build never needs Interface Builder.
static APPLE_LAUNCH_STORYBOARDS: include_dir::Dir<'_> =
    include_dir::include_dir!("$CARGO_MANIFEST_DIR/assets/apple/launch/compiled");

/// The multipliers that stand in `launch.storyboard` for the narrowest and the
/// widest window, width over height, that suits the host's image. Interface
/// Builder reads a multiplier in single precision and stores a double.
const APPLE_LIMITS: [f64; 2] = [0.123_f32 as f64, 0.321_f32 as f64];

/// Which compiled storyboard names exactly the art this splash has.
fn apple_launch_variant(splash: &ResolvedSplash) -> &'static str {
    match (&splash.image, &splash.landscape) {
        (Some(_), Some(_)) => "both",
        (Some(_), None) => "cover",
        (None, Some(_)) => "landscape",
        (None, None) => "icon",
    }
}

/// Give the installed storyboard the limits of this image, so that it chooses as
/// [`Face::choose`] does.
fn set_apple_launch_limits(storyboard: &Path, image: (u32, u32)) -> Result<()> {
    let ratio = f64::from(image.0) / f64::from(image.1);
    let visible = f64::from(MIN_VISIBLE_TENTHS) / 10.0;
    let limits = [ratio * visible, ratio / visible];
    let mut nibs = Vec::new();
    for entry in fs::read_dir(storyboard)? {
        let path = entry?.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("nib") {
            nibs.push((fs::read(&path)?, path));
        }
    }
    // Both places first: a limit may be the same number as the other placeholder.
    let mut places = Vec::new();
    for (placeholder, limit) in APPLE_LIMITS.into_iter().zip(limits) {
        let found: Vec<_> = nibs
            .iter()
            .enumerate()
            .flat_map(|(nib, (bytes, _))| {
                bytes
                    .windows(8)
                    .enumerate()
                    .filter(move |(_, window)| *window == placeholder.to_le_bytes())
                    .map(move |(at, _)| (nib, at))
            })
            .collect();
        let [place] = found[..] else {
            bail!(
                "the launch storyboard has {} places for an image limit, not one",
                found.len()
            );
        };
        places.push((place, limit));
    }
    for ((nib, at), limit) in places {
        nibs[nib].0[at..at + 8].copy_from_slice(&limit.to_le_bytes());
    }
    for (bytes, path) in nibs {
        fs::write(&path, bytes)?;
    }
    Ok(())
}

/// Install the OS launch face into a built `.app`, and point Info.plist at it.
///
/// A storyboard, not the `UILaunchScreen` dictionary. That dictionary has no
/// content mode: `UIImageName` draws the image at its natural *point* size,
/// centred — a 1024x2048 cover lands 2.3x oversized on a phone, and the
/// overlay's aspect-filled copy then snaps it back. Two pictures, one launch.
/// A storyboard pins the art to the edges and fills, which is what the
/// overlay does, and its constraints choose the face by the window as the
/// overlay does. Filling is also what HarmonyOS's start window does with
/// `startWindowBackgroundImageFit: Cover`.
pub fn install_apple_launch_screen(app_bundle: &Path, splash: &ResolvedSplash) -> Result<()> {
    // The light ground; the catalog's image set of the same name adds the dark one.
    save_png(
        &ground_png(&splash.ground.light)?,
        &app_bundle.join(APPLE_BUNDLE_GROUND),
    )?;
    let variant = apple_launch_variant(splash);
    // The storyboard always names the icon; a host with no mark and no app icon gets a clear one.
    save_png(
        splash
            .mark
            .as_ref()
            .unwrap_or(&DynamicImage::new_rgba8(1, 1)),
        &app_bundle.join(APPLE_BUNDLE_LAUNCH_MARK),
    )?;

    let compiled = APPLE_LAUNCH_STORYBOARDS
        .get_dir(format!("{variant}.storyboardc"))
        .with_context(|| format!("the CLI embeds no `{variant}` launch storyboard"))?;
    let dest = app_bundle.join(format!("{APPLE_LAUNCH_STORYBOARD}.storyboardc"));
    if dest.exists() {
        fs::remove_dir_all(&dest)?;
    }
    write_embedded_dir(compiled, compiled.path(), &dest)?;
    if let Some(image) = &splash.image {
        set_apple_launch_limits(&dest, size_of(image))?;
    }

    let path = app_bundle.join("Info.plist");
    let mut info: plist::Dictionary =
        plist::from_file(&path).context("Failed to read Info.plist for the launch face")?;
    info.remove("UILaunchScreen");
    info.insert(
        "UILaunchStoryboardName".into(),
        APPLE_LAUNCH_STORYBOARD.into(),
    );
    plist::to_file_xml(&path, &info).context("Failed to write Info.plist for the launch face")
}

/// A small solid image of `hex_rgb`, which any size stretches to the same picture.
fn ground_png(hex_rgb: &str) -> Result<DynamicImage> {
    const GROUND_PX: u32 = 16;
    let [r, g, b, _] = crate::appicon::parse_hex_color(hex_rgb)?;
    Ok(DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        GROUND_PX,
        GROUND_PX,
        image::Rgb([r, g, b]),
    )))
}

/// Write an embedded directory's files under `dest`, relative to `root`.
fn write_embedded_dir(dir: &include_dir::Dir<'_>, root: &Path, dest: &Path) -> Result<()> {
    fs::create_dir_all(dest)?;
    for file in dir.files() {
        let target = dest.join(file.path().strip_prefix(root)?);
        fs::write(&target, file.contents())
            .with_context(|| format!("Failed to write {}", target.display()))?;
    }
    for sub in dir.dirs() {
        write_embedded_dir(sub, root, &dest.join(sub.path().strip_prefix(root)?))?;
    }
    Ok(())
}

/// Only the ground, light and dark: the colour for the SDK overlay's fallback
/// lookup, and the storyboard's ground image, which the catalog resolves per
/// appearance ahead of the loose light copy. If `actool` fails, the launch
/// keeps the light ground and the app loses only its icon.
fn inject_apple_splash_assets(xcassets_dir: &Path, splash: &ResolvedSplash) -> Result<()> {
    let dark = json!([{"appearance": "luminosity", "value": "dark"}]);
    let colorset_dir = xcassets_dir.join(format!("{APPLE_COLOR_ASSET}.colorset"));
    fs::create_dir_all(&colorset_dir)?;
    let colorset_contents = json!({
        "colors": [
            {"idiom": "universal", "color": apple_color_components(&splash.ground.light)?},
            {
                "idiom": "universal",
                "appearances": dark,
                "color": apple_color_components(&splash.ground.dark)?,
            },
        ],
        "info": {"author": "lingxia", "version": 1},
    });
    fs::write(
        colorset_dir.join("Contents.json"),
        serde_json::to_string_pretty(&colorset_contents)?,
    )?;

    let name = APPLE_BUNDLE_GROUND.trim_end_matches(".png");
    let imageset_dir = xcassets_dir.join(format!("{name}.imageset"));
    fs::create_dir_all(&imageset_dir)?;
    save_png(
        &ground_png(&splash.ground.light)?,
        &imageset_dir.join("light.png"),
    )?;
    save_png(
        &ground_png(&splash.ground.dark)?,
        &imageset_dir.join("dark.png"),
    )?;
    let imageset_contents = json!({
        "images": [
            {"idiom": "universal", "filename": "light.png"},
            {"idiom": "universal", "filename": "dark.png", "appearances": dark},
        ],
        "info": {"author": "lingxia", "version": 1},
    });
    fs::write(
        imageset_dir.join("Contents.json"),
        serde_json::to_string_pretty(&imageset_contents)?,
    )?;
    Ok(())
}

fn apple_color_components(hex_rgb: &str) -> Result<Value> {
    let [r, g, b, _] = crate::appicon::parse_hex_color(hex_rgb)?;
    Ok(json!({
        "color-space": "srgb",
        "components": {
            "red": format!("0x{r:02X}"),
            "green": format!("0x{g:02X}"),
            "blue": format!("0x{b:02X}"),
            "alpha": "1.000",
        },
    }))
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst).with_context(|| format!("Failed to create {}", dst.display()))?;
    for entry in fs::read_dir(src).with_context(|| format!("Failed to read {}", src.display()))? {
        let entry = entry?;
        let path = entry.path();
        let dest = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir_recursive(&path, &dest)?;
        } else {
            fs::copy(&path, &dest).with_context(|| {
                format!("Failed to copy {} -> {}", path.display(), dest.display())
            })?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// HarmonyOS: start-window resources synced into the committed entry module
// ---------------------------------------------------------------------------

/// Harmony renders the start window from committed module resources, so this
/// syncs them in place (same model as the managed AppLinks/ACL syncs): the
/// cover media, the mark, color elements, the start-window profile, and the
/// ability wiring in module.json5. `startWindowIcon` becomes the configured
/// mark; without one it is left to the project.
/// Returns whether anything changed.
pub fn sync_harmony_splash(splash: &ResolvedSplash, harmony_dir: &Path) -> Result<bool> {
    let resources_dir = harmony_dir.join("entry/src/main/resources");
    let mut changed = false;

    changed |= sync_harmony_face(splash, &resources_dir)?;
    // The art stays one face, so the `dark` bucket carries only the ground.
    changed |= clear_harmony_dark_art(&resources_dir)?;
    changed |= upsert_harmony_color(
        &resources_dir.join("dark/element/color.json"),
        HARMONY_COLOR_RES,
        &splash.ground.dark,
    )?;

    // The OS frame carries the launch art itself. It can, because the art is
    // build-time: the frame the OS composes before the process exists and the
    // frame the SDK draws over it are the same picture. That is what removes
    // the handoff — and with it the flat brand frame that reads as a white
    // flash whenever the ground is light.
    let has_image = splash.image.is_some();
    changed |= sync_harmony_profile(&resources_dir, "base", has_image)?;
    // A tablet is held either way and the start window reads no window size, so
    // there it draws the ground alone.
    changed |= if has_image {
        sync_harmony_profile(&resources_dir, "tablet", false)?
    } else {
        remove_if_present(&resources_dir.join("tablet/profile/start_window.json"))?
    };

    // With art, the icon slot is blanked — the same rule Android's system
    // splash follows: the art is the app's real first face, and a mark drawn
    // over it is a second one, which is what an icon flickering before the
    // launch screen actually is.
    changed |= sync_harmony_blank_icon(&resources_dir, splash.has_art())?;
    changed |= sync_harmony_start_window(harmony_dir, splash.has_art(), splash.has_mark())?;
    Ok(changed)
}

/// Take a launch face that an earlier build synced back out of the module, for a
/// host without `splash:`. Returns whether anything changed.
pub fn clear_harmony_splash(harmony_dir: &Path) -> Result<bool> {
    let resources_dir = harmony_dir.join("entry/src/main/resources");
    let mut changed = false;
    for name in [
        HARMONY_IMAGE_RES,
        HARMONY_LANDSCAPE_RES,
        HARMONY_MARK_RES,
        HARMONY_BLANK_RES,
    ] {
        for bucket in ["base", "dark"] {
            changed |=
                remove_if_present(&resources_dir.join(format!("{bucket}/media/{name}.png")))?;
        }
    }
    for bucket in ["base", "tablet"] {
        let profile = resources_dir.join(format!("{bucket}/profile/start_window.json"));
        // A project may have a start window of its own by this name.
        if fs::read_to_string(&profile).is_ok_and(|text| text.contains(HARMONY_COLOR_RES)) {
            changed |= remove_if_present(&profile)?;
        }
    }
    for bucket in ["base", "dark"] {
        let path = resources_dir.join(format!("{bucket}/element/color.json"));
        changed |= remove_harmony_color(&path, HARMONY_COLOR_RES)?;
    }
    changed |= reset_harmony_start_window(harmony_dir)?;
    Ok(changed)
}

/// Give the entry ability the start window a new project has, if it has a generated one.
fn reset_harmony_start_window(harmony_dir: &Path) -> Result<bool> {
    let module_path = harmony_dir.join("entry/src/main/module.json5");
    if !module_path.exists() {
        return Ok(false);
    }
    let mut root = read_harmony_module(&module_path)?;
    let ability = harmony_main_ability(&mut root)?;
    let background = format!("$color:{HARMONY_COLOR_RES}");
    if ability.get("startWindowBackground").and_then(Value::as_str) != Some(background.as_str()) {
        return Ok(false);
    }
    ability.remove("startWindow");
    ability.insert(
        "startWindowBackground".to_string(),
        json!("$color:start_window_background"),
    );
    if let Some(icon) = project_start_icon(ability) {
        ability.insert("startWindowIcon".to_string(), json!(icon));
    }
    write_harmony_module(&module_path, &root)?;
    // Both fields are required, so the colour a new project has must exist.
    let color = harmony_dir.join("entry/src/main/resources/base/element/color.json");
    if !fs::read_to_string(&color).is_ok_and(|text| text.contains("\"start_window_background\"")) {
        upsert_harmony_color(&color, "start_window_background", "#FFFFFF")?;
    }
    Ok(true)
}

/// The ability's icon without a launch face: the app icon if the slot held one of ours.
fn project_start_icon(ability: &serde_json::Map<String, Value>) -> Option<String> {
    let icon = ability.get("startWindowIcon").and_then(Value::as_str)?;
    Some(if icon.starts_with("$media:lingxia_splash_") {
        "$media:startIcon".to_string()
    } else {
        icon.to_string()
    })
}

fn sync_harmony_profile(resources_dir: &Path, bucket: &str, has_image: bool) -> Result<bool> {
    let profile = harmony_start_window_profile(has_image);
    write_if_changed(
        &resources_dir.join(format!("{bucket}/profile/start_window.json")),
        format!("{}\n", serde_json::to_string_pretty(&profile)?).as_bytes(),
    )
}

/// The 1x1 transparent PNG the blanked icon slot points at.
fn sync_harmony_blank_icon(resources_dir: &Path, has_art: bool) -> Result<bool> {
    let path = resources_dir.join(format!("base/media/{HARMONY_BLANK_RES}.png"));
    if !has_art {
        if path.exists() {
            fs::remove_file(&path)?;
            return Ok(true);
        }
        return Ok(false);
    }
    let blank = DynamicImage::new_rgba8(1, 1);
    write_if_changed(&path, &png_bytes(&blank)?)
}

fn harmony_start_window_profile(has_image: bool) -> Value {
    let mut profile = serde_json::Map::from_iter([
        (
            "startWindowBackgroundColor".to_string(),
            json!(format!("$color:{HARMONY_COLOR_RES}")),
        ),
        (
            "startWindowColorModeType".to_string(),
            json!("FOLLOW_SYSTEM"),
        ),
    ]);
    if has_image {
        profile.insert(
            "startWindowBackgroundImage".to_string(),
            json!(format!("$media:{HARMONY_IMAGE_RES}")),
        );
        // The same fit the SDK's own layer uses, so the two frames crop the
        // art identically and the handoff has nothing to move.
        profile.insert("startWindowBackgroundImageFit".to_string(), json!("Cover"));
    }
    Value::Object(profile)
}

/// Write the `base` bucket: the cover the overlay reads, the start window's
/// mark, and the ground colour element.
fn sync_harmony_face(splash: &ResolvedSplash, resources_dir: &Path) -> Result<bool> {
    let mut changed = false;

    // The overlay reads the cover by name as raw bytes and decodes it
    // itself, so density qualifiers never touch it.
    for (art, name) in [
        (&splash.image, HARMONY_IMAGE_RES),
        (&splash.landscape, HARMONY_LANDSCAPE_RES),
    ] {
        let path = resources_dir.join(format!("base/media/{name}.png"));
        changed |= match art {
            Some(art) => write_if_changed(&path, &png_bytes(art)?)?,
            None => remove_if_present(&path)?,
        };
    }

    // The mark ships at its authored pixels: the start window draws icons
    // unscaled, which is exactly what keeps it sharp where a full-bleed
    // image cannot be.
    let mark_path = resources_dir.join(format!("base/media/{HARMONY_MARK_RES}.png"));
    match &splash.mark {
        Some(mark) => changed |= write_if_changed(&mark_path, &png_bytes(mark)?)?,
        None => changed |= remove_if_present(&mark_path)?,
    }

    changed |= upsert_harmony_color(
        &resources_dir.join("base/element/color.json"),
        HARMONY_COLOR_RES,
        &splash.ground.light,
    )?;
    Ok(changed)
}

/// Remove dark art a build left behind, so the art falls back to `base`.
fn clear_harmony_dark_art(resources_dir: &Path) -> Result<bool> {
    let mut changed = false;
    for res in [HARMONY_IMAGE_RES, HARMONY_MARK_RES] {
        changed |= remove_if_present(&resources_dir.join(format!("dark/media/{res}.png")))?;
    }
    Ok(changed)
}

fn remove_if_present(path: &Path) -> Result<bool> {
    if path.exists() {
        fs::remove_file(path)?;
        return Ok(true);
    }
    Ok(false)
}

fn remove_harmony_color(path: &Path, name: &str) -> Result<bool> {
    let Ok(content) = fs::read_to_string(path) else {
        return Ok(false);
    };
    let mut root: Value = serde_json::from_str(&content)
        .with_context(|| format!("Failed to parse {}", path.display()))?;
    let Some(colors) = root.get_mut("color").and_then(Value::as_array_mut) else {
        return Ok(false);
    };
    let before = colors.len();
    colors.retain(|entry| entry.get("name").and_then(Value::as_str) != Some(name));
    if colors.len() == before {
        return Ok(false);
    }
    if colors.is_empty() {
        return remove_if_present(path);
    }
    let serialized = format!("{}\n", serde_json::to_string_pretty(&root)?);
    write_if_changed(path, serialized.as_bytes())
}

/// Insert or update one `{name, value}` entry in a Harmony color.json.
fn upsert_harmony_color(path: &Path, name: &str, value: &str) -> Result<bool> {
    let mut root: Value = if path.exists() {
        let content = fs::read_to_string(path)
            .with_context(|| format!("Failed to read {}", path.display()))?;
        serde_json::from_str(&content)
            .with_context(|| format!("Failed to parse {}", path.display()))?
    } else {
        json!({"color": []})
    };
    let colors = root
        .get_mut("color")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| anyhow!("Invalid {}: missing `color` array", path.display()))?;

    if let Some(entry) = colors
        .iter_mut()
        .find(|entry| entry.get("name").and_then(Value::as_str) == Some(name))
    {
        if entry.get("value").and_then(Value::as_str) == Some(value) {
            return Ok(false);
        }
        entry["value"] = json!(value);
    } else {
        colors.push(json!({"name": name, "value": value}));
    }

    let serialized = format!("{}\n", serde_json::to_string_pretty(&root)?);
    write_if_changed(path, serialized.as_bytes())
}

/// Point the entry ability's start window at the generated profile, keeping
/// the pre-profile fallback fields (color, icon) in agreement with it.
fn sync_harmony_start_window(harmony_dir: &Path, has_art: bool, has_mark: bool) -> Result<bool> {
    let module_path = harmony_dir.join("entry/src/main/module.json5");
    let mut root = read_harmony_module(&module_path)?;
    let ability_obj = harmony_main_ability(&mut root)?;

    let background_ref = format!("$color:{HARMONY_COLOR_RES}");
    let profile_ref = "$profile:start_window";
    let current_icon = ability_obj
        .get("startWindowIcon")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    // Three shapes, one rule: whatever the OS frame draws must be the app's
    // real first face and nothing else. With art there is no icon at all —
    // an icon over the art is a second face, seen as a flicker before the
    // launch screen. Without art the mark is the face. With neither, the icon
    // belongs to the project.
    let wanted_icon = match (has_art, has_mark) {
        (true, _) => Some(format!("$media:{HARMONY_BLANK_RES}")),
        (false, true) => Some(format!("$media:{HARMONY_MARK_RES}")),
        (false, false) => project_start_icon(ability_obj),
    };
    if ability_obj
        .get("startWindowBackground")
        .and_then(Value::as_str)
        == Some(background_ref.as_str())
        && ability_obj.get("startWindow").and_then(Value::as_str) == Some(profile_ref)
        && wanted_icon == current_icon
    {
        return Ok(false);
    }
    ability_obj.insert("startWindowBackground".to_string(), json!(background_ref));
    ability_obj.insert("startWindow".to_string(), json!(profile_ref));
    if let Some(icon) = wanted_icon {
        ability_obj.insert("startWindowIcon".to_string(), json!(icon));
    }

    write_harmony_module(&module_path, &root)?;
    Ok(true)
}

fn read_harmony_module(path: &Path) -> Result<Value> {
    let content =
        fs::read_to_string(path).with_context(|| format!("Failed to read {}", path.display()))?;
    json5::from_str(&content).with_context(|| format!("Failed to parse {}", path.display()))
}

fn write_harmony_module(path: &Path, root: &Value) -> Result<()> {
    let updated = serde_json::to_string_pretty(root).context("Failed to serialize module.json5")?;
    fs::write(path, format!("{updated}\n"))
        .with_context(|| format!("Failed to write {}", path.display()))
}

fn harmony_main_ability(root: &mut Value) -> Result<&mut serde_json::Map<String, Value>> {
    let main_element = root
        .get("module")
        .and_then(|module| module.get("mainElement"))
        .and_then(Value::as_str)
        .map(ToString::to_string);
    root.get_mut("module")
        .and_then(|module| module.get_mut("abilities"))
        .and_then(Value::as_array_mut)
        .ok_or_else(|| anyhow!("Invalid module.json5: `module.abilities` must be an array"))?
        .iter_mut()
        .find(|ability| {
            main_element.is_none()
                || ability.get("name").and_then(Value::as_str) == main_element.as_deref()
        })
        .ok_or_else(|| anyhow!("Invalid module.json5: no main ability found"))?
        .as_object_mut()
        .ok_or_else(|| anyhow!("Invalid module.json5: ability must be an object"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, RgbaImage};

    fn art() -> DynamicImage {
        DynamicImage::ImageRgba8(RgbaImage::new(4, 4))
    }

    fn splash(with_cover: bool) -> ResolvedSplash {
        ResolvedSplash {
            image: with_cover.then(art),
            landscape: None,
            mark: None,
            ground: Ground {
                light: "#130CA2".into(),
                dark: "#0B0B10".into(),
            },
        }
    }

    fn splash_with_mark() -> ResolvedSplash {
        ResolvedSplash {
            image: Some(art()),
            landscape: None,
            mark: Some(art()),
            ground: Ground {
                light: "#F4F2ED".into(),
                dark: "#17181C".into(),
            },
        }
    }

    fn staged_v31(with_cover: bool) -> String {
        let dir = tempfile::tempdir().unwrap();
        stage_android_res(&splash(with_cover), dir.path()).unwrap();
        fs::read_to_string(dir.path().join("values-v31/lingxia_splash.xml")).unwrap()
    }

    /// Both launch frames must be the same picture, so the OS frame carries
    /// the configured art with the fit the SDK's own layer uses.
    #[test]
    fn harmony_start_window_carries_the_launch_art() {
        let profile = harmony_start_window_profile(true);
        assert_eq!(
            profile["startWindowBackgroundImage"].as_str(),
            Some("$media:lingxia_splash")
        );
        assert_eq!(
            profile["startWindowBackgroundImageFit"].as_str(),
            Some("Cover")
        );
    }

    /// A placeholder-only launch has no art to carry, and the ground plus the
    /// mark are the whole face.
    #[test]
    fn harmony_start_window_without_art_is_ground_only() {
        let profile = harmony_start_window_profile(false);
        assert!(profile.get("startWindowBackgroundImage").is_none());
        assert_eq!(
            profile["startWindowBackgroundColor"].as_str(),
            Some("$color:lingxia_splash_background")
        );
    }

    /// The same cases as `LaunchFaceTest` on Android, `LaunchFaceTests` on iOS and
    /// `launch-face.test.mjs` on HarmonyOS.
    #[test]
    fn a_window_chooses_its_face() {
        let image = Some((1024, 2048));
        let squarish = Some((1200, 1600));
        for (window, scale, image, landscape, face) in [
            ((1000, 600), 1.0, image, true, Face::Landscape),
            ((1000, 600), 1.0, image, false, Face::Icon),
            ((600, 1000), 1.0, image, true, Face::Image),
            ((600, 1000), 1.0, image, false, Face::Image),
            ((700, 700), 1.0, image, true, Face::Icon),
            ((1179, 2556), 3.0, image, true, Face::Image),
            ((2556, 1179), 3.0, image, false, Face::Icon),
            ((701, 700), 1.0, image, true, Face::Landscape),
            // An upright window under 600 points shows any image.
            ((1179, 2556), 3.0, squarish, true, Face::Image),
            ((320, 1024), 1.0, image, true, Face::Image),
            ((1799, 2400), 3.0, image, false, Face::Image),
            ((1800, 2400), 3.0, image, false, Face::Icon),
            ((599, 599), 1.0, image, true, Face::Image),
            // Exactly 70 %, then just under it, at either side.
            ((1000, 1400), 1.0, image, true, Face::Image),
            ((2000, 2800), 3.0, image, true, Face::Image),
            ((1001, 1400), 1.0, image, true, Face::Icon),
            ((700, 2000), 1.0, image, true, Face::Image),
            ((699, 2000), 1.0, image, true, Face::Icon),
            ((1179, 2556), 3.0, None, true, Face::Icon),
            ((2556, 1179), 3.0, None, true, Face::Landscape),
            ((1179, 2556), 3.0, None, false, Face::Icon),
        ] {
            assert_eq!(
                Face::choose(window, scale, image, landscape),
                face,
                "{window:?} {scale} {image:?} {landscape}"
            );
        }
    }

    fn picture(width: u32, height: u32, color: [u8; 3]) -> DynamicImage {
        let [r, g, b] = color;
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(
            width,
            height,
            image::Rgba([r, g, b, 255]),
        ))
    }

    fn resolve(image: Option<(u32, u32)>, landscape: Option<(u32, u32)>) -> Result<ResolvedSplash> {
        let dir = tempfile::tempdir().unwrap();
        let save = |size: Option<(u32, u32)>, name: &str| {
            size.map(|(width, height)| {
                picture(width, height, [14, 77, 74])
                    .save(dir.path().join(name))
                    .unwrap();
                name.to_string()
            })
        };
        let config = SplashConfig {
            image: save(image, "image.png"),
            landscape_image: save(landscape, "landscape.png"),
            mark: None,
            min_duration: None,
        };
        ResolvedSplash::resolve(dir.path(), &config, None)
    }

    #[test]
    fn an_image_the_wrong_way_round_is_an_error() {
        let message = |result: Result<ResolvedSplash>| result.err().unwrap().to_string();
        assert!(message(resolve(Some((20, 10)), None)).contains("splash.image is 20x10"));
        assert!(
            message(resolve(Some((10, 20)), Some((10, 20))))
                .contains("splash.landscapeImage is 10x20")
        );
        assert!(resolve(Some((10, 20)), Some((20, 10))).is_ok());
        assert!(resolve(Some((10, 10)), Some((10, 10))).is_ok());
        // The landscape image alone gives the ground too.
        assert_eq!(
            resolve(None, Some((20, 10))).unwrap().ground().light,
            "#0E4D4A"
        );
    }

    #[test]
    fn tablet_diagnostics_name_the_window_and_the_fix() {
        let edges = [None, None];
        let image = Some((9, 16));
        assert!(diagnostics(image, true, None, &edges).is_empty());
        let sideways = diagnostics(image, false, None, &edges);
        assert_eq!(sideways.len(), 1);
        assert!(sideways[0].contains("Note:") && !sideways[0].contains("Warning:"));
        assert!(sideways[0].contains("1024x768") && sideways[0].contains("splash.landscapeImage"));
        assert!(sideways[0].contains("the app icon"));

        let tall = Some((1, 2));
        let upright = diagnostics(tall, true, Some(96), &edges);
        assert_eq!(upright.len(), 1);
        assert!(upright[0].contains("Warning:") && upright[0].contains("768x1024"));
        assert!(upright[0].contains("splash.mark") && upright[0].contains("9:16"));
        let both = diagnostics(tall, false, None, &edges);
        assert_eq!(both.len(), 1);
        assert!(both[0].contains("768x1024") && both[0].contains("1024x768"));
    }

    #[test]
    fn warnings_for_mismatched_edges_and_large_marks() {
        let warned = |image: Option<&DynamicImage>,
                      landscape: Option<&DynamicImage>,
                      mark: Option<&DynamicImage>| {
            let edges = [image, landscape].map(|art| art.and_then(edge_color));
            let points = mark.map(|mark| trim_mark(mark).unwrap().1);
            diagnostics(image.map(size_of), landscape.is_some(), points, &edges)
        };
        let dark = picture(90, 160, [14, 77, 74]);
        let wide = picture(200, 100, [20, 80, 74]);
        let white = picture(200, 100, [255, 255, 255]);
        let mark = picture(576, 300, [1, 2, 3]);
        assert!(warned(Some(&dark), Some(&wide), Some(&mark)).is_empty());
        assert!(warned(None, None, None).is_empty());

        let flash = warned(Some(&dark), Some(&white), None);
        assert!(flash.len() == 1 && flash[0].contains("#FFFFFF"));

        let large = picture(577, 300, [1, 2, 3]);
        assert!(warned(None, None, Some(&large))[0].contains("193 points"));
        // An empty margin takes no room.
        let mut roomy = RgbaImage::new(900, 900);
        roomy.put_pixel(450, 450, image::Rgba([255, 0, 0, 255]));
        assert!(warned(None, None, Some(&DynamicImage::ImageRgba8(roomy))).is_empty());
    }

    /// Every set of art has a storyboard, and one with an upright image takes its limits.
    #[test]
    fn launch_storyboard_names_the_art_there_is() {
        for (image, landscape, variant) in [
            (true, true, "both"),
            (true, false, "cover"),
            (false, true, "landscape"),
            (false, false, "icon"),
        ] {
            let mut face = splash(false);
            face.image = image.then(|| picture(100, 200, [1, 2, 3]));
            face.landscape = landscape.then(|| picture(200, 100, [1, 2, 3]));
            assert_eq!(apple_launch_variant(&face), variant);

            let dir = tempfile::tempdir().unwrap();
            plist::to_file_xml(dir.path().join("Info.plist"), &plist::Dictionary::new()).unwrap();
            install_apple_launch_screen(dir.path(), &face).unwrap();
            let storyboard = dir
                .path()
                .join(format!("{APPLE_LAUNCH_STORYBOARD}.storyboardc"));
            let mut bytes = Vec::new();
            for file in fs::read_dir(storyboard).unwrap() {
                bytes.extend(fs::read(file.unwrap().path()).unwrap());
            }
            let has = |needle: &[u8]| bytes.windows(needle.len()).any(|window| window == needle);
            assert!(has(b"LingXiaLaunchMark"));
            assert_eq!(has(b"LingXiaSplashLandscape"), landscape);
            for limit in [0.5_f64 * 0.7, 0.5 / 0.7] {
                assert_eq!(has(&limit.to_le_bytes()), image);
            }
            for placeholder in APPLE_LIMITS {
                assert!(!has(&placeholder.to_le_bytes()));
            }
        }
    }

    /// A limit that equals the other placeholder is written once and not replaced again.
    #[test]
    fn storyboard_limits_go_to_their_own_places() {
        let dir = tempfile::tempdir().unwrap();
        let nib = dir.path().join("view.nib");
        let [narrowest, widest] = APPLE_LIMITS.map(f64::to_le_bytes);
        fs::write(&nib, [&narrowest[..], b"between", &widest[..]].concat()).unwrap();
        // 0.7 of this ratio is as near the second placeholder as pixels get.
        let image = (1_078_560, 2_352_000);
        set_apple_launch_limits(dir.path(), image).unwrap();
        let ratio = f64::from(image.0) / f64::from(image.1);
        let limits = [ratio * 0.7, ratio / 0.7].map(f64::to_le_bytes);
        assert_eq!(
            fs::read(&nib).unwrap(),
            [&limits[0][..], b"between", &limits[1][..]].concat()
        );
        // Nothing is written unless both places are there.
        fs::write(&nib, widest).unwrap();
        assert!(set_apple_launch_limits(dir.path(), image).is_err());
        assert_eq!(fs::read(&nib).unwrap(), widest);
    }

    #[test]
    fn a_mark_loses_its_clear_margin_and_keeps_its_middle() {
        // Ink from 10 to 29 across and 40 to 49 down: nearer the left and the lower half.
        let mut mark = RgbaImage::new(100, 60);
        for (x, y) in [(10, 40), (29, 49)] {
            mark.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
        }
        let (trimmed, points) = trim_mark(&DynamicImage::ImageRgba8(mark)).unwrap();
        assert_eq!(points, 7);
        let trimmed = trimmed.to_rgba8();
        assert_eq!(trimmed.dimensions(), (80, 40));
        assert_eq!(trimmed.get_pixel(0, 30).0[3], 255);

        let mut roomy = RgbaImage::new(6144, 6144);
        for side in [3000, 3143] {
            roomy.put_pixel(side, side, image::Rgba([255, 0, 0, 255]));
        }
        let (small, points) = trim_mark(&DynamicImage::ImageRgba8(roomy)).unwrap();
        assert_eq!(points, 48);
        assert_eq!((small.width(), small.height()), (144, 144));

        assert!(trim_mark(&picture(1024, 10, [1, 2, 3])).is_ok());
        let error = trim_mark(&picture(1025, 10, [1, 2, 3])).err().unwrap();
        assert!(error.to_string().contains("1025x10"), "{error}");
        assert!(trim_mark(&DynamicImage::new_rgba8(4, 4)).is_err());
    }

    #[test]
    fn apple_icon_skips_appearance_variants() {
        let dir = tempfile::tempdir().unwrap();
        for (name, side) in [("plain.png", 40), ("dark.png", 80), ("tinted.png", 80)] {
            picture(side, side, [1, 2, 3])
                .save(dir.path().join(name))
                .unwrap();
        }
        fs::write(
            dir.path().join("Contents.json"),
            json!({"images": [
                {"filename": "dark.png", "appearances": [{"appearance": "luminosity", "value": "dark"}]},
                {"filename": "tinted.png", "appearances": [{"appearance": "luminosity", "value": "tinted"}]},
                {"filename": "plain.png"}
            ]})
            .to_string(),
        )
        .unwrap();
        assert_eq!(apple_app_icon(dir.path()).unwrap().unwrap().width(), 40);
    }

    /// The largest icon of the catalog stands in for a mark, rounded, and a mark wins over it.
    #[test]
    fn the_app_icon_stands_in_for_a_mark_on_ios() {
        let dir = tempfile::tempdir().unwrap();
        let iconset = dir.path().join("AppIcon.appiconset");
        fs::create_dir_all(&iconset).unwrap();
        picture(40, 40, [255, 0, 0])
            .save(iconset.join("small.png"))
            .unwrap();
        picture(400, 400, [0, 0, 255])
            .save(iconset.join("large.png"))
            .unwrap();

        let icon = splash(true).with_apple_app_icon(dir.path()).unwrap();
        let icon = icon.mark.unwrap().to_rgba8();
        assert_eq!(icon.dimensions(), (288, 288));
        assert_eq!(icon.get_pixel(144, 144).0, [0, 0, 255, 255]);
        assert_eq!(icon.get_pixel(0, 0).0[3], 0);

        let marked = splash_with_mark().with_apple_app_icon(dir.path()).unwrap();
        assert_eq!(marked.mark.unwrap().width(), 4);
    }

    #[test]
    fn android_stages_both_images_and_the_mark() {
        let dir = tempfile::tempdir().unwrap();
        let mut face = splash_with_mark();
        face.landscape = Some(art());
        stage_android_res(&face, dir.path()).unwrap();
        for file in [
            "drawable-nodpi/lingxia_splash_image.png",
            "drawable-nodpi/lingxia_splash_landscape.png",
            "drawable-xxhdpi/lingxia_splash_mark.png",
        ] {
            assert!(dir.path().join(file).is_file(), "{file}");
        }
    }

    /// A phone's start window draws the image; a tablet's, which cannot know the window, the
    /// ground. What a build no longer has goes away.
    #[test]
    fn harmony_start_window_draws_art_only_on_a_phone() {
        let dir = tempfile::tempdir().unwrap();
        let resources = dir.path().join("entry/src/main/resources");
        fs::create_dir_all(&resources).unwrap();
        let module = dir.path().join("entry/src/main/module.json5");
        fs::write(
            &module,
            r#"{"module": {"mainElement": "Entry", "abilities": [{"name": "Entry"}]}}"#,
        )
        .unwrap();
        let profile = |bucket: &str| {
            fs::read_to_string(resources.join(format!("{bucket}/profile/start_window.json")))
        };
        let landscape = resources.join("base/media/lingxia_splash_landscape.png");

        let mut face = splash(false);
        face.image = Some(picture(100, 200, [1, 2, 3]));
        face.landscape = Some(picture(200, 100, [1, 2, 3]));
        sync_harmony_splash(&face, dir.path()).unwrap();
        assert!(profile("base").unwrap().contains("$media:lingxia_splash"));
        assert!(!profile("tablet").unwrap().contains("$media"));
        assert!(landscape.is_file());
        assert!(!sync_harmony_splash(&face, dir.path()).unwrap());

        sync_harmony_splash(&splash(false), dir.path()).unwrap();
        assert!(profile("tablet").is_err());
        assert!(!landscape.exists());
        assert!(
            fs::read_to_string(&module)
                .unwrap()
                .contains("$media:startIcon")
        );
    }

    /// No Interface Builder: the compiled storyboard is copied in, with the
    /// images it names.
    #[test]
    fn launch_screen_installs_the_precompiled_storyboard() {
        let dir = tempfile::tempdir().unwrap();
        plist::to_file_xml(dir.path().join("Info.plist"), &plist::Dictionary::new()).unwrap();
        let mut mark_only = splash_with_mark();
        mark_only.image = None;

        install_apple_launch_screen(dir.path(), &mark_only).unwrap();

        let storyboard = dir
            .path()
            .join(format!("{APPLE_LAUNCH_STORYBOARD}.storyboardc"));
        assert!(fs::read_dir(&storyboard).unwrap().next().is_some());
        assert!(dir.path().join(APPLE_BUNDLE_GROUND).is_file());
        assert!(dir.path().join(APPLE_BUNDLE_LAUNCH_MARK).is_file());
        let info: plist::Dictionary = plist::from_file(dir.path().join("Info.plist")).unwrap();
        assert_eq!(
            info["UILaunchStoryboardName"].as_string(),
            Some(APPLE_LAUNCH_STORYBOARD)
        );
        assert!(!info.contains_key("UILaunchScreen"));
    }

    #[test]
    fn cover_blanks_the_api31_icon_slot() {
        assert!(staged_v31(true).contains(
            "<item name=\"android:windowSplashScreenAnimatedIcon\">@android:color/transparent</item>"
        ));
    }

    /// Without a cover there is no second face to avoid, and a blanked slot
    /// would leave the launch showing nothing at all until the home page
    /// renders. The slot is left to the platform so it draws the launcher
    /// icon and keeps the zoom morph.
    #[test]
    fn placeholder_only_launch_keeps_the_real_app_icon() {
        assert!(!staged_v31(false).contains("windowSplashScreenAnimatedIcon"));
    }

    /// Either way the beat is the configured brand colour, never a white flash.
    #[test]
    fn both_shapes_paint_the_configured_background() {
        for with_cover in [true, false] {
            let xml = staged_v31(with_cover);
            assert!(xml.contains(&format!(
                "<item name=\"android:windowSplashScreenBackground\">@color/{ANDROID_COLOR_RES}</item>"
            )));
        }
    }

    /// The launch frame owns the system bars: both are painted the ground and
    /// the icon lightness follows it, so the OS splash's exit never reveals a
    /// black strip the home activity has to clean up.
    #[test]
    fn system_bars_carry_the_ground() {
        let dir = tempfile::tempdir().unwrap();
        stage_android_res(&splash_with_mark(), dir.path()).unwrap();

        for file in ["values/lingxia_splash.xml", "values-v31/lingxia_splash.xml"] {
            let xml = fs::read_to_string(dir.path().join(file)).unwrap();
            assert!(
                xml.contains(&format!(
                    "<item name=\"android:statusBarColor\">@color/{ANDROID_COLOR_RES}</item>"
                )),
                "{file} must colour the status bar"
            );
            assert!(
                xml.contains(&format!(
                    "<item name=\"android:windowLightNavigationBar\">@bool/{ANDROID_LIGHT_BARS_RES}</item>"
                )),
                "{file} must key icon lightness off the bool"
            );
        }
        // A light ground wants dark icons over it.
        let values = fs::read_to_string(dir.path().join("values/lingxia_splash.xml")).unwrap();
        assert!(values.contains(&format!(
            "<bool name=\"{ANDROID_LIGHT_BARS_RES}\">true</bool>"
        )));
    }

    /// The ground follows the appearance through `values-night`, values only:
    /// a second style declaration would be a duplicate, which AGP rejects.
    #[test]
    fn android_night_bucket_carries_only_the_dark_ground() {
        let dir = tempfile::tempdir().unwrap();
        stage_android_res(&splash_with_mark(), dir.path()).unwrap();

        let night = fs::read_to_string(dir.path().join("values-night/lingxia_splash.xml")).unwrap();
        assert!(night.contains(&format!(
            "<color name=\"{ANDROID_COLOR_RES}\">#17181C</color>"
        )));
        assert!(night.contains(&format!(
            "<bool name=\"{ANDROID_LIGHT_BARS_RES}\">false</bool>"
        )));
        assert!(!night.contains("<style"));
        assert!(!dir.path().join("drawable-night-nodpi").exists());
    }

    /// The catalog resolves the ground per appearance: the colour, and the image the storyboard names.
    #[test]
    fn apple_catalog_carries_both_grounds() {
        let dir = tempfile::tempdir().unwrap();
        inject_apple_splash_assets(dir.path(), &splash_with_mark()).unwrap();

        let read = |path: &str| -> Value {
            serde_json::from_str(&fs::read_to_string(dir.path().join(path)).unwrap()).unwrap()
        };
        let colors = read(&format!("{APPLE_COLOR_ASSET}.colorset/Contents.json"));
        assert_eq!(colors["colors"][0]["color"]["components"]["red"], "0xF4");
        assert_eq!(colors["colors"][1]["appearances"][0]["value"], "dark");
        assert_eq!(colors["colors"][1]["color"]["components"]["red"], "0x17");
        let images = read("LingXiaSplashGround.imageset/Contents.json");
        assert_eq!(images["images"][1]["appearances"][0]["value"], "dark");
        assert!(
            dir.path()
                .join("LingXiaSplashGround.imageset/dark.png")
                .is_file()
        );
    }

    /// Harmony's `dark` bucket gets the dark ground and no art, so the art falls back to `base`.
    #[test]
    fn harmony_dark_bucket_carries_only_the_ground() {
        let dir = tempfile::tempdir().unwrap();
        let resources = dir.path().join("entry/src/main/resources");
        fs::create_dir_all(resources.join("dark/media")).unwrap();
        fs::write(
            resources.join(format!("dark/media/{HARMONY_IMAGE_RES}.png")),
            b"x",
        )
        .unwrap();
        fs::write(
            dir.path().join("entry/src/main/module.json5"),
            r#"{"module": {"mainElement": "Entry", "abilities": [{"name": "Entry"}]}}"#,
        )
        .unwrap();

        assert!(sync_harmony_splash(&splash_with_mark(), dir.path()).unwrap());

        let color = |bucket: &str| -> Value {
            let path = resources.join(format!("{bucket}/element/color.json"));
            serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
        };
        assert_eq!(color("base")["color"][0]["value"], "#F4F2ED");
        assert_eq!(color("dark")["color"][0]["value"], "#17181C");
        assert!(
            !resources
                .join(format!("dark/media/{HARMONY_IMAGE_RES}.png"))
                .exists()
        );
    }

    /// A host that drops `splash:` gets a new project's start window back, and keeps its own.
    #[test]
    fn harmony_without_splash_loses_the_generated_face() {
        let dir = tempfile::tempdir().unwrap();
        let resources = dir.path().join("entry/src/main/resources");
        fs::create_dir_all(resources.join("base/element")).unwrap();
        let module = dir.path().join("entry/src/main/module.json5");
        fs::write(
            &module,
            r#"{"module": {"mainElement": "Entry", "abilities": [{"name": "Entry",
                "startWindowIcon": "$media:startIcon",
                "startWindowBackground": "$color:start_window_background"}]}}"#,
        )
        .unwrap();
        let color = resources.join("base/element/color.json");
        fs::write(
            &color,
            r##"{"color": [{"name": "start_window_background", "value": "#123456"}]}"##,
        )
        .unwrap();
        let before = fs::read_to_string(&module).unwrap();
        assert!(!clear_harmony_splash(dir.path()).unwrap());
        assert_eq!(fs::read_to_string(&module).unwrap(), before);

        let mut face = splash_with_mark();
        face.landscape = Some(art());
        sync_harmony_splash(&face, dir.path()).unwrap();
        assert!(clear_harmony_splash(dir.path()).unwrap());

        let after: Value = json5::from_str(&fs::read_to_string(&module).unwrap()).unwrap();
        assert_eq!(after, json5::from_str::<Value>(&before).unwrap());
        assert!(fs::read_to_string(&color).unwrap().contains("#123456"));
        let mut left = vec![resources];
        while let Some(path) = left.pop() {
            if path.is_dir() {
                left.extend(
                    fs::read_dir(path)
                        .unwrap()
                        .map(|entry| entry.unwrap().path()),
                );
            } else {
                assert!(!path.to_string_lossy().contains("splash"), "{path:?}");
                assert!(!path.ends_with("start_window.json"), "{path:?}");
                assert!(
                    !fs::read_to_string(&path)
                        .unwrap()
                        .contains("lingxia_splash")
                );
            }
        }
        assert!(!clear_harmony_splash(dir.path()).unwrap());
    }

    /// Without `themes/`, the ground is the built-in theme's canvas, and dark differs from light.
    #[test]
    fn the_ground_is_the_host_theme_canvas() {
        let dir = tempfile::tempdir().unwrap();
        let built_in = host_ground(dir.path(), None).unwrap();
        assert_ne!(built_in.light, built_in.dark);

        fs::create_dir_all(dir.path().join(crate::theme::HOST_THEMES_DIR)).unwrap();
        fs::write(
            dir.path().join("themes/brand.json"),
            r##"{ "colors": { "canvas": { "light": "#faf6f0" } } }"##,
        )
        .unwrap();
        let ground = host_ground(dir.path(), Some("brand")).unwrap();
        assert_eq!(ground.light.to_lowercase(), "#faf6f0");
        assert_eq!(ground.dark, built_in.dark);
        assert!(host_ground(dir.path(), Some("missing")).is_err());
    }

    /// The ground is the art's border: mostly teal with a lighter vignette and a stray pixel.
    #[test]
    fn the_ground_of_art_is_its_dominant_edge_colour() {
        let mut art = RgbaImage::from_pixel(100, 200, image::Rgba([0x0E, 0x4D, 0x4A, 255]));
        for x in 0..20 {
            art.put_pixel(x, 0, image::Rgba([0xF0, 0xF0, 0xF0, 255]));
        }
        art.put_pixel(50, 100, image::Rgba([255, 0, 0, 255]));
        assert_eq!(
            edge_color(&DynamicImage::ImageRgba8(art)).as_deref(),
            Some("#0E4D4A")
        );
        let clear = RgbaImage::new(10, 10);
        assert_eq!(edge_color(&DynamicImage::ImageRgba8(clear)), None);
    }

    /// With art the ground is the art's edge in both appearances; without, the theme's canvas.
    #[test]
    fn art_sets_the_ground_in_both_appearances() {
        let dir = tempfile::tempdir().unwrap();
        let teal = RgbaImage::from_pixel(8, 8, image::Rgba([0x0E, 0x4D, 0x4A, 255]));
        teal.save(dir.path().join("splash.png")).unwrap();
        let config = |image: Option<&str>| SplashConfig {
            image: image.map(str::to_owned),
            landscape_image: None,
            mark: None,
            min_duration: None,
        };
        let with_art =
            ResolvedSplash::resolve(dir.path(), &config(Some("splash.png")), None).unwrap();
        assert_eq!(
            with_art.ground(),
            &Ground {
                light: "#0E4D4A".into(),
                dark: "#0E4D4A".into()
            }
        );
        let bare = ResolvedSplash::resolve(dir.path(), &config(None), None).unwrap();
        assert_eq!(bare.ground(), &host_ground(dir.path(), None).unwrap());
    }
}
