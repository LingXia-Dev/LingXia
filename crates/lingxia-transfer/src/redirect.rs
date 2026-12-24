//! Redirects, which the HTTP layer leaves to its callers: each hop is a request of its own, so
//! the network access guard is asked about every URL.
use http::{HeaderMap, StatusCode, Uri, header};
use url::Url;

pub(crate) const MAX_REDIRECTS: usize = 10;

/// The URL that answered `status` and `headers`, and where it sends the request next.
pub(crate) fn target(
    uri: &Uri,
    status: StatusCode,
    headers: &HeaderMap,
) -> Result<Option<(Url, Url)>, String> {
    if !matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308) {
        return Ok(None);
    }
    let Some(location) = headers.get(header::LOCATION) else {
        return Ok(None);
    };
    // Servers send raw UTF-8 paths here, which `to_str` refuses.
    let location = std::str::from_utf8(location.as_bytes())
        .map_err(|_| "invalid redirect: Location is not UTF-8".to_string())?;
    let from =
        Url::parse(&uri.to_string()).map_err(|error| format!("invalid redirect base: {error}"))?;
    let next = from
        .join(location)
        .map_err(|error| format!("invalid redirect: {error}"))?;
    if !matches!(next.scheme(), "http" | "https") {
        return Err(format!("redirect to unsupported scheme: {}", next.scheme()));
    }
    Ok(Some((from, next)))
}

/// Drops what only the origin the caller named may see.
pub(crate) fn drop_secrets(headers: &mut HeaderMap) {
    for name in [
        header::AUTHORIZATION,
        header::PROXY_AUTHORIZATION,
        header::COOKIE,
        header::HOST,
    ] {
        headers.remove(name);
    }
}
