use std::process::Command;

use anyhow::{Context, Result, ensure};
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
    refresh_token_expires_at: Option<i64>,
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

fn login() -> Result<Login> {
    Ok(credentials::<Credentials>(".claude/.credentials.json")?.claude_ai_oauth)
}

fn renew() -> Result<()> {
    let output = Command::new("timeout")
        .args(["60", "claude", "-p", "/usage", "--no-session-persistence"])
        .args(["--strict-mcp-config", "--setting-sources", ""])
        .output()
        .context("failed to run claude")?;
    ensure!(output.status.success(), "claude failed to renew login");
    Ok(())
}

fn fresh_login() -> Result<Login> {
    let known = login()?;
    if ensure_fresh(known.expires_at).is_ok() {
        return Ok(known);
    }
    if let Some(expires_at) = known.refresh_token_expires_at {
        ensure_fresh(expires_at)?;
    }
    renew()?;
    let renewed = login()?;
    ensure_fresh(renewed.expires_at)?;
    Ok(renewed)
}

pub fn fetch(client: &ureq::Agent) -> Result<Vec<Window>> {
    let login = fresh_login()?;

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
