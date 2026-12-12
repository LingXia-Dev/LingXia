//! In-process Tailwind CSS v4 compiler powered by `rong`.
//!
//! Embeds the zero-dependency pure-JS `tailwindcss@4.3.3` bundle (`dist/lib.js`) and
//! `theme.css` directly into `lingxia-cli`, removing the external Node.js requirement for
//! Tailwind utility compilation and design-system class listing.

#![cfg_attr(not(test), allow(dead_code))]

use super::engine::{JSContext, JSFunc, JSRuntime};
use anyhow::{Context, Result, anyhow, bail};
use rong::{JSResult, Source};
use serde::Deserialize;
use std::sync::Arc;

/// Pinned pure-JS `tailwindcss@4.3.3` CJS bundle (0 `require()` calls).
const TAILWIND_LIB_JS: &str = include_str!("../../../assets/tailwindcss/lib.js");
/// Pinned `tailwindcss@4.3.3` default `theme.css`.
pub(crate) const TAILWIND_THEME_CSS: &str = include_str!("../../../assets/tailwindcss/theme.css");

const HOST_HARNESS_JS: &str = r#"
(() => {
  const compilers = new Map();
  const MAX_CACHE = 8;

  function makeOptions() {
    return {
      async loadStylesheet(id, base) {
        if (id === 'tailwindcss/theme.css' || id === 'theme.css') {
          return { path: id, base: base || '', content: globalThis.__twDefaultTheme };
        }
        if (typeof globalThis.__twLoadStylesheet === 'function') {
          const raw = globalThis.__twLoadStylesheet(String(id), String(base || ''));
          if (raw) {
            return JSON.parse(raw);
          }
        }
        throw new Error(`Cannot load stylesheet: ${id}`);
      },
    };
  }

  function getCompiler(css) {
    let entry = compilers.get(css);
    if (!entry) {
      entry = globalThis.__tw.compile(css, makeOptions());
      entry.catch(() => compilers.delete(css));
      if (compilers.size >= MAX_CACHE) {
        compilers.delete(compilers.keys().next().value);
      }
      compilers.set(css, entry);
    }
    return entry;
  }

  globalThis.__twHost = {
    isWarm(css) {
      return compilers.has(css);
    },
    startBuild(css, candidatesJson) {
      globalThis.__twResult = null;
      const candidates = JSON.parse(candidatesJson);
      getCompiler(css)
        .then(compiler => {
          const out = compiler.build(candidates);
          globalThis.__twResult = JSON.stringify({ ok: true, css: out });
        })
        .catch(err => {
          globalThis.__twResult = JSON.stringify({
            ok: false,
            error: String(err && (err.stack || err.message || err)),
          });
        });
    },
    startClassList(css) {
      globalThis.__twResult = null;
      globalThis.__tw.__unstable__loadDesignSystem(css, makeOptions())
        .then(system => {
          const classes = system.getClassList().map(([name]) => name);
          globalThis.__twResult = JSON.stringify({ ok: true, classes });
        })
        .catch(err => {
          globalThis.__twResult = JSON.stringify({
            ok: false,
            error: String(err && (err.stack || err.message || err)),
          });
        });
    },
  };
})();
"#;

#[derive(Deserialize)]
struct BuildResponse {
    ok: bool,
    #[serde(default)]
    css: String,
    #[serde(default)]
    error: String,
}

#[derive(Deserialize)]
struct ClassListResponse {
    ok: bool,
    #[serde(default)]
    classes: Vec<String>,
    #[serde(default)]
    error: String,
}

/// Optional host callback for `@import` stylesheets encountered inside Tailwind CSS input.
/// Given `(id, base)`, returns `Ok(Some((resolved_path, resolved_base, content)))`.
pub(crate) type StylesheetLoader =
    Arc<dyn Fn(&str, &str) -> Result<Option<(String, String, String)>> + Send + Sync>;

/// Reusable JavaScript instance running `tailwindcss@4.3.3` with a warm per-theme compiler cache.
pub(crate) struct TailwindEngine {
    runtime: JSRuntime,
    context: JSContext,
}

impl TailwindEngine {
    /// Boots JavaScript and evaluates the embedded `tailwindcss@4.3.3` bundle once.
    pub(crate) fn new(loader: Option<StylesheetLoader>) -> Result<Self> {
        let (runtime, context) = super::engine::runtime();

        // Install default theme.css as a global string so JS never has to re-parse it via JSON.
        let global = context.global();
        global
            .set("__twDefaultTheme", TAILWIND_THEME_CSS)
            .map_err(|e| anyhow!("failed to set __twDefaultTheme: {e:?}"))?;

        if let Some(loader) = loader {
            let func = JSFunc::new(
                &context,
                move |id: String, base: String| -> JSResult<String> {
                    match loader(&id, &base) {
                        Ok(Some((path, new_base, content))) => Ok(serde_json::json!({
                            "path": path,
                            "base": new_base,
                            "content": content,
                        })
                        .to_string()),
                        Ok(None) => Ok(String::new()),
                        Err(err) => Err(rong::HostError::new(
                            rong::error::E_INTERNAL,
                            format!("loadStylesheet({id}) failed: {err}"),
                        )
                        .into()),
                    }
                },
            )
            .map_err(|e| anyhow!("failed to register __twLoadStylesheet: {e:?}"))?;
            global
                .set("__twLoadStylesheet", func)
                .map_err(|e| anyhow!("failed to bind __twLoadStylesheet: {e:?}"))?;
        }

        let bootstrap = format!(
            "var __tw_module = {{ exports: {{}} }};\n\
             (function(module, exports) {{\n{TAILWIND_LIB_JS}\n}})(__tw_module, __tw_module.exports);\n\
             globalThis.__tw = __tw_module.exports;\n"
        );
        context
            .eval::<()>(Source::from_bytes(bootstrap))
            .map_err(|e| anyhow!("failed to evaluate tailwindcss bundle in JavaScript: {e:?}"))?;
        context
            .eval::<()>(Source::from_bytes(HOST_HARNESS_JS))
            .map_err(|e| anyhow!("failed to evaluate tailwindcss host harness: {e:?}"))?;

        Ok(Self { runtime, context })
    }

    /// Returns whether `full_css` already has a compiled Tailwind design system in cache.
    pub(crate) fn is_warm(&self, full_css: &str) -> Result<bool> {
        let global = self.context.global();
        global
            .set("__twArgCss", full_css)
            .map_err(|e| anyhow!("failed to set __twArgCss: {e:?}"))?;
        self.context
            .eval::<bool>(Source::from_bytes(
                "globalThis.__twHost.isWarm(globalThis.__twArgCss)",
            ))
            .map_err(|e| anyhow!("isWarm failed: {e:?}"))
    }

    /// Compiles `full_css` (cached per identical `full_css`) and builds CSS for `candidates`.
    pub(crate) fn compile_css(&self, full_css: &str, candidates: &[&str]) -> Result<String> {
        let candidates_json =
            serde_json::to_string(candidates).context("serialize tailwind candidates")?;
        let global = self.context.global();
        global
            .set("__twArgCss", full_css)
            .map_err(|e| anyhow!("failed to set __twArgCss: {e:?}"))?;
        global
            .set("__twArgCandidates", candidates_json.as_str())
            .map_err(|e| anyhow!("failed to set __twArgCandidates: {e:?}"))?;

        self.context
            .eval::<()>(Source::from_bytes(
                "globalThis.__twHost.startBuild(globalThis.__twArgCss, globalThis.__twArgCandidates);",
            ))
            .map_err(|e| anyhow!("startBuild failed: {e:?}"))?;

        let raw = self.drain_result()?;
        let response: BuildResponse =
            serde_json::from_str(&raw).context("parse tailwind build response")?;
        if !response.ok {
            bail!("Tailwind CSS compile failed:\n{}", response.error);
        }
        Ok(response.css)
    }

    /// Loads the Tailwind design system for `full_css` and returns all known utility class names
    /// (used for typo suggestions).
    pub(crate) fn load_class_list(&self, full_css: &str) -> Result<Vec<String>> {
        let global = self.context.global();
        global
            .set("__twArgCss", full_css)
            .map_err(|e| anyhow!("failed to set __twArgCss: {e:?}"))?;

        self.context
            .eval::<()>(Source::from_bytes(
                "globalThis.__twHost.startClassList(globalThis.__twArgCss);",
            ))
            .map_err(|e| anyhow!("startClassList failed: {e:?}"))?;

        let raw = self.drain_result()?;
        let response: ClassListResponse =
            serde_json::from_str(&raw).context("parse tailwind class list response")?;
        if !response.ok {
            bail!("Tailwind design system load failed:\n{}", response.error);
        }
        Ok(response.classes)
    }

    fn drain_result(&self) -> Result<String> {
        for _ in 0..1024 {
            let _ = self.runtime.run_pending_jobs();
            let done: bool = self
                .context
                .eval(Source::from_bytes("globalThis.__twResult !== null"))
                .map_err(|e| anyhow!("check __twResult failed: {e:?}"))?;
            if done {
                return self
                    .context
                    .eval::<String>(Source::from_bytes("globalThis.__twResult"))
                    .map_err(|e| anyhow!("read __twResult failed: {e:?}"));
            }
        }
        bail!("Tailwind CSS promise did not settle after draining JavaScript pending jobs")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// Real LingXia `viewExtensions`, representative `roleTheme`, and `scaleTheme` matching
    /// `packages/lingxia-view/compiler/tailwind.mjs`.
    fn lingxia_full_css() -> String {
        let view_extensions = r#"
@custom-variant exit (&:where(.lx-exit));
@custom-variant side-top (&:where(.lx-side-top));
@custom-variant side-bottom (&:where(.lx-side-bottom));
@custom-variant side-start (&:where(.lx-side-start));
@custom-variant side-end (&:where(.lx-side-end));
@custom-variant regular (&:where(.lx-regular));
@custom-variant track (&::-lx-track);
@custom-variant range (&::-lx-range);
@custom-variant secondary (&::-lx-secondary);
@custom-variant thumb (&::-lx-thumb);
@theme {
  --font-sans: sans-serif;
  --font-serif: serif;
  --font-mono: monospace;
  --ease-spring: spring(0);
  --ease-spring-bouncy: spring(0.25);
}
@utility touch-target-none {
  --lx-touch-target: none;
}
@utility touch-target-auto {
  --lx-touch-target: auto;
}
@utility text-scale-none {
  --lx-text-scale-max: 1;
}
@utility text-scale-max-* {
  --lx-text-scale-max: --value(number, [number]);
}
@utility transition-layout {
  --lx-transition-layout: 1;
  transition-timing-function: var(--tw-ease, var(--default-transition-timing-function));
  transition-duration: var(--tw-duration, var(--default-transition-duration));
}
@utility transition-size {
  --lx-transition-size: 1;
  transition-timing-function: var(--tw-ease, var(--default-transition-timing-function));
  transition-duration: var(--tw-duration, var(--default-transition-duration));
}
"#;
        let role_theme = r#"
@theme inline {
  --color-canvas: role(canvas);
  --color-surface: role(surface);
  --color-text: role(text);
  --color-muted: role(text-muted);
  --color-accent: role(accent);
  --color-line: role(line);
  --color-line-strong: role(line-strong);
  --color-danger: role(danger);
}
"#;
        let scale_theme = r#"
@theme inline {
  --spacing: scale(space.unit);
  --radius: scale(radius.DEFAULT);
  --radius-lg: scale(radius.lg);
  --text-sm: scale(type.sm);
  --text-sm--line-height: scale(leading.sm);
  --transition-duration-fast: scale(duration.fast);
  --ease-standard: scale(ease.standard);
}
"#;
        format!(
            "{TAILWIND_THEME_CSS}\n{view_extensions}\n{role_theme}\n{scale_theme}\n@tailwind utilities;"
        )
    }

    #[test]
    fn compiles_lingxia_tailwind_utilities_and_benchmarks_warm_cache() {
        let t0 = Instant::now();
        let engine = TailwindEngine::new(None).expect("boot JavaScript + tailwindcss");
        let boot_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let full_css = lingxia_full_css();
        let candidates = [
            "flex",
            "flex-col",
            "items-center",
            "justify-between",
            "gap-4",
            "p-4",
            "rounded-lg",
            "bg-surface",
            "bg-accent/10",
            "text-muted",
            "text-sm",
            "border",
            "border-line",
            "w-[calc(100%-16px)]",
            "dark:bg-canvas",
            "hover:opacity-80",
            "exit:opacity-0",
            "thumb:scale-110",
            "transition-layout",
            "ease-spring",
            "touch-target-none",
            "text-scale-max-1.5",
            "font-sans",
        ];

        assert!(!engine.is_warm(&full_css).unwrap());

        let t1 = Instant::now();
        let css = engine
            .compile_css(&full_css, &candidates)
            .expect("cold compile + build");
        let cold_ms = t1.elapsed().as_secs_f64() * 1000.0;

        assert!(engine.is_warm(&full_css).unwrap());

        let t2 = Instant::now();
        let warm_css = engine
            .compile_css(&full_css, &candidates)
            .expect("warm build");
        let warm_ms = t2.elapsed().as_secs_f64() * 1000.0;

        assert_eq!(css, warm_css);
        // Byte-for-byte parity with Node tailwindcss@4.3.3 on the exact same input.
        use sha2::{Digest, Sha256};
        let digest: String = Sha256::digest(css.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            css.len(),
            2605,
            "CSS length diverged from Node tailwindcss@4.3.3 reference"
        );
        assert_eq!(
            digest, "ba52131753515402fd19f68b65edabeda6fb1ebc08acf11bb757b05b9563642c",
            "CSS output diverged from Node tailwindcss@4.3.3 reference"
        );
        assert!(css.contains(".flex"), "missing .flex:\n{css}");
        assert!(
            css.contains("role(surface)"),
            "missing role(surface):\n{css}"
        );
        assert!(
            css.contains("role(text-muted)"),
            "missing role(text-muted):\n{css}"
        );
        assert!(
            css.contains("scale(space.unit)"),
            "missing scale(space.unit):\n{css}"
        );
        assert!(
            css.contains("calc(100% - 16px)"),
            "missing calc(100% - 16px):\n{css}"
        );
        assert!(
            css.contains(":where(.lx-exit)"),
            "missing exit custom variant:\n{css}"
        );
        assert!(
            css.contains("::-lx-thumb"),
            "missing thumb custom variant:\n{css}"
        );
        assert!(
            css.contains("--lx-transition-layout: 1"),
            "missing transition-layout:\n{css}"
        );
        assert!(css.contains("spring(0)"), "missing ease-spring:\n{css}");
        assert!(
            css.contains("--lx-touch-target: none"),
            "missing touch-target-none:\n{css}"
        );
        assert!(
            css.contains("--lx-text-scale-max: 1.5"),
            "missing text-scale-max-1.5:\n{css}"
        );

        let t3 = Instant::now();
        let class_list = engine
            .load_class_list(&format!("{TAILWIND_THEME_CSS}\n"))
            .expect("load design system class list");
        let suggest_ms = t3.elapsed().as_secs_f64() * 1000.0;

        assert!(
            class_list.iter().any(|c| c == "flex"),
            "class list missing flex"
        );
        assert!(
            class_list.iter().any(|c| c == "items-center"),
            "class list missing items-center"
        );
        assert!(
            class_list.len() > 500,
            "unexpectedly small class list: {}",
            class_list.len()
        );

        eprintln!(
            "[tailwind_engine] boot={boot_ms:.1}ms cold_compile+build={cold_ms:.1}ms warm_build={warm_ms:.1}ms loadDesignSystem={suggest_ms:.1}ms classes={}",
            class_list.len()
        );
    }

    #[test]
    fn load_stylesheet_callback_resolves_custom_import() {
        let loader: StylesheetLoader = Arc::new(|id, _base| {
            if id == "./tokens.css" {
                Ok(Some((
                    "tokens.css".to_string(),
                    "".to_string(),
                    "@theme { --color-brand: #ff00aa; }".to_string(),
                )))
            } else {
                Ok(None)
            }
        });
        let engine = TailwindEngine::new(Some(loader)).expect("boot with loader");
        let css = engine
            .compile_css(
                "@import \"./tokens.css\";\n@tailwind utilities;",
                &["bg-brand"],
            )
            .expect("compile with custom @import");
        assert!(css.contains("#ff00aa"), "missing custom token:\n{css}");
    }
}
