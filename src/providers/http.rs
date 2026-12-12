// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! What the three newer providers share: an HTTPS client with a bearer key, bounded
//! retries (never for a call that creates something), no redirects, errors that never
//! contain the key, and the numeric identifiers the rest of the app uses.

use std::time::Duration;

use reqwest::Method;
use reqwest::blocking::Client as Http;
use serde_json::Value;

use crate::error::{Error, Result};
use crate::secrets::Secret;
use crate::store::sha256_hex;

const ATTEMPTS: u32 = 3;
/// A list that does not end is cut here.
pub const MAX_ROWS: usize = 2000;

pub struct ApiClient {
    name: &'static str,
    base: String,
    key: Secret,
    http: Http,
    backoff: Duration,
}

fn cloud(message: impl Into<String>) -> Error {
    Error::Cloud(message.into())
}

impl ApiClient {
    /// `base` must use HTTPS; plain HTTP is accepted only for this machine (tests).
    pub fn new(name: &'static str, base: &str, key: Secret, backoff: Duration) -> Result<Self> {
        if !base.starts_with("https://") && !base.starts_with("http://127.0.0.1:") {
            return Err(cloud(format!("the {name} address must use HTTPS")));
        }
        let http = Http::builder()
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| cloud(format!("cannot prepare the connection: {e}")))?;
        Ok(ApiClient {
            name,
            base: base.trim_end_matches('/').to_string(),
            key,
            http,
            backoff,
        })
    }

    /// Sends a request. `retry` is false for a call that creates a rental, which must
    /// never be sent twice. A 404 gives `None`; an empty answer gives `Some(Null)`.
    pub fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        retry: bool,
        headers: &[(&str, &str)],
    ) -> Result<Option<Value>> {
        let attempts = if retry { ATTEMPTS } else { 1 };
        let mut last = cloud(format!("{} did not answer", self.name));
        let mut asked = Duration::ZERO;
        for attempt in 0..attempts {
            if attempt > 0 {
                std::thread::sleep((self.backoff * attempt).max(asked));
            }
            let mut request = self
                .http
                .request(method.clone(), format!("{}{path}", self.base))
                .bearer_auth(self.key.expose());
            for (name, value) in headers {
                request = request.header(*name, *value);
            }
            if let Some(body) = body {
                request = request.json(body);
            }
            let response = match request.send() {
                Ok(response) => response,
                Err(e) => {
                    last = cloud(self.key.redact(&format!("cannot reach {}: {e}", self.name)));
                    continue;
                }
            };
            let status = response.status().as_u16();
            match status {
                200..=299 => {
                    let text = response.text().unwrap_or_default();
                    if text.trim().is_empty() {
                        return Ok(Some(Value::Null));
                    }
                    return serde_json::from_str(&text)
                        .map(Some)
                        .map_err(|_| cloud(format!("{} sent an unreadable answer", self.name)));
                }
                401 | 403 => {
                    return Err(cloud(format!(
                        "{} refused the API key: check it in Settings and its permissions",
                        self.name
                    )));
                }
                404 => return Ok(None),
                429 => {
                    let seconds = retry_after(&response);
                    if seconds > MAX_RETRY_AFTER {
                        return Err(rate_limited(self.name, seconds));
                    }
                    asked = Duration::from_secs(seconds);
                    last = rate_limited(self.name, seconds);
                }
                _ => {
                    let detail: String = response
                        .text()
                        .unwrap_or_default()
                        .chars()
                        .take(200)
                        .collect();
                    last = cloud(
                        self.key
                            .redact(&format!("{} answered {status}: {detail}", self.name)),
                    );
                    if status < 500 {
                        break;
                    }
                }
            }
        }
        Err(last)
    }

    /// Like [`ApiClient::send`], but a 404 is an error.
    pub fn expect(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        retry: bool,
        headers: &[(&str, &str)],
    ) -> Result<Value> {
        self.send(method, path, body, retry, headers)?
            .ok_or_else(|| cloud(format!("{} does not know this address (404)", self.name)))
    }
}

/// The identifier the app uses for a text identifier of a provider: stable, the same
/// in every run, below 2^53 so that it survives any number format.
pub fn numeric_id(real: &str) -> u64 {
    let hash = sha256_hex(real.as_bytes());
    (u64::from_str_radix(&hash[..14], 16).unwrap_or(1) & ((1u64 << 53) - 1)).max(1)
}

/// The rows of a list answer: the answer itself, or the array under a usual key.
pub fn rows<'a>(answer: &'a Value, keys: &[&str]) -> &'a [Value] {
    if let Some(list) = answer.as_array() {
        return list;
    }
    keys.iter()
        .find_map(|k| answer[*k].as_array())
        .map_or(&[], Vec::as_slice)
}

/// A text or a number as text.
pub fn as_text(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// A finite, non-negative number.
pub fn amount(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite() && *n >= 0.0)
}

/// `YYYY-MM-DDTHH:MM:SSZ` for seconds since the Unix epoch.
pub fn rfc3339(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// The longest wait a provider may ask for before the call is given up.
pub const MAX_RETRY_AFTER: u64 = 30;

/// The seconds a 429 answer asks to wait (`Retry-After`), 0 when it says nothing.
pub fn retry_after(response: &reqwest::blocking::Response) -> u64 {
    response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0)
}

pub fn rate_limited(name: &str, seconds: u64) -> crate::error::Error {
    crate::error::Error::RateLimited {
        name: name.to_string(),
        seconds,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_stable_and_small() {
        assert_eq!(numeric_id("pod-1"), numeric_id("pod-1"));
        assert_ne!(numeric_id("pod-1"), numeric_id("pod-2"));
        assert!(numeric_id("x") < 1 << 53 && numeric_id("x") > 0);
    }

    #[test]
    fn dates_are_written_in_utc() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_800_000_000), "2027-01-15T08:00:00Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn list_rows_are_found_under_usual_keys() {
        let a: Value = serde_json::json!([1, 2]);
        assert_eq!(rows(&a, &["x"]).len(), 2);
        let b: Value = serde_json::json!({"data": [1]});
        assert_eq!(rows(&b, &["items", "data"]).len(), 1);
        assert!(rows(&serde_json::json!({}), &["data"]).is_empty());
        assert_eq!(as_text(&serde_json::json!(7)).as_deref(), Some("7"));
        assert!(as_text(&serde_json::json!("")).is_none());
        assert!(amount(&serde_json::json!(-1.0)).is_none());
    }

    #[test]
    fn plain_http_is_refused_except_for_this_machine() {
        let key = Secret::new("k");
        assert!(ApiClient::new("X", "http://example.com", key.clone(), Duration::ZERO).is_err());
        assert!(ApiClient::new("X", "http://127.0.0.1:9", key, Duration::ZERO).is_ok());
    }
}
