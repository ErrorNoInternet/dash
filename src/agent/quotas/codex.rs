use anyhow::{Context, Result};
use jiff::Timestamp;
use serde::Deserialize;

use super::credentials;
use crate::protocol::Window;

#[derive(Deserialize)]
struct Credentials {
    tokens: Tokens,
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    account_id: String,
}

#[derive(Deserialize)]
struct Usage {
    rate_limit: Option<RateLimit>,
}

#[derive(Deserialize)]
struct RateLimit {
    primary_window: Option<Allowance>,
    secondary_window: Option<Allowance>,
}

#[derive(Deserialize)]
struct Allowance {
    used_percent: f64,
    limit_window_seconds: i64,
    reset_at: i64,
}

pub fn fetch(client: &ureq::Agent) -> Result<Vec<Window>> {
    let tokens = credentials::<Credentials>(".codex/auth.json")?.tokens;
    let usage: Usage = client
        .get("https://chatgpt.com/backend-api/wham/usage")
        .header("Authorization", format!("Bearer {}", tokens.access_token))
        .header("ChatGPT-Account-Id", tokens.account_id)
        .call()
        .context("usage unavailable")?
        .body_mut()
        .read_json()?;
    let limits = usage.rate_limit.context("no rate limit reported")?;
    Ok([limits.primary_window, limits.secondary_window]
        .into_iter()
        .flatten()
        .map(|limit| Window {
            seconds: limit.limit_window_seconds,
            used: limit.used_percent,
            resets_at: Timestamp::from_second(limit.reset_at).ok(),
        })
        .collect())
}
