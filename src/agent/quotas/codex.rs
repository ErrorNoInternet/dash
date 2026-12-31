use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

use anyhow::{Context, Result, ensure};
use jiff::Timestamp;
use serde::Deserialize;
use serde_json::json;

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

#[derive(Deserialize)]
struct Response {
    id: Option<u8>,
    error: Option<serde::de::IgnoredAny>,
}

fn renew() -> Result<()> {
    let mut server = Command::new("timeout")
        .args(["60", "codex", "app-server"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("failed to run codex")?;
    let mut requests = server.stdin.take().context("missing codex input")?;
    let responses = server.stdout.take().context("missing codex output")?;

    let client = json!({ "name": env!("CARGO_PKG_NAME"), "version": env!("CARGO_PKG_VERSION") });
    for request in [
        json!({ "id": 0, "method": "initialize", "params": { "clientInfo": client } }),
        json!({ "method": "initialized" }),
        json!({ "id": 1, "method": "account/rateLimits/read" }),
    ] {
        writeln!(requests, "{request}")?;
    }
    let response = BufReader::new(responses)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str::<Response>(&line).ok())
        .find(|response| response.id == Some(1));

    drop(requests);
    server.wait()?;
    ensure!(
        response.is_some_and(|response| response.error.is_none()),
        "login expired"
    );
    Ok(())
}

fn tokens() -> Result<Tokens> {
    Ok(credentials::<Credentials>(".codex/auth.json")?.tokens)
}

fn usage(client: &ureq::Agent, tokens: &Tokens) -> Result<Usage, ureq::Error> {
    client
        .get("https://chatgpt.com/backend-api/wham/usage")
        .header("Authorization", format!("Bearer {}", tokens.access_token))
        .header("ChatGPT-Account-Id", &tokens.account_id)
        .call()?
        .body_mut()
        .read_json()
}

pub fn fetch(client: &ureq::Agent) -> Result<Vec<Window>> {
    let usage = match usage(client, &tokens()?) {
        Err(ureq::Error::StatusCode(401)) => {
            renew()?;
            usage(client, &tokens()?)
        }
        usage => usage,
    }
    .context("usage unavailable")?;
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
