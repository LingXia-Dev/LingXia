/// Identity of a page's view or a WebView: appid, path and optional session id.
/// Example: `appid:path#123`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WebTag(String);

impl std::fmt::Display for WebTag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl WebTag {
    /// Reserved in the path part of a tag: it joins a page's path to the id
    /// of a WebView that page owns. No page path may contain it, so a child
    /// tag can never be mistaken for a page's.
    pub const CHILD_MARKER: &'static str = "~child~";

    /// Whether `path` may name a page: it must not carry the child marker.
    pub fn is_page_path(path: &str) -> bool {
        !path.contains(Self::CHILD_MARKER)
    }

    /// The tag of a WebView owned by this page:
    /// `appid:path~child~node[#session]`. `None` when this tag is itself a
    /// child, or `node_id` is not 1-64 characters of `[A-Za-z0-9_-]`.
    pub fn child(&self, node_id: &str) -> Option<WebTag> {
        if !Self::is_child_node_id(node_id) || self.0.contains(Self::CHILD_MARKER) {
            return None;
        }
        let (page, session) = self.split_session();
        let mut tag = format!("{page}{}{node_id}", Self::CHILD_MARKER);
        if let Some(session) = session {
            tag.push('#');
            tag.push_str(session);
        }
        Some(Self(tag))
    }

    /// The owning page's tag and the node id, when this is a child tag.
    pub fn child_parts(&self) -> Option<(WebTag, &str)> {
        let (owner, session) = self.split_session();
        let (page, node_id) = owner.split_once(Self::CHILD_MARKER)?;
        if !Self::is_child_node_id(node_id) {
            return None;
        }
        let mut tag = page.to_string();
        if let Some(session) = session {
            tag.push('#');
            tag.push_str(session);
        }
        Some((Self(tag), node_id))
    }

    fn is_child_node_id(node_id: &str) -> bool {
        (1..=64).contains(&node_id.len())
            && node_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    }

    // The tag without its `#session` suffix, and the suffix's digits.
    fn split_session(&self) -> (&str, Option<&str>) {
        match self.0.rsplit_once('#') {
            Some((head, session))
                if !session.is_empty() && session.bytes().all(|byte| byte.is_ascii_digit()) =>
            {
                (head, Some(session))
            }
            _ => (&self.0, None),
        }
    }

    pub fn new(appid: &str, path: &str, session_id: Option<u64>) -> Self {
        let mut tag = format!("{}:{}", appid, path);
        if let Some(session) = session_id {
            tag.push('#');
            tag.push_str(&session.to_string());
        }
        Self(tag)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Storage key for this tag.
    /// This preserves the optional `#session` suffix so instances are isolated
    /// per runtime session.
    pub fn key(&self) -> &str {
        &self.0
    }

    /// Extract appid from the webtag
    pub fn extract_appid(&self) -> String {
        self.0.split(':').next().unwrap_or("").to_string()
    }

    /// Extract appid and path from WebTag
    /// This will always succeed since WebTag is constructed with a valid format
    pub fn extract_parts(&self) -> (String, String) {
        if let Some((appid, path_with_session)) = self.0.split_once(':') {
            let path = path_with_session
                .split('#')
                .next()
                .unwrap_or(path_with_session);
            (appid.to_string(), path.to_string())
        } else {
            log::error!("Invalid webtag format: {}", self.0);
            ("".to_string(), self.0.clone())
        }
    }

    /// The page-instance segment of a page tag (`appid:route#instance#session`);
    /// `None` for a tag that names no page instance.
    pub fn page_instance_id(&self) -> Option<&str> {
        // A child WebView is not a page instance.
        if self.0.contains(Self::CHILD_MARKER) {
            return None;
        }
        let (_, route_with_suffix) = self.0.split_once(':')?;
        let mut segments = route_with_suffix.rsplitn(3, '#');
        let _session = segments.next()?;
        let instance = segments.next()?;
        segments.next()?;
        (!instance.is_empty()).then_some(instance)
    }

    /// Extract session id (if present) from the webtag
    pub fn session_id(&self) -> Option<u64> {
        self.0
            .split('#')
            .next_back()
            .and_then(|raw| raw.parse::<u64>().ok())
    }

    /// Grouping key combining appid and session id (`appid#session`), with the
    /// session defaulting to `0` when the tag carries no `#session` suffix.
    /// Tags without an `appid:` prefix are returned unchanged.
    pub fn group_key(&self) -> String {
        let Some((appid, path_with_session)) = self.0.split_once(':') else {
            return self.0.clone();
        };
        let session = path_with_session
            .rsplit_once('#')
            .and_then(|(_, suffix)| suffix.parse::<u64>().ok())
            .map(|session| session.to_string())
            .unwrap_or_else(|| "0".to_string());
        format!("{appid}#{session}")
    }

    /// The path part with any `#session` suffix removed; a page instance's `#instance` stays.
    pub fn key_path(&self) -> String {
        let Some((_, path_with_suffix)) = self.0.split_once(':') else {
            return self.0.clone();
        };
        if self.session_id().is_some()
            && let Some((path, _)) = path_with_suffix.rsplit_once('#')
        {
            return path.to_string();
        }
        path_with_suffix.to_string()
    }
}

impl From<&str> for WebTag {
    fn from(webtag_str: &str) -> Self {
        Self(webtag_str.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::WebTag;

    #[test]
    fn page_instance_id_is_the_segment_between_route_and_session() {
        let page = WebTag::from("app:pages/home/index#pi_7#3");
        assert_eq!(page.page_instance_id(), Some("pi_7"));
        assert_eq!(page.session_id(), Some(3));
        assert_eq!(
            WebTag::new("app", "pages/home/index", Some(3)).page_instance_id(),
            None
        );
        assert_eq!(
            WebTag::new("app", "pages/home/index", None).page_instance_id(),
            None
        );
    }

    #[test]
    fn child_tag_round_trips_and_is_not_a_page() {
        let page = WebTag::new("app", "pages/map/index#3f2a", Some(7));
        let child = page.child("node-12").unwrap();
        assert_eq!(child.as_str(), "app:pages/map/index#3f2a~child~node-12#7");
        assert_eq!(child.session_id(), Some(7));
        assert_eq!(child.extract_appid(), "app");
        assert_eq!(child.page_instance_id(), None);
        assert_eq!(page.page_instance_id(), Some("3f2a"));
        let (owner, node_id) = child.child_parts().unwrap();
        assert_eq!(owner, page);
        assert_eq!(node_id, "node-12");
        // The platform sides rebuild the tag from its three parts.
        assert_eq!(WebTag::new("app", &child.key_path(), Some(7)), child);

        let sessionless = WebTag::new("app", "pages/map/index", None);
        let child = sessionless.child("a").unwrap();
        assert_eq!(child.as_str(), "app:pages/map/index~child~a");
        assert_eq!(child.child_parts().unwrap().0, sessionless);
    }

    #[test]
    fn child_tag_accepts_only_its_one_form() {
        let page = WebTag::new("app", "pages/map/index#3f2a", Some(7));
        assert_eq!(page.child_parts(), None);
        let too_long = "x".repeat(65);
        for bad in [
            "",
            "a b",
            "a#b",
            "a~child~b",
            "a/b",
            "a:b",
            too_long.as_str(),
        ] {
            assert_eq!(page.child(bad), None, "{bad:?}");
        }
        // A child owns no children.
        assert_eq!(page.child("a").unwrap().child("b"), None);
        for bad in [
            "app:pages/map~child~#7",
            "app:pages/map~child~a b#7",
            "app:pages/map~child~a~child~b#7",
            "app:pages/map~child~a#b#7",
        ] {
            assert_eq!(WebTag::from(bad).child_parts(), None, "{bad}");
        }
        assert!(WebTag::is_page_path("pages/map/index"));
        assert!(!WebTag::is_page_path("pages/~child~/index"));
    }
}
