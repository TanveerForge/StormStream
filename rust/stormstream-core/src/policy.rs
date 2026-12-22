use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use url::{Host, Url};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressClass {
    Loopback,
    Private,
    LinkLocal,
    Reserved,
    Multicast,
    Public,
}

impl AddressClass {
    pub fn as_str(&self) -> &'static str {
        match self {
            AddressClass::Loopback => "loopback",
            AddressClass::Private => "private",
            AddressClass::LinkLocal => "link-local",
            AddressClass::Reserved => "reserved",
            AddressClass::Multicast => "multicast",
            AddressClass::Public => "public",
        }
    }
}

pub fn normalize_domain_pattern(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (prefix, rest) = if let Some(r) = trimmed.strip_prefix("*.") {
        ("*.", r)
    } else if let Some(r) = trimmed.strip_prefix('.') {
        (".", r)
    } else {
        ("", trimmed)
    };
    let clean = rest.trim_end_matches('.');
    if clean.is_empty() || clean.contains('/') || clean.contains(' ') || clean.contains(':') || clean.contains('?') || clean.contains('#') {
        return None;
    }
    let host = match Host::parse(clean) {
        Ok(Host::Domain(d)) => d.to_ascii_lowercase(),
        _ => return None,
    };
    if host.is_empty() || host.contains('*') {
        return None;
    }
    Some(format!("{prefix}{host}"))
}

pub fn is_subdomain_only_pattern(pattern: &str) -> bool {
    pattern.starts_with("*.") || pattern.starts_with('.')
}

pub fn normalize_host(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('.');
    if trimmed.is_empty() {
        return None;
    }
    // Strip brackets on IPv6 literals if present
    if let Some(inner) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        return Some(inner.to_ascii_lowercase());
    }
    match Host::parse(trimmed) {
        Ok(Host::Domain(d)) => Some(d.to_ascii_lowercase()),
        Ok(Host::Ipv4(ip)) => Some(ip.to_string()),
        Ok(Host::Ipv6(ip)) => Some(ip.to_string()),
        Err(_) => None,
    }
}

pub fn host_from_url(raw_url: &str) -> Option<String> {
    let parsed = Url::parse(raw_url).ok()?;
    match parsed.host()? {
        Host::Domain(d) => Some(d.trim_end_matches('.').to_ascii_lowercase()),
        Host::Ipv4(ip) => Some(ip.to_string()),
        Host::Ipv6(ip) => Some(ip.to_string()),
    }
}

pub fn domain_pattern_matches(host: &str, pattern: &str) -> bool {
    let Some(norm_pattern) = normalize_domain_pattern(pattern) else {
        return false;
    };
    let Some(norm_host) = normalize_host(host) else {
        return false;
    };
    if let Some(suffix) = norm_pattern.strip_prefix("*.") {
        norm_host.len() > suffix.len() && norm_host.ends_with(&format!(".{suffix}"))
    } else if let Some(suffix) = norm_pattern.strip_prefix('.') {
        norm_host.len() > suffix.len() && norm_host.ends_with(&format!(".{suffix}"))
    } else {
        norm_host == norm_pattern || norm_host.ends_with(&format!(".{norm_pattern}"))
    }
}

pub fn is_host_allowed(host: &str, allowed_patterns: &[String]) -> bool {
    if allowed_patterns.is_empty() {
        return true;
    }
    allowed_patterns
        .iter()
        .any(|pat| domain_pattern_matches(host, pat))
}

fn classify_ipv4(ip: Ipv4Addr) -> AddressClass {
    let [a, b, c, _d] = ip.octets();
    if a == 127 {
        return AddressClass::Loopback;
    }
    if a == 10 || (a == 172 && (16..=31).contains(&b)) || (a == 192 && b == 168) {
        return AddressClass::Private;
    }
    if a == 169 && b == 254 {
        return AddressClass::LinkLocal;
    }
    if (224..=239).contains(&a) {
        return AddressClass::Multicast;
    }
    if a == 0
        || (a == 100 && (64..=127).contains(&b)) // CGNAT RFC 6598
        || (a == 192 && b == 0 && c == 0)
        || (a == 192 && b == 0 && c == 2)
        || (a == 198 && (b == 18 || b == 19))
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113)
        || a >= 240
    {
        return AddressClass::Reserved;
    }
    AddressClass::Public
}

fn classify_ipv6(ip: Ipv6Addr) -> AddressClass {
    if ip.is_loopback() {
        return AddressClass::Loopback;
    }
    if ip.is_unspecified() {
        return AddressClass::Reserved;
    }
    if ip.is_multicast() {
        return AddressClass::Multicast;
    }
    // IPv4-mapped IPv6 (::ffff:a.b.c.d)
    if let Some(v4) = ip.to_ipv4_mapped() {
        return classify_ipv4(v4);
    }
    let segs = ip.segments();
    // Unique local fc00::/7
    if (segs[0] & 0xfe00) == 0xfc00 {
        return AddressClass::Private;
    }
    // Link-local fe80::/10
    if (segs[0] & 0xffc0) == 0xfe80 {
        return AddressClass::LinkLocal;
    }
    // Special/transition prefixes: 6to4 (2002::/16), NAT64 (64:ff9b::/96), Teredo (2001:0000::/32), doc (2001:db8::/32)
    if segs[0] == 0x2002
        || (segs[0] == 0x0064 && segs[1] == 0xff9b && segs[2] == 0 && segs[3] == 0 && segs[4] == 0 && segs[5] == 0)
        || (segs[0] == 0x2001 && segs[1] == 0x0000)
        || (segs[0] == 0x2001 && segs[1] == 0x0db8)
        || (segs[0] == 0x0000 && segs[1] == 0 && segs[2] == 0 && segs[3] == 0 && segs[4] == 0 && segs[5] == 0)
    {
        return AddressClass::Reserved;
    }
    AddressClass::Public
}

pub fn classify_address(raw: &str) -> Option<AddressClass> {
    let clean = raw
        .trim()
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(raw.trim());
    let addr: IpAddr = clean.parse().ok()?;
    Some(match addr {
        IpAddr::V4(v4) => classify_ipv4(v4),
        IpAddr::V6(v6) => classify_ipv6(v6),
    })
}

pub fn is_address_allowed(raw: &str) -> bool {
    matches!(classify_address(raw), Some(AddressClass::Public))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyDecision {
    pub allowed: bool,
    pub reason: Option<String>,
    pub code: Option<&'static str>,
}

impl PolicyDecision {
    pub fn allow() -> Self {
        Self {
            allowed: true,
            reason: None,
            code: None,
        }
    }

    pub fn deny(code: &'static str, reason: impl Into<String>) -> Self {
        Self {
            allowed: false,
            reason: Some(reason.into()),
            code: Some(code),
        }
    }
}

pub fn check_request_target(raw_url: &str, allowed_domains: &[String]) -> PolicyDecision {
    let Ok(parsed) = Url::parse(raw_url) else {
        return PolicyDecision::deny("HTTP_INVALID_URL", format!("Invalid URL: {raw_url}"));
    };
    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        return PolicyDecision::deny(
            "HTTP_INVALID_URL",
            format!("Unsupported URL scheme '{scheme}'"),
        );
    }
    let Some(host) = parsed.host() else {
        return PolicyDecision::deny("HTTP_INVALID_URL", "URL has no host");
    };
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return PolicyDecision::deny("HTTP_INVALID_URL", "Embedded credentials in URL are forbidden");
    }
    let host_str = match host {
        Host::Ipv4(ip) => {
            if classify_ipv4(ip) != AddressClass::Public {
                return PolicyDecision::deny(
                    "HTTP_BLOCKED_ADDRESS",
                    format!("Blocked non-public IPv4 address {ip}"),
                );
            }
            ip.to_string()
        }
        Host::Ipv6(ip) => {
            if classify_ipv6(ip) != AddressClass::Public {
                return PolicyDecision::deny(
                    "HTTP_BLOCKED_ADDRESS",
                    format!("Blocked non-public IPv6 address {ip}"),
                );
            }
            ip.to_string()
        }
        Host::Domain(d) => {
            let lower = d.trim_end_matches('.').to_ascii_lowercase();
            if lower == "localhost" || lower.ends_with(".localhost") || lower.ends_with(".local") {
                return PolicyDecision::deny(
                    "HTTP_BLOCKED_ADDRESS",
                    format!("Blocked local hostname '{lower}'"),
                );
            }
            lower
        }
    };
    if !is_host_allowed(&host_str, allowed_domains) {
        return PolicyDecision::deny(
            "HTTP_BLOCKED_DOMAIN",
            format!("Host '{host_str}' is not in declared domains/mirrors/providers"),
        );
    }
    PolicyDecision::allow()
}
