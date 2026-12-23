//! Checks applied to every value before it reaches SQL, whoever supplied it:
//! the UI, a CSV file or an AI agent.

use url::Url;

use crate::{Error, Result};

const SHORT: usize = 500;
const LONG: usize = 50_000;

fn limited(label: &str, value: Option<&str>, max: usize) -> Result<Option<String>> {
    match value.map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) if v.chars().count() > max => {
            Err(Error::invalid(format!("{label} is too long (maximum {max} characters).")))
        }
        v => Ok(v.map(str::to_owned)),
    }
}

/// Trimmed single-line value; blank becomes `None`.
pub fn text(label: &str, value: Option<&str>) -> Result<Option<String>> {
    limited(label, value, SHORT)
}

pub fn long_text(label: &str, value: Option<&str>) -> Result<Option<String>> {
    limited(label, value, LONG)
}

pub fn required(label: &str, value: &str) -> Result<String> {
    text(label, Some(value))?.ok_or_else(|| Error::invalid(format!("{label} is required.")))
}

pub fn email(value: Option<&str>) -> Result<Option<String>> {
    let Some(v) = text("Email", value)? else { return Ok(None) };
    let valid = v.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty()
            && domain.contains('.')
            && !domain.contains('@')
            && domain.split('.').all(|part| !part.is_empty())
    }) && !v.contains(|c: char| c.is_whitespace() || c.is_control() || "<>,;\"".contains(c));
    if valid { Ok(Some(v)) } else { Err(Error::invalid(format!("\"{v}\" is not a valid email address."))) }
}

/// Accepts `example.com` or a full address. Only http and https are allowed,
/// because these values are later opened in the user's browser.
pub fn web_url(label: &str, value: Option<&str>) -> Result<Option<String>> {
    let Some(v) = text(label, value)? else { return Ok(None) };
    let candidate = if v.contains("://") { v.clone() } else { format!("https://{v}") };
    match Url::parse(&candidate) {
        Ok(url) if matches!(url.scheme(), "http" | "https") && url.host_str().is_some_and(|h| h.contains('.')) => {
            Ok(Some(url.to_string()))
        }
        _ => Err(Error::invalid(format!("{label}: \"{v}\" is not a valid web address."))),
    }
}

pub fn domain(url: Option<&str>) -> Option<String> {
    let url = Url::parse(url?).ok()?;
    let host = url.host_str()?;
    Some(host.strip_prefix("www.").unwrap_or(host).to_lowercase())
}

pub fn currency(value: &str) -> Result<String> {
    let v = value.trim().to_uppercase();
    if v.len() == 3 && v.bytes().all(|b| b.is_ascii_uppercase()) {
        Ok(v)
    } else {
        Err(Error::invalid("Currency must be a three-letter code such as USD."))
    }
}

pub fn percent(label: &str, value: i64) -> Result<i64> {
    if (0..=100).contains(&value) {
        Ok(value)
    } else {
        Err(Error::invalid(format!("{label} must be between 0 and 100.")))
    }
}

pub fn one_of(label: &str, value: &str, allowed: &[&str]) -> Result<()> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(Error::invalid(format!("{label} must be one of: {}.", allowed.join(", "))))
    }
}

/// `YYYY-MM-DD`, or a UTC timestamp starting with one. SQLite would otherwise
/// store any string and sort it wrongly.
pub fn date(label: &str, value: Option<&str>) -> Result<Option<String>> {
    let Some(v) = text(label, value)? else { return Ok(None) };
    let b = v.as_bytes();
    let number = |range: std::ops::Range<usize>| v.get(range).and_then(|s| s.parse::<u32>().ok());
    let valid = b.len() >= 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b[..4].iter().all(u8::is_ascii_digit)
        && number(5..7).is_some_and(|m| (1..=12).contains(&m))
        && number(8..10).is_some_and(|d| (1..=31).contains(&d))
        && (b.len() == 10 || (b[10] == b'T' && v.ends_with('Z')));
    if valid { Ok(Some(v)) } else { Err(Error::invalid(format!("{label} is not a valid date."))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emails() {
        assert_eq!(email(Some(" a@b.co ")).unwrap().as_deref(), Some("a@b.co"));
        assert_eq!(email(Some("  ")).unwrap(), None);
        for bad in ["a", "a@b", "@b.co", "a@b..co", "a b@c.co", "a@b.co, c@d.co", "a@b@c.co", "a\r\nBcc:x@y.co"] {
            assert!(email(Some(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn urls_only_allow_web_schemes() {
        assert_eq!(web_url("Website", Some("Acme.com")).unwrap().as_deref(), Some("https://acme.com/"));
        for bad in ["javascript:alert(1)", "file:///c:/x", "javascript://a.b/%0aalert(1)", "localhost", "not a url"] {
            assert!(web_url("Website", Some(bad)).is_err(), "{bad}");
        }
        assert_eq!(domain(Some("https://www.Acme.com/about")).as_deref(), Some("acme.com"));
    }

    #[test]
    fn dates() {
        assert!(date("Date", Some("2026-02-03")).is_ok());
        assert!(date("Date", Some("2026-02-03T10:00:00.000Z")).is_ok());
        for bad in ["03/02/2026", "2026-13-01", "2026-02-03T10:00:00+02:00", "2026-1-1", "éééééé"] {
            assert!(date("Date", Some(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn length_is_limited() {
        assert!(text("Name", Some(&"x".repeat(501))).is_err());
        assert!(long_text("Note", Some(&"x".repeat(501))).is_ok());
    }
}
