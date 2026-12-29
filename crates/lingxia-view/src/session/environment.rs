use super::*;

impl ViewSession {
    /// Whether the View's last run read a host-context key; true until it has run.
    pub fn reads_host_context(&self) -> bool {
        self.reads_host_context
    }

    /// Whether the View's last run depends on the appearance; true until it has run.
    pub fn reads_appearance(&self) -> bool {
        self.reads_appearance
    }

    /// Whether the View's last run depends on `env.viewport`, responsive breakpoints, or `vw`/`vh`.
    pub fn reads_viewport(&self) -> bool {
        self.reads_viewport
    }

    /// Whether the View's last run read `env.capsule`.
    pub fn reads_capsule(&self) -> bool {
        self.reads_capsule
    }

    /// The finest `useNow` step the View's last run read, in ms; 0 when it read none.
    pub fn clock_step(&self) -> u64 {
        self.clock_step
    }

    /// The View's clock, epoch ms: the wall clock unless a test pinned it.
    pub(crate) fn clock_now(&self) -> u64 {
        self.clock_pin.unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_millis() as u64)
        })
    }

    pub(crate) fn set_clock_pin(&mut self, pin: Option<u64>) {
        self.clock_pin = pin;
    }

    /// Moves `useNow` to the clock; true when a step the page shows changed, so it renders.
    pub fn clock_tick(&mut self) -> Result<bool, String> {
        let now = self.clock_now();
        self.execute(|| {
            self.context
                .eval::<bool>(Source::from_bytes(
                    format!("__lingxiaSetNow({now})").as_bytes(),
                ))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })
    }

    /// Where the page is shown picks its floor: the committed records repaint without the View.
    pub(crate) fn set_floats(&mut self, floats: bool) {
        if std::mem::replace(&mut self.renderer.floats, floats) != floats {
            self.retained = None;
            self.input_dirty = true;
        }
    }

    /// Whether this page's glass is drawn as glass, which how a held thumb is laid out follows.
    pub(crate) fn set_shows_glass(&mut self, shows: bool) {
        if std::mem::replace(&mut self.renderer.shows_glass, shows) != shows {
            self.retained = None;
            self.input_dirty = true;
        }
    }

    /// Fast path for host frames whose typed environment is unchanged since the last apply.
    pub(crate) fn set_typed_environment(
        &mut self,
        env: &crate::protocol::env::Environment,
    ) -> Result<(), String> {
        if self.last_environment.as_ref() == Some(env) {
            return Ok(());
        }
        self.set_environment(env.to_json())?;
        self.last_environment = Some(env.clone());
        Ok(())
    }

    /// Native measurements are sampled with the frame; viewport stays renderer-owned.
    pub fn set_environment(&mut self, mut value: serde_json::Value) -> Result<(), String> {
        // Hover styles apply only to fine pointers; adapters that cannot tell report touch.
        if value.is_object() && value.get("pointer").is_none() {
            value["pointer"] = serde_json::json!("coarse");
        }
        let valid = crate::protocol::check_environment(&value);
        if !valid {
            return Err("VIEW_ENVIRONMENT: invalid native snapshot".into());
        }
        let typed: crate::protocol::env::Environment = serde_json::from_value(value.clone())
            .map_err(|error| format!("VIEW_ENVIRONMENT: {error}"))?;
        // Which machine this is decides what an lxapp offers, and that is Logic's call: only the
        // runtime learns it, to write keys as the platform does.
        if let Some(object) = value.as_object_mut() {
            object.remove("os");
        }
        if self.os != typed.os {
            self.os = typed.os;
            self.tell_os()?;
        }
        // Platforms that cannot report optional facts fall back to contract defaults.
        if value.get("safeArea").is_none() {
            value["safeArea"] = value["insets"].clone();
        }
        if value.get("hinge").is_none() {
            value["hinge"] = serde_json::Value::Null;
        }
        if value.get("capsule").is_none() {
            value["capsule"] = serde_json::Value::Null;
        }
        if value.get("reducedMotion").is_none() {
            value["reducedMotion"] = serde_json::json!(false);
        }
        if value.get("highContrast").is_none() {
            value["highContrast"] = serde_json::json!(false);
        }
        if value.get("motionScale").is_none() {
            value["motionScale"] = serde_json::json!(1);
        }
        // A zero animator scale is the platform's "remove animations".
        if value["motionScale"] == 0.0 {
            value["reducedMotion"] = serde_json::json!(true);
        }
        let lang = value["language"].as_str().unwrap_or("").to_owned();
        if value.get("timeZone").is_none() {
            value["timeZone"] = serde_json::json!("UTC");
        }
        if value.get("hourCycle").is_none() {
            value["hourCycle"] = serde_json::json!(crate::platform::calendar::hour_cycle(&lang));
        }
        if value.get("firstWeekday").is_none() {
            value["firstWeekday"] =
                serde_json::json!(crate::platform::calendar::first_weekday(&lang));
        }
        // Direction follows the lxapp's text and is exposed as `env.direction`.
        let rtl = crate::text::fonts::right_to_left(&lang);
        value["direction"] = serde_json::json!(if rtl { "rtl" } else { "ltr" });
        if self.renderer.rtl != rtl {
            self.renderer.rtl = rtl;
            self.renderer.clear_text_cache();
            self.retained = None;
            // Committed records stay flow-relative, so a native frame can mirror them without the View.
            self.input_dirty = true;
            crate::layout::list_layout::invalidate_measurements(&mut self.lists);
        }
        let dark = typed.appearance == crate::protocol::env::Appearance::Dark;
        let high_contrast = typed.high_contrast == Some(true);
        // Pages never read colours: the palette is taken out before the View sees the snapshot.
        let palette = match value
            .as_object_mut()
            .and_then(|object| object.remove("palette"))
        {
            Some(pushed) => crate::theme::Palette::decode(&pushed)?
                .for_look(dark)
                .with_high_contrast(high_contrast),
            None => crate::theme::Palette::builtin_for(dark, high_contrast),
        };
        if self.renderer.dark != dark || self.renderer.palette != palette {
            self.renderer.dark = dark;
            self.renderer.palette = palette;
            self.renderer.vector_cache.clear();
            self.retained = None;
            // Colours are roles the renderer resolves: the committed records repaint in the new
            // palette without the View.
            self.input_dirty = true;
        }
        // Theme scales, like the palette, reach the renderer and never the View.
        let scales = match value
            .as_object_mut()
            .and_then(|object| object.remove("scales"))
        {
            Some(pushed) => std::sync::Arc::new(crate::protocol::scales::Scales::decode(&pushed)?),
            None => crate::protocol::scales::Scales::builtin(),
        };
        if *self.scales != *scales {
            self.rescale(scales)?;
        }
        let text_scale = crate::text::scale::TextScale::decode(value.get("textScale"))?;
        if self.renderer.text_scale != text_scale {
            self.canvas_measure
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .scale = text_scale.clone();
            self.renderer.text_scale = text_scale;
            self.renderer.clear_text_cache();
            self.retained = None;
            crate::layout::list_layout::invalidate_measurements(&mut self.lists);
            self.reveal_input = true;
        }
        let locale = value["language"]
            .as_str()
            .and_then(crate::text::fonts::locale);
        if self.renderer.locale != locale {
            self.renderer.locale = locale;
            self.renderer.clear_text_cache();
            self.canvas_measure
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .refonted(&self.renderer);
            self.retained = None;
            crate::layout::list_layout::invalidate_measurements(&mut self.lists);
        }
        let insets = typed.insets;
        let safe_area = crate::layout::style::SafeArea {
            insets: [insets.top, insets.right, insets.bottom, insets.left].map(|n| n as f32),
            keyboard: typed.keyboard.height as f32,
        };
        if self.renderer.safe_area != safe_area {
            if self.renderer.safe_area.keyboard != safe_area.keyboard {
                log::info!(
                    target: "lingxia_view",
                    "keyboard inset: {} -> {} (bottom inset {})",
                    self.renderer.safe_area.keyboard, safe_area.keyboard, safe_area.insets[2]
                );
            }
            self.renderer.safe_area = safe_area;
            self.retained = None;
        }
        self.reveal_input |= self.environment["insets"] != value["insets"]
            || self.environment["keyboard"] != value["keyboard"];
        // A change that re-renders the whole page by design (appearance, language, text size)
        // gets a first render's allowance. Insets, the keyboard and the viewport move with every
        // frame of an animation and get none.
        let steady = |key: &str| matches!(key, "insets" | "keyboard" | "viewport" | "safeArea");
        if let (Some(old), Some(new)) = (self.environment.as_object(), value.as_object())
            && (old.len() != new.len()
                || new
                    .iter()
                    .any(|(key, value)| !steady(key) && old.get(key) != Some(value)))
        {
            self.warm.set(true);
        }
        let intl = crate::engine::intl::Settings {
            language: value["language"].as_str().map(str::to_owned),
            time_zone: value["timeZone"].as_str().map(str::to_owned),
            hour_cycle: value["hourCycle"].as_str().map(str::to_owned),
        };
        if self.intl != intl {
            crate::engine::intl::update(&self.context, &intl);
            self.intl = intl;
        }
        // Without a language the source catalogue still loads: `t` needs one in the first frame.
        self.ensure_language_catalogue(value["language"].as_str().unwrap_or(""))?;
        self.environment = value;
        self.last_environment = None;
        Ok(())
    }

    /// Gives this isolate's runtime the platform `keyCaps` writes keys for.
    pub(super) fn tell_os(&self) -> Result<(), String> {
        self.context
            .global()
            .set("__lingxiaOs", self.os.as_str())
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Synchronously evaluates the active and source-fallback per-language catalogue modules
    /// (`lx:view/<id>/<tag>`) into this isolate between frames when the page uses split catalogues.
    pub(super) fn ensure_language_catalogue(&mut self, language: &str) -> Result<(), String> {
        let (Some(prefix), Some(_)) = (self.catalogue_chunk.clone(), self.chunks.as_ref()) else {
            return Ok(());
        };
        let mut tags_to_load: Vec<String> = Vec::with_capacity(2);
        if let Some(source) = &self.catalogue_source {
            tags_to_load.push(source.clone());
        }
        if let Some(resolved) = crate::engine::chunks::resolve_catalogue_tag(
            language,
            &self.catalogue_languages,
            self.catalogue_source.as_deref(),
        ) && !tags_to_load.contains(&resolved)
        {
            tags_to_load.push(resolved);
        }
        for tag in tags_to_load {
            if self.loaded_languages.contains(&tag) {
                continue;
            }
            let specifier = format!("{prefix}/{tag}");
            let (outcome, _) = self.budget.run(
                &self.abort,
                Duration::from_secs(1),
                Duration::from_secs(1),
                || {
                    self.modules.require(&self.context, &specifier)?;
                    <crate::engine::Active as crate::engine::Engine>::drain_jobs(&self.context)
                },
            );
            outcome?;
            self.loaded_languages.insert(tag);
        }
        Ok(())
    }

    /// Committed records resolved again under `scales`: the same work as a text-scale change,
    /// without running the View.
    fn rescale(
        &mut self,
        scales: std::sync::Arc<crate::protocol::scales::Scales>,
    ) -> Result<(), String> {
        if let Some(records) = &self.input_records
            && let Some(rescaled) = crate::protocol::scales::rescale(records, &scales)?
        {
            self.input_records = Some(rescaled);
        }
        self.wire.borrow_mut().set_scales(scales.clone())?;
        self.renderer.control_radius = scales.control_radius();
        if self.renderer.theme_families != *scales.families() {
            self.renderer.theme_families = scales.families().clone();
            self.canvas_measure
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .refonted(&self.renderer);
        }
        self.scales = scales;
        self.paint_records = None;
        self.renderer.clear_text_cache();
        self.retained = None;
        crate::layout::list_layout::invalidate_measurements(&mut self.lists);
        self.input_dirty = true;
        Ok(())
    }

    /// The pressed and hovered nodes the adapter reports; paint deltas follow without running the View.
    pub fn set_pointer_state(&mut self, pressed: Option<&str>, hovered: Option<&str>) -> bool {
        let changed = self.pressed.as_deref() != pressed || self.hovered.as_deref() != hovered;
        if changed {
            self.pressed = pressed.map(str::to_owned);
            self.hovered = hovered.map(str::to_owned);
            self.pointer_dirty = true;
        }
        changed
    }

    /// The control holding keyboard focus; its `focus:` delta repaints without the View.
    pub fn set_control_focus(&mut self, identity: Option<&str>) -> Result<bool, String> {
        self.set_control_focus_visible(identity, true)
    }

    /// As [`Self::set_control_focus`]; focus a pointer moved applies `focus:` but neither
    /// `focus-visible:` nor an indicator's ring. A control that left hears `onBlur`, then the
    /// one it moved to `onFocus`, each with the modality it had.
    pub fn set_control_focus_visible(
        &mut self,
        identity: Option<&str>,
        visible: bool,
    ) -> Result<bool, String> {
        let left = self.focused_control.clone();
        let was_visible = self.renderer.focus_visible;
        let changed = left.as_deref() != identity || was_visible != visible;
        if changed {
            self.focused_control = identity.map(str::to_owned);
            self.renderer.focus_visible = visible;
            self.input_dirty = true;
        }
        if left.as_deref() != identity {
            if let Some(left) = &left {
                self.control_focus_event(left, false, was_visible, identity)?;
            }
            if let Some(identity) = identity {
                self.control_focus_event(identity, true, visible, left.as_deref())?;
            }
        }
        Ok(changed)
    }

    /// Whether focus shows: moved by a key, switch or assistive tool, not by a pointer. The
    /// one modality `focus-visible:` paints by and focus events report.
    pub fn focus_visible(&self) -> bool {
        self.renderer.focus_visible
    }

    /// The `id` of the element at `identity`, which a focus event names as where focus went or
    /// came from.
    pub(super) fn element_id_of(&self, identity: Option<&str>) -> Option<String> {
        let identity = identity?;
        self.retained
            .as_ref()?
            .nodes
            .iter()
            .find(|node| node.identity == identity)?
            .element_id
            .clone()
    }

    /// A control's `onFocus` or `onBlur`; editors hear theirs from the editing session.
    fn control_focus_event(
        &mut self,
        identity: &str,
        focused: bool,
        visible: bool,
        other: Option<&str>,
    ) -> Result<(), String> {
        let related = self.element_id_of(other);
        let handle = self
            .retained
            .as_ref()
            .and_then(|retained| retained.nodes.iter().find(|node| node.identity == identity))
            .filter(|node| node.input.is_none())
            .and_then(|node| node.on_focus[usize::from(!focused)]);
        if let Some(handle) = handle
            && self.dispatch_focus(handle, visible, related.as_deref())?
        {
            self.input_rebuild = true;
        }
        Ok(())
    }

    pub(super) fn apply_pointer_styles(
        &self,
        records: &mut [crate::protocol::Record],
    ) -> Result<(), String> {
        use crate::protocol::state;
        if let Some(identity) = &self.focused_control {
            crate::interaction::input_state::apply_state_style(records, identity, state::FOCUS)?;
            if self.renderer.focus_visible {
                crate::interaction::input_state::apply_state_style(
                    records,
                    identity,
                    state::FOCUS_VISIBLE,
                )?;
            }
            crate::interaction::input_state::apply_focus_within(records, identity)?;
        }
        if let Some(identity) = &self.hovered {
            crate::interaction::input_state::apply_state_style(records, identity, state::HOVER)?;
        }
        if let Some(identity) = &self.pressed {
            crate::interaction::input_state::apply_state_style(records, identity, state::PRESSED)?;
            crate::interaction::input_state::apply_group_pressed(records, identity)?;
        }
        Ok(())
    }
}
