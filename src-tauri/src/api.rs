//! Rate-limited, browser-impersonating HTTP client for cdn.tsetmc.com/api (geo-block tolerant, CORS-free).

use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

use serde_json::Value;
use thiserror::Error;
use tokio::sync::Mutex;

#[derive(Debug, Error)]
pub enum ApiError {
    #[error("network/timeout after retries: {0}")]
    Network(String),
    #[error("HTTP {status} from TSETMC ({url})")]
    Http { status: u16, url: String },
    #[error("malformed response: {0}")]
    Malformed(String),
}

/// The free public API host (no registration); overridable to api.tsetmc.com later if needed.
pub const DEFAULT_BASE: &str = "https://cdn.tsetmc.com/api";

pub struct TsetmcClient {
    inner: reqwest::Client,
    base: String,
    /// Minimum interval between any two requests (politeness / anti-ban).
    min_interval: Duration,
    /// Hard timeout per request.
    timeout: Duration,
    gate: Arc<Mutex<Instant>>,
    /// Total requests issued (diagnostics).
    pub requests: AtomicU64,
}

impl TsetmcClient {
    pub fn new(base: &str, req_per_sec: f64, timeout_secs: u64) -> Self {
        let inner = reqwest::Client::builder()
            .user_agent(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                 (KHTML, like Gecko) Chrome/124.0 Safari/537.36",
            )
            .timeout(Duration::from_secs(timeout_secs))
            .gzip(true)
            .build()
            .expect("reqwest client build");
        Self {
            inner,
            base: base.trim_end_matches('/').to_string(),
            min_interval: Duration::from_secs_f64(1.0 / req_per_sec.max(0.05)),
            timeout: Duration::from_secs(timeout_secs),
            gate: Arc::new(Mutex::new(Instant::now() - Duration::from_secs(60))),
            requests: AtomicU64::new(0),
        }
    }

    /// GET a JSON endpoint and unwrap its single named envelope (e.g. {"closingPriceInfo": {...}}).
    pub async fn get_envelope(&self, path: &str, envelope: &str) -> Result<Value, ApiError> {
        let raw = self.get_raw(path).await?;
        let obj = raw
            .as_object()
            .ok_or_else(|| ApiError::Malformed(format!("{path}: not a JSON object")))?;
        Ok(obj
            .get(envelope)
            .cloned()
            .unwrap_or_else(|| Value::Null))
    }

    /// GET a JSON endpoint returning the whole body.
    pub async fn get_raw(&self, path: &str) -> Result<Value, ApiError> {
        let url = format!("{}{}", self.base, path);
        // Rate limit: hold the gate, sleep the remainder, release.
        {
            let mut next = self.gate.lock().await;
            let now = Instant::now();
            if *next > now {
                tokio::time::sleep(*next - now).await;
            }
            *next = Instant::now() + self.min_interval;
        }
        self.requests.fetch_add(1, Ordering::Relaxed);

        let mut last_err = None;
        for attempt in 0..2u32 {
            if attempt > 0 {
                // exponential-ish backoff observed in the wild: 0.6 * 2^n
                tokio::time::sleep(Duration::from_millis(600 * (1 << attempt))).await;
            }
            let resp = self
                .inner
                .get(&url)
                .header("Referer", "https://www.tsetmc.com/")
                .header("Accept", "application/json, text/plain, */*")
                .header("Accept-Language", "fa-IR,fa;q=0.9,en;q=0.8")
                .send()
                .await;
            match resp {
                Ok(r) => {
                    let status = r.status().as_u16();
                    if (200..300).contains(&status) {
                        let text = r
                            .text()
                            .await
                            .map_err(|e| ApiError::Network(e.to_string()))?;
                        return serde_json::from_str(&text).map_err(|e| ApiError::Malformed(e.to_string()));
                    }
                    // 429/5xx: retry once after backoff; other 4xx are fatal.
                    if status == 429 || (500..600).contains(&status) {
                        last_err = Some(ApiError::Http { status, url: url.clone() });
                        continue;
                    }
                    return Err(ApiError::Http { status, url });
                }
                Err(e) => {
                    last_err = Some(ApiError::Network(e.to_string()));
                    continue;
                }
            }
        }
        Err(last_err.unwrap_or_else(|| ApiError::Network("unknown failure".into())))
    }
}
