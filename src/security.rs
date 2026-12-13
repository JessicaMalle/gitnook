use axum::{
    body::Body,
    extract::Request,
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::Next,
    response::Response,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct AuthRateLimiter {
    inner: Arc<Mutex<HashMap<String, (u32, Instant, Option<Instant>)>>>,
}

impl Default for AuthRateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

impl AuthRateLimiter {
    const MAX_ATTEMPTS: u32 = 8;
    const WINDOW: Duration = Duration::from_secs(60);
    const BLOCK_DURATION: Duration = Duration::from_secs(60);
    const PRUNE_AGE: Duration = Duration::from_secs(300);

    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn client_ip(headers: &HeaderMap) -> String {
        if let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
            if let Some(first) = xff.split(',').next().map(str::trim).filter(|s| !s.is_empty()) {
                return first.to_string();
            }
        }
        if let Some(xri) = headers.get("x-real-ip").and_then(|v| v.to_str().ok()) {
            let trimmed = xri.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        "local".to_string()
    }

    pub fn check_allowed(&self, ip: &str) -> Result<(), u64> {
        let Ok(mut map) = self.inner.lock() else {
            return Ok(());
        };
        let now = Instant::now();
        if map.len() > 256 {
            map.retain(|_, (_, first_at, blocked_until)| {
                let block_active = blocked_until.is_some_and(|until| now < until);
                block_active || now.duration_since(*first_at) <= Self::PRUNE_AGE
            });
        }
        if let Some((count, first_at, blocked_until)) = map.get_mut(ip) {
            if let Some(until) = *blocked_until {
                if now < until {
                    let secs = until.duration_since(now).as_secs().max(1);
                    return Err(secs);
                }
                *count = 0;
                *first_at = now;
                *blocked_until = None;
            } else if now.duration_since(*first_at) > Self::WINDOW {
                *count = 0;
                *first_at = now;
            }
        }
        Ok(())
    }

    pub fn record_failure(&self, ip: &str) {
        let Ok(mut map) = self.inner.lock() else {
            return;
        };
        let now = Instant::now();
        let entry = map.entry(ip.to_string()).or_insert((0, now, None));
        if now.duration_since(entry.1) > Self::WINDOW && entry.2.is_none() {
            entry.0 = 0;
            entry.1 = now;
        }
        entry.0 = entry.0.saturating_add(1);
        if entry.0 >= Self::MAX_ATTEMPTS {
            entry.2 = Some(now + Self::BLOCK_DURATION);
        }
    }

    pub fn record_success(&self, ip: &str) {
        if let Ok(mut map) = self.inner.lock() {
            map.remove(ip);
        }
    }
}

pub async fn security_headers_middleware(req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    let headers = res.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(
        header::HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), geolocation=(), microphone=()"),
    );
    headers.insert(
        header::HeaderName::from_static("cross-origin-opener-policy"),
        HeaderValue::from_static("same-origin-allow-popups"),
    );
    headers.insert(
        header::HeaderName::from_static("cross-origin-resource-policy"),
        HeaderValue::from_static("same-origin"),
    );
    if !headers.contains_key(header::CONTENT_SECURITY_POLICY) {
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(
                "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' https: data:; font-src 'self' data:; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'",
            ),
        );
    }
    res
}

pub async fn csrf_api_middleware(req: Request, next: Next) -> Response {
    let sec_fetch_site = req
        .headers()
        .get("sec-fetch-site")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .unwrap_or("");

    if sec_fetch_site.eq_ignore_ascii_case("cross-site") {
        let mut res = Response::builder()
            .status(StatusCode::FORBIDDEN)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"error":"Requête cross-site refusée (CSRF)"}"#))
            .unwrap();
        res.headers_mut()
            .insert(header::VARY, HeaderValue::from_static("Sec-Fetch-Site"));
        return res;
    }

    let is_mutating = matches!(
        *req.method(),
        Method::POST | Method::PATCH | Method::PUT | Method::DELETE
    );
    let has_bearer_auth = req.headers().contains_key(header::AUTHORIZATION);
    if is_mutating && !has_bearer_auth {
        let requested_with = req
            .headers()
            .get("x-requested-with")
            .and_then(|v| v.to_str().ok())
            .map(str::trim);
        if requested_with != Some("GitNook") {
            let mut res = Response::builder()
                .status(StatusCode::FORBIDDEN)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"error":"En-tête X-Requested-With requis"}"#,
                ))
                .unwrap();
            res.headers_mut()
                .insert(header::VARY, HeaderValue::from_static("Sec-Fetch-Site"));
            return res;
        }
    }

    let mut res = next.run(req).await;
    res.headers_mut()
        .insert(header::VARY, HeaderValue::from_static("Sec-Fetch-Site"));
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limiter_blocks_after_max_failures_and_resets_on_success() {
        let limiter = AuthRateLimiter::new();
        let ip = "198.51.100.42";
        assert!(limiter.check_allowed(ip).is_ok());

        for _ in 0..8 {
            limiter.record_failure(ip);
        }
        assert!(limiter.check_allowed(ip).is_err());

        limiter.record_success(ip);
        assert!(limiter.check_allowed(ip).is_ok());
    }
}
