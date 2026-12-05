/// Canonical HTTP(S) URL for a public link supplied by an author or visitor.
pub(crate) fn parse(raw: &str) -> Option<String> {
    if raw.len() > 2048
        || raw
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return None;
    }
    // URL parsers can repair a missing authority (e.g. https:///example.com).
    let (scheme, rest) = raw.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if !(scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        || authority.is_empty()
        || authority.contains('@')
    {
        return None;
    }
    let parsed = url::Url::parse(raw).ok()?;
    if !parsed.has_host() || parsed.as_str().len() > 2048 {
        return None;
    }
    Some(parsed.into())
}

pub(crate) fn valid_site_link(url: &str) -> bool {
    site_link(url).is_some()
}

/// Validate a same-origin path or canonicalize an absolute public link.
pub fn site_link(url: &str) -> Option<std::borrow::Cow<'_, str>> {
    let local = url.starts_with('/')
        && !url.starts_with("//")
        && url.len() <= 2048
        && !url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\');
    if local {
        Some(std::borrow::Cow::Borrowed(url))
    } else {
        parse(url).map(std::borrow::Cow::Owned)
    }
}
