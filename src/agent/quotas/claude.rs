use anyhow::{Context, Result};
use jiff::Timestamp;
use serde::Deserialize;

use super::{credentials, ensure_fresh};
use crate::{
    constants::{DAY, HOUR},
    protocol::Window,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Credentials {
    claude_ai_oauth: Login,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Login {
    access_token: String,
    expires_at: i64,
}

#[derive(Deserialize)]
struct Usage {
    five_hour: Option<Limit>,
    seven_day: Option<Limit>,
}

#[derive(Deserialize)]
struct Limit {
    utilization: f64,
    resets_at: Option<Timestamp>,
}

pub fn fetch(client: &ureq::Agent) -> Result<Vec<Window>> {
    let login = credentials::<Credentials>(".claude/.credentials.json")?.claude_ai_oauth;
    ensure_fresh(login.expires_at)?;

    let usage: Usage = client
        .get("https://api.anthropic.com/api/oauth/usage")
        .header("Authorization", format!("Bearer {}", login.access_token))
        .header("anthropic-beta", "oauth-2025-04-20")
        .call()
        .context("usage unavailable")?
        .body_mut()
        .read_json()?;
    Ok([(5 * HOUR, usage.five_hour), (7 * DAY, usage.seven_day)]
        .into_iter()
        .filter_map(|(seconds, limit)| {
            let limit = limit?;
            Some(Window {
                seconds,
                used: limit.utilization,
                resets_at: limit.resets_at,
            })
        })
        .collect())
}
