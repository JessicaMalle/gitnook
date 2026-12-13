use axum::{
    body::Body,
    extract::Request,
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::Next,
    response::Response,
};
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
struct RateEntry {
    failures: u32,
    strikes: u32,
    first_at: Instant,
    blocked_until: Option<Instant>,
}

#[derive(Clone)]
pub struct AuthRateLimiter {
    inner: Arc<Mutex<HashMap<String, RateEntry>>>,
}

impl Default for AuthRateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

impl AuthRateLimiter {
    const MAX_ATTEMPTS: u32 = 6;
    const WINDOW: Duration = Duration::from_secs(60);
    const PRUNE_AGE: Duration = Duration::from_secs(90_000);

    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn block_duration_for_strike(strike: u32) -> Duration {
        match strike {
            0 | 1 => Duration::from_secs(60),
            2 => Duration::from_secs(300),
            3 => Duration::from_secs(1800),
            _ => Duration::from_secs(86400),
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
            map.retain(|_, e| {
                let block_active = e.blocked_until.is_some_and(|until| now < until);
                block_active || now.duration_since(e.first_at) <= Self::PRUNE_AGE
            });
        }
        if let Some(entry) = map.get_mut(ip) {
            if let Some(until) = entry.blocked_until {
                if now < until {
                    let secs = until.duration_since(now).as_secs().max(1);
                    return Err(secs);
                }
                entry.failures = 0;
                entry.first_at = now;
                entry.blocked_until = None;
            } else if now.duration_since(entry.first_at) > Self::WINDOW {
                entry.failures = 0;
                entry.first_at = now;
            }
        }
        Ok(())
    }

    pub fn record_failure_with_log(&self, ip: &str, service: &str, detail: &str) {
        eprintln!("[SECURITY] AUTH_FAIL service={service} ip={ip} detail={detail}");
        self.record_failure_internal(ip, Some(service));
    }

    fn record_failure_internal(&self, ip: &str, service: Option<&str>) {
        let Ok(mut map) = self.inner.lock() else {
            return;
        };
        let now = Instant::now();
        let entry = map.entry(ip.to_string()).or_insert(RateEntry {
            failures: 0,
            strikes: 0,
            first_at: now,
            blocked_until: None,
        });
        if now.duration_since(entry.first_at) > Self::WINDOW && entry.blocked_until.is_none() {
            entry.failures = 0;
            entry.first_at = now;
        }
        entry.failures = entry.failures.saturating_add(1);
        if entry.failures >= Self::MAX_ATTEMPTS {
            entry.strikes = entry.strikes.saturating_add(1);
            let dur = Self::block_duration_for_strike(entry.strikes);
            entry.blocked_until = Some(now + dur);
            entry.failures = 0;
            if let Some(svc) = service {
                eprintln!(
                    "[SECURITY] IP_BLOCKED service={svc} ip={ip} duration_secs={} strike={}",
                    dur.as_secs(),
                    entry.strikes
                );
            }
        }
    }

    pub fn record_success(&self, ip: &str) {
        if let Ok(mut map) = self.inner.lock() {
            map.remove(ip);
        }
    }
}

#[derive(Clone)]
pub struct PendingTotpStore {
    inner: Arc<Mutex<HashMap<String, (i64, Instant)>>>,
}

impl Default for PendingTotpStore {
    fn default() -> Self {
        Self::new()
    }
}

impl PendingTotpStore {
    const TTL: Duration = Duration::from_secs(300);

    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn hash_key(token: &str) -> String {
        let digest = Sha256::digest(token.as_bytes());
        hex::encode(digest)
    }

    pub fn create(&self, user_id: i64) -> String {
        let mut bytes = [0u8; 24];
        rand::thread_rng().fill_bytes(&mut bytes);
        let raw = format!("gn2fa_{}", hex::encode(bytes));
        let key = Self::hash_key(&raw);
        let now = Instant::now();
        if let Ok(mut map) = self.inner.lock() {
            map.retain(|_, (_, created)| now.duration_since(*created) <= Self::TTL);
            map.insert(key, (user_id, now));
        }
        raw
    }

    pub fn peek_user_id(&self, token: &str) -> Option<i64> {
        let key = Self::hash_key(token);
        let now = Instant::now();
        let mut map = self.inner.lock().ok()?;
        map.retain(|_, (_, created)| now.duration_since(*created) <= Self::TTL);
        map.get(&key).map(|(uid, _)| *uid)
    }

    pub fn consume(&self, token: &str) -> Option<i64> {
        let key = Self::hash_key(token);
        let now = Instant::now();
        let mut map = self.inner.lock().ok()?;
        map.retain(|_, (_, created)| now.duration_since(*created) <= Self::TTL);
        map.remove(&key).map(|(uid, _)| uid)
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
    fn rate_limiter_escalates_and_resets_on_success() {
        let limiter = AuthRateLimiter::new();
        let ip = "198.51.100.42";
        assert!(limiter.check_allowed(ip).is_ok());

        for _ in 0..6 {
            limiter.record_failure_with_log(ip, "test", "bad_pass");
        }
        let err1 = limiter.check_allowed(ip).unwrap_err();
        assert!(err1 <= 60 && err1 >= 59);

        assert_eq!(AuthRateLimiter::block_duration_for_strike(1).as_secs(), 60);
        assert_eq!(AuthRateLimiter::block_duration_for_strike(2).as_secs(), 300);
        assert_eq!(AuthRateLimiter::block_duration_for_strike(3).as_secs(), 1800);
        assert_eq!(AuthRateLimiter::block_duration_for_strike(4).as_secs(), 86400);

        limiter.record_success(ip);
        assert!(limiter.check_allowed(ip).is_ok());
    }

    #[test]
    fn pending_totp_store_peek_and_consume() {
        let store = PendingTotpStore::new();
        let tok = store.create(42);
        assert_eq!(store.peek_user_id(&tok), Some(42));
        assert_eq!(store.consume(&tok), Some(42));
        assert_eq!(store.peek_user_id(&tok), None);
    }
}
