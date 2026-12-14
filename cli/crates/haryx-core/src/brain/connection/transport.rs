//! The HTTP side shared by the Notion and Excalidraw+ remotes: bearer-token JSON requests, paced
//! under the service's rate limit, with one wait on `429 Retry-After`, and a per-tick budget.

use std::time::{Duration, Instant};

use serde_json::Value;

use super::RemoteError;
use crate::oauth::http::{self, FetchError};

const HTTP_TIMEOUT: Duration = Duration::from_secs(30);
/// The longest `Retry-After` waited for inside a tick; longer, the rest waits for the next tick.
const MAX_RETRY_WAIT: Duration = Duration::from_secs(60);

/// A service's refusal, as its JSON error body says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub status: u16,
    pub code: String,
    pub message: String,
}

impl Refusal {
    /// 401: the token; 404 or 403: this item is gone or not shared; the rest as said.
    pub fn into_error(self, what: &str) -> RemoteError {
        match self.status {
            401 => RemoteError::Auth(format!("the {what} token was refused: {}", self.message)),
            403 | 404 => RemoteError::Gone(self.message),
            429 => RemoteError::Budget,
            _ => RemoteError::Other(format!(
                "{what} said {} {}: {}",
                self.status, self.code, self.message
            )),
        }
    }
}

/// One JSON request; the tests answer from memory.
pub trait Transport {
    fn call(&mut self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, CallError>;
    /// A file at a signed URL, fetched without the token.
    fn download(&mut self, url: &str) -> Result<Vec<u8>, CallError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallError {
    Refused(Refusal),
    Network(String),
}

impl CallError {
    pub fn into_error(self, what: &str) -> RemoteError {
        match self {
            CallError::Refused(r) => r.into_error(what),
            CallError::Network(m) => RemoteError::Network(m),
        }
    }
}

/// The real transport: `base` + path, `Authorization: Bearer`, the service's extra headers.
pub struct HttpTransport {
    base: String,
    auth: String,
    extra: Vec<(&'static str, String)>,
    /// Least time between two requests.
    gap: Duration,
    last: Option<Instant>,
    /// Requests left this tick.
    budget: usize,
}

impl HttpTransport {
    pub fn new(
        base: &str,
        token: &str,
        extra: Vec<(&'static str, String)>,
        gap: Duration,
        budget: usize,
    ) -> Self {
        HttpTransport {
            base: base.trim_end_matches('/').to_owned(),
            auth: format!("Bearer {token}"),
            extra,
            gap,
            last: None,
            budget,
        }
    }

    fn pace(&mut self) -> Result<(), CallError> {
        if self.budget == 0 {
            return Err(CallError::Refused(Refusal {
                status: 429,
                code: "budget".into(),
                message: "request budget spent".into(),
            }));
        }
        self.budget -= 1;
        if let Some(last) = self.last {
            let since = last.elapsed();
            if since < self.gap {
                std::thread::sleep(self.gap - since);
            }
        }
        self.last = Some(Instant::now());
        Ok(())
    }

    fn once(&mut self, method: &str, url: &str, body: Option<&[u8]>) -> Result<Value, Attempt> {
        let mut headers: Vec<(&str, &str)> = vec![
            ("authorization", self.auth.as_str()),
            ("accept", "application/json"),
        ];
        if body.is_some() {
            headers.push(("content-type", "application/json"));
        }
        headers.extend(self.extra.iter().map(|(k, v)| (*k, v.as_str())));
        match http::send(method, url, &headers, body, HTTP_TIMEOUT) {
            Ok(resp) if resp.body.is_empty() => Ok(Value::Null),
            Ok(resp) => resp
                .json()
                .map_err(|e| Attempt::Failed(CallError::Network(e.to_string()))),
            Err(FetchError::Http {
                status,
                body,
                headers,
            }) => {
                let retry = headers
                    .get("retry-after")
                    .and_then(|v| v.trim().parse::<u64>().ok())
                    .map(Duration::from_secs);
                let refusal = refusal(status, &String::from_utf8_lossy(&body));
                match retry {
                    Some(wait) if matches!(status, 429 | 529) && wait <= MAX_RETRY_WAIT => {
                        Err(Attempt::Wait(wait, refusal))
                    }
                    _ => Err(Attempt::Failed(CallError::Refused(refusal))),
                }
            }
            Err(e) => Err(Attempt::Failed(CallError::Network(e.to_string()))),
        }
    }
}

enum Attempt {
    Wait(Duration, Refusal),
    Failed(CallError),
}

impl Transport for HttpTransport {
    fn call(&mut self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, CallError> {
        let url = format!("{}{path}", self.base);
        let bytes = body.map(|b| serde_json::to_vec(b).unwrap_or_default());
        self.pace()?;
        match self.once(method, &url, bytes.as_deref()) {
            Ok(v) => Ok(v),
            Err(Attempt::Failed(e)) => Err(e),
            Err(Attempt::Wait(wait, refusal)) => {
                std::thread::sleep(wait);
                self.pace()?;
                match self.once(method, &url, bytes.as_deref()) {
                    Ok(v) => Ok(v),
                    Err(Attempt::Failed(e)) => Err(e),
                    Err(Attempt::Wait(..)) => Err(CallError::Refused(refusal)),
                }
            }
        }
    }

    fn download(&mut self, url: &str) -> Result<Vec<u8>, CallError> {
        self.pace()?;
        http::send("GET", url, &[], None, HTTP_TIMEOUT)
            .map(|r| r.body)
            .map_err(|e| CallError::Network(e.to_string()))
    }
}

/// `{code, message}` from the JSON error body; the status alone when there is none.
fn refusal(status: u16, body: &str) -> Refusal {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let text = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let message = [text("message"), text("error"), text("detail")]
        .into_iter()
        .find(|m| !m.is_empty())
        .unwrap_or_else(|| format!("HTTP {status}"));
    Refusal {
        status,
        code: text("code"),
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusals_read_the_error_body() {
        let r = refusal(
            404,
            r#"{"object":"error","status":404,"code":"object_not_found","message":"Could not find page"}"#,
        );
        assert_eq!(r.code, "object_not_found");
        assert_eq!(r.message, "Could not find page");
        assert!(matches!(r.into_error("Notion"), RemoteError::Gone(_)));
        assert!(matches!(
            refusal(401, "").into_error("Notion"),
            RemoteError::Auth(m) if m.contains("HTTP 401")
        ));
    }

    #[test]
    fn a_spent_budget_sends_nothing() {
        let mut t = HttpTransport::new("http://127.0.0.1:9", "t", vec![], Duration::ZERO, 0);
        assert!(matches!(
            t.call("GET", "/x", None),
            Err(CallError::Refused(Refusal { status: 429, .. }))
        ));
    }
}
