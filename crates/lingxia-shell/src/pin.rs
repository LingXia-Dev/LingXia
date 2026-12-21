use crate::{ShellError, ShellResult};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_SHELL_PINS: usize = 8;
pub(crate) const PIN_STATE_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ShellPinTarget {
    /// An lxapp workspace shortcut. Host activation opens or focuses it in the
    /// host's exact main content rectangle, independently of declared aside
    /// surfaces for that app.
    Lxapp { key: String },
    /// A saved website shortcut opened through the host's main browser tabs.
    Site {
        id: String,
        url: String,
        title: String,
    },
}

/// Canonical URL comparison key for site Pins: trimmed, fragment stripped,
/// trailing `/` stripped, scheme and host lowered (paths/queries stay case-sensitive).
pub fn normalize_site_url(raw: &str) -> String {
    let mut s = raw.trim();
    if let Some(hash) = s.find('#') {
        s = &s[..hash];
    }
    let s = s.strip_suffix('/').unwrap_or(s);
    match s.split_once("://") {
        Some((scheme, rest)) => {
            let (host, path) = match rest.find(['/', '?']) {
                Some(i) => (&rest[..i], &rest[i..]),
                None => (rest, ""),
            };
            format!(
                "{}://{}{}",
                scheme.to_ascii_lowercase(),
                host.to_ascii_lowercase(),
                path
            )
        }
        None => s.to_string(),
    }
}

fn is_valid_http_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !authority.is_empty()
}

fn default_site_title(url: &str) -> String {
    url.split_once("://")
        .map(|(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or(rest))
        .filter(|host| !host.is_empty())
        .unwrap_or(url)
        .to_string()
}

fn next_site_pin_id() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    format!("site-{ms}-{}", SEQ.fetch_add(1, Ordering::Relaxed))
}

impl ShellPinTarget {
    pub fn site(id: impl Into<String>, url: impl Into<String>, title: impl Into<String>) -> Self {
        Self::Site {
            id: id.into(),
            url: url.into(),
            title: title.into(),
        }
    }

    fn validate(mut self) -> ShellResult<Self> {
        match &mut self {
            Self::Lxapp { key } => {
                *key = key.trim().to_string();
                if key.is_empty() {
                    return Err(ShellError::InvalidState(
                        "shell Pin target must not be empty".to_string(),
                    ));
                }
            }
            Self::Site { id, url, title } => {
                *id = id.trim().to_string();
                if id.is_empty() {
                    return Err(ShellError::InvalidState(
                        "shell site Pin id must not be empty".to_string(),
                    ));
                }
                *url = url.trim().to_string();
                if !is_valid_http_url(url) {
                    return Err(ShellError::InvalidState(
                        "shell site Pin url must be an http or https URL".to_string(),
                    ));
                }
                *title = title.trim().to_string();
                if title.is_empty() {
                    *title = default_site_title(url);
                }
            }
        }
        Ok(self)
    }

    fn conflicts_with(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Lxapp { key: a }, Self::Lxapp { key: b }) => a == b,
            (
                Self::Site {
                    id: id_a,
                    url: url_a,
                    ..
                },
                Self::Site {
                    id: id_b,
                    url: url_b,
                    ..
                },
            ) => id_a == id_b || normalize_site_url(url_a) == normalize_site_url(url_b),
            _ => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ShellPin(pub ShellPinTarget);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinMutation {
    Changed,
    Unchanged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinCollection {
    pub version: u32,
    pub items: Vec<ShellPin>,
}

impl Default for PinCollection {
    fn default() -> Self {
        Self {
            version: PIN_STATE_VERSION,
            items: Vec::new(),
        }
    }
}

impl PinCollection {
    pub fn restore(mut self) -> ShellResult<Self> {
        if self.version != PIN_STATE_VERSION {
            return Err(ShellError::UnsupportedVersion {
                version: self.version,
            });
        }
        let mut normalized: Vec<ShellPin> = Vec::with_capacity(self.items.len());
        for pin in self.items {
            let pin = ShellPin(pin.0.validate()?);
            if normalized
                .iter()
                .any(|existing| existing.0.conflicts_with(&pin.0))
            {
                return Err(ShellError::InvalidState(
                    "shell Pin store contains duplicate targets".to_string(),
                ));
            }
            normalized.push(pin);
            if normalized.len() > MAX_SHELL_PINS {
                return Err(ShellError::LimitReached {
                    max: MAX_SHELL_PINS,
                });
            }
        }
        self.items = normalized;
        Ok(self)
    }

    pub fn pin(&mut self, target: ShellPinTarget) -> ShellResult<PinMutation> {
        let pin = ShellPin(target.validate()?);
        if self
            .items
            .iter()
            .any(|existing| existing.0.conflicts_with(&pin.0))
        {
            return Ok(PinMutation::Unchanged);
        }
        if self.items.len() >= MAX_SHELL_PINS {
            return Err(ShellError::LimitReached {
                max: MAX_SHELL_PINS,
            });
        }
        self.items.push(pin);
        Ok(PinMutation::Changed)
    }

    pub fn pin_site(
        &mut self,
        url: &str,
        title: Option<&str>,
    ) -> ShellResult<(ShellPin, PinMutation)> {
        let trimmed_url = url.trim();
        if !is_valid_http_url(trimmed_url) {
            return Err(ShellError::InvalidState(
                "shell site Pin url must be an http or https URL".to_string(),
            ));
        }
        let normalized = normalize_site_url(trimmed_url);
        if let Some(existing) = self.items.iter().find(|pin| match &pin.0 {
            ShellPinTarget::Site { url, .. } => normalize_site_url(url) == normalized,
            ShellPinTarget::Lxapp { .. } => false,
        }) {
            return Ok((existing.clone(), PinMutation::Unchanged));
        }
        if self.items.len() >= MAX_SHELL_PINS {
            return Err(ShellError::LimitReached {
                max: MAX_SHELL_PINS,
            });
        }
        let resolved_title = title
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| default_site_title(trimmed_url));
        let pin = ShellPin(ShellPinTarget::Site {
            id: next_site_pin_id(),
            url: trimmed_url.to_string(),
            title: resolved_title,
        });
        self.items.push(pin.clone());
        Ok((pin, PinMutation::Changed))
    }

    pub fn update_site_title(&mut self, id: &str, title: &str) -> ShellResult<(ShellPin, PinMutation)> {
        let id = id.trim();
        let next_title = title.trim();
        let Some(pin) = self.items.iter_mut().find(|pin| match &pin.0 {
            ShellPinTarget::Site { id: site_id, .. } => site_id == id,
            ShellPinTarget::Lxapp { .. } => false,
        }) else {
            return Err(ShellError::InvalidState(format!(
                "shell site Pin '{id}' not found"
            )));
        };
        if let ShellPinTarget::Site {
            url,
            title: current_title,
            ..
        } = &mut pin.0
        {
            let resolved = if next_title.is_empty() {
                default_site_title(url)
            } else {
                next_title.to_string()
            };
            if *current_title == resolved {
                return Ok((pin.clone(), PinMutation::Unchanged));
            }
            *current_title = resolved;
        }
        Ok((pin.clone(), PinMutation::Changed))
    }

    pub fn unpin(&mut self, target: &ShellPinTarget) -> PinMutation {
        let before = self.items.len();
        self.items
            .retain(|pin| !pin.0.conflicts_with(target));
        if self.items.len() == before {
            PinMutation::Unchanged
        } else {
            PinMutation::Changed
        }
    }

    pub fn unpin_site_id(&mut self, id: &str) -> PinMutation {
        let id = id.trim();
        let before = self.items.len();
        self.items.retain(|pin| match &pin.0 {
            ShellPinTarget::Site { id: site_id, .. } => site_id != id,
            ShellPinTarget::Lxapp { .. } => true,
        });
        if self.items.len() == before {
            PinMutation::Unchanged
        } else {
            PinMutation::Changed
        }
    }

    pub fn unpin_site_url(&mut self, url: &str) -> PinMutation {
        let normalized = normalize_site_url(url);
        let before = self.items.len();
        self.items.retain(|pin| match &pin.0 {
            ShellPinTarget::Site { url, .. } => normalize_site_url(url) != normalized,
            ShellPinTarget::Lxapp { .. } => true,
        });
        if self.items.len() == before {
            PinMutation::Unchanged
        } else {
            PinMutation::Changed
        }
    }

    pub fn site_by_id(&self, id: &str) -> Option<&ShellPin> {
        let id = id.trim();
        self.items.iter().find(|pin| match &pin.0 {
            ShellPinTarget::Site { id: site_id, .. } => site_id == id,
            ShellPinTarget::Lxapp { .. } => false,
        })
    }

    pub fn site_by_url(&self, url: &str) -> Option<&ShellPin> {
        let normalized = normalize_site_url(url);
        self.items.iter().find(|pin| match &pin.0 {
            ShellPinTarget::Site { url, .. } => normalize_site_url(url) == normalized,
            ShellPinTarget::Lxapp { .. } => false,
        })
    }

    /// Accept only a permutation of the current mixed list.
    pub fn reorder(&mut self, items: Vec<ShellPin>) -> ShellResult<PinMutation> {
        let next = Self {
            version: self.version,
            items,
        }
        .restore()?;
        if next.items.len() != self.items.len()
            || next.items.iter().any(|pin| !self.items.contains(pin))
        {
            return Err(ShellError::InvalidState(
                "reorder requires every current Pin exactly once".to_string(),
            ));
        }
        if next == *self {
            return Ok(PinMutation::Unchanged);
        }
        *self = next;
        Ok(PinMutation::Changed)
    }

    pub fn is_pinned(&self, target: &ShellPinTarget) -> bool {
        self.items
            .iter()
            .any(|pin| pin.0.conflicts_with(target))
    }

    pub fn is_site_url_pinned(&self, url: &str) -> bool {
        self.site_by_url(url).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lxapp(index: usize) -> ShellPinTarget {
        ShellPinTarget::Lxapp {
            key: format!("app.{index}"),
        }
    }

    fn site(id: &str, url: &str, title: &str) -> ShellPinTarget {
        ShellPinTarget::Site {
            id: id.to_string(),
            url: url.to_string(),
            title: title.to_string(),
        }
    }

    #[test]
    fn mixed_pin_order_is_preserved() {
        let mut pins = PinCollection::default();
        pins.pin(lxapp(1)).unwrap();
        pins.pin(site("site-a", "https://example.com", "Example"))
            .unwrap();
        pins.pin(lxapp(2)).unwrap();

        assert!(matches!(pins.items[0].0, ShellPinTarget::Lxapp { .. }));
        assert!(matches!(pins.items[1].0, ShellPinTarget::Site { .. }));
        assert!(matches!(pins.items[2].0, ShellPinTarget::Lxapp { .. }));
    }

    #[test]
    fn site_pins_deduplicate_by_normalized_url() {
        let mut pins = PinCollection::default();
        let (first, first_mut) = pins
            .pin_site("HTTPS://Example.COM/Docs/#top", Some("Docs"))
            .unwrap();
        assert_eq!(first_mut, PinMutation::Changed);
        let (second, second_mut) = pins
            .pin_site("https://example.com/Docs/", Some("Other"))
            .unwrap();
        assert_eq!(second_mut, PinMutation::Unchanged);
        assert_eq!(first, second);
        assert!(pins.is_site_url_pinned("https://example.com/Docs"));
    }

    #[test]
    fn site_pin_rejects_non_http_urls() {
        let mut pins = PinCollection::default();
        assert!(pins.pin_site("javascript:alert(1)", Some("Bad")).is_err());
        assert!(pins.pin_site("file:///etc/passwd", None).is_err());
    }

    #[test]
    fn reorder_rejects_non_permutations_without_mutating() {
        let mut pins = PinCollection::default();
        pins.pin(lxapp(1)).unwrap();
        pins.pin(site("site-1", "https://example.com", "Example"))
            .unwrap();
        let before = pins.clone();
        for invalid in [
            vec![],
            vec![before.items[0].clone(); 2],
            vec![before.items[0].clone(), ShellPin(lxapp(9))],
        ] {
            assert!(pins.reorder(invalid).is_err());
            assert_eq!(pins, before);
        }
        let reversed = before.items.iter().rev().cloned().collect();
        assert_eq!(pins.reorder(reversed), Ok(PinMutation::Changed));
        assert_eq!(pins.items[0], before.items[1]);
        assert_eq!(pins.reorder(pins.items.clone()), Ok(PinMutation::Unchanged));
    }

    #[test]
    fn ninth_pin_returns_typed_limit_error() {
        let mut pins = PinCollection::default();
        for index in 0..MAX_SHELL_PINS {
            pins.pin(lxapp(index)).unwrap();
        }

        assert_eq!(
            pins.pin(lxapp(MAX_SHELL_PINS)),
            Err(ShellError::LimitReached {
                max: MAX_SHELL_PINS
            })
        );
        assert_eq!(pins.items.len(), MAX_SHELL_PINS);
    }

    #[test]
    fn restore_rejects_overflow_instead_of_migrating_it() {
        let stored = PinCollection {
            version: PIN_STATE_VERSION,
            items: (0..=MAX_SHELL_PINS)
                .map(|index| ShellPin(lxapp(index)))
                .collect(),
        };

        assert_eq!(
            stored.restore(),
            Err(ShellError::LimitReached {
                max: MAX_SHELL_PINS,
            })
        );
    }
}
