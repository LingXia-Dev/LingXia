//! The callback URL a web document finishes at.
//!
//! It is a plain navigation target: no app link, OS scheme registration or scheme handler is
//! involved, and the document that navigates there never loads it.

/// A callback URL to compare navigations with.
///
/// Whole URLs are compared with the query, fragment, and any trailing `/` ignored; the scheme and
/// authority case-insensitively, the path exactly. `myapp://callback?k=v` matches
/// `myapp://callback`; `myapp://callback/extra` does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackUrl {
    key: String,
}

impl CallbackUrl {
    /// `None` when `url` is empty or has no scheme.
    pub fn parse(url: &str) -> Option<Self> {
        match_key(url).map(|key| Self { key })
    }

    pub fn matches(&self, url: &str) -> bool {
        match_key(url).is_some_and(|key| key == self.key)
    }
}

/// Normalize a URL to its match key: query/fragment stripped, trailing `/`
/// trimmed, scheme and authority lowercased (both are case-insensitive per
/// RFC 3986), path left exact. `None` when the URL has no usable scheme.
fn match_key(url: &str) -> Option<String> {
    let base = strip_query_fragment(url.trim()).trim_end_matches('/');
    let scheme_end = base.find(':')?;
    let (scheme, rest) = base.split_at(scheme_end);
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let mut key = scheme.to_ascii_lowercase();
    if let Some(authority_and_path) = rest.strip_prefix("://") {
        let (authority, path) = match authority_and_path.find('/') {
            Some(idx) => authority_and_path.split_at(idx),
            None => (authority_and_path, ""),
        };
        key.push_str("://");
        key.push_str(&authority.to_ascii_lowercase());
        key.push_str(path);
    } else {
        key.push_str(rest);
    }
    Some(key)
}

fn strip_query_fragment(value: &str) -> &str {
    let end = value.find(['?', '#']).unwrap_or(value.len());
    &value[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_callback_matches_whatever_query_it_carries_and_no_other_path() {
        for (callback, url, matches) in [
            (
                "my-app://callback",
                "my-app://callback?code=abc&next=%2F",
                true,
            ),
            ("my-app://callback", " my-app://callback/#top ", true),
            ("my-app://callback", "my-app://callback/extra", false),
            (
                "https://auth.example/callback",
                "https://auth.example/callback/?code=abc#frag",
                true,
            ),
            (
                "https://auth.example/callback",
                "https://auth.example/other?code=abc",
                false,
            ),
            (
                "https://auth.example/callback",
                "https://auth.example/callback/extra",
                false,
            ),
            ("My-App://CallBack/Path", "my-app://callback/Path?x=1", true),
            ("My-App://CallBack/Path", "my-app://callback/path", false),
        ] {
            let parsed = CallbackUrl::parse(callback).unwrap();
            assert_eq!(parsed.matches(url), matches, "{callback} {url}");
        }
    }

    #[test]
    fn a_callback_needs_a_scheme() {
        for url in ["", "   ", "callback", "/path/only", ":no-scheme"] {
            assert_eq!(CallbackUrl::parse(url), None, "{url:?}");
        }
    }
}
