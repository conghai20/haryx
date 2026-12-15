//! The cli-chat-proxy override (`GROK_CLI_CHAT_PROXY_BASE_URL`, then `GROK_PROXY_URL`, as Grok
//! reads them). Every slot's bearer token goes to this host, so HaryX takes an override only when
//! it is `https://` with no user info, or `http://` to this machine (for a local test proxy).
//! Anything else is ignored for Grok's own host, with a warning for `list` and `doctor`.

use super::billing::PROXY_BASE;

/// The variables Grok moves its proxy with, in the order it reads them.
pub const VARS: [&str; 2] = ["GROK_CLI_CHAT_PROXY_BASE_URL", "GROK_PROXY_URL"];

const LOOPBACK_HOSTS: [&str; 3] = ["127.0.0.1", "::1", "localhost"];

/// The proxy base to use, and a warning when an override was refused. The first set, non-empty
/// variable wins, as in Grok; its value never appears in the warning.
pub fn pick(vars: &[(&str, Option<&str>)]) -> (String, Option<String>) {
    let chosen = vars.iter().find_map(|(name, value)| {
        let v = (*value)?.trim().trim_end_matches('/');
        (!v.is_empty()).then_some((*name, v))
    });
    match chosen {
        None => (PROXY_BASE.into(), None),
        Some((_, url)) if check(url).is_ok() => (url.to_owned(), None),
        Some((name, url)) => {
            let why = check(url).err().unwrap_or_default();
            let warning = format!(
                "{name} is ignored ({why}), so HaryX reads Grok usage from {PROXY_BASE}. \
                 Use an https:// address, or http:// to 127.0.0.1, ::1 or localhost."
            );
            (PROXY_BASE.into(), Some(warning))
        }
    }
}

/// `Ok` when `url` may carry a bearer token: `https://host…` with no user info, or
/// `http://` to a loopback host. The error says why, without echoing the value.
pub fn check(url: &str) -> Result<(), String> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| "it has no scheme".to_owned())?;
    let secure = match scheme.to_ascii_lowercase().as_str() {
        "https" => true,
        "http" => false,
        _ => return Err("it is not an http(s) address".into()),
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return Err("it carries user info".into());
    }
    if authority
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return Err("its host is not valid".into());
    }
    let host = host_of(authority).ok_or_else(|| "it has no host".to_owned())?;
    if secure || LOOPBACK_HOSTS.contains(&host.to_ascii_lowercase().as_str()) {
        Ok(())
    } else {
        Err("http:// is allowed only to this machine".into())
    }
}

/// The host of `host[:port]` or `[v6][:port]`, `None` when empty or malformed.
fn host_of(authority: &str) -> Option<&str> {
    let host = match authority.strip_prefix('[') {
        Some(v6) => {
            let (host, after) = v6.split_once(']')?;
            if !(after.is_empty() || after.starts_with(':')) {
                return None;
            }
            host
        }
        None => authority.split(':').next()?,
    };
    (!host.is_empty()).then_some(host)
}
