use std::collections::BTreeMap;

use anyhow::{Context, Result};
use jiff::Timestamp;
use serde::Deserialize;

use super::{credentials, ensure_fresh};
use crate::{
    constants::{DAY, HOUR},
    protocol::Window,
};

const WINDOWS: &[(&str, i64)] = &[
    ("rolling", 5 * HOUR),
    ("weekly", 7 * DAY),
    ("monthly", 30 * DAY),
];

#[derive(Deserialize)]
struct Login {
    access: String,
    expires: i64,
}

#[derive(Deserialize)]
struct Response {
    usage: BTreeMap<String, Limit>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Limit {
    percent: f64,
    resets_at: Option<Timestamp>,
}

pub fn fetch(client: &ureq::Agent) -> Result<Vec<Window>> {
    let login: Login = credentials(".local/share/opencode-console/credential.json")?;
    ensure_fresh(login.expires)?;

    let mut response: Response = client
        .get("https://opencode.ai/zen/go/v1/usage")
        .header("Authorization", format!("Bearer {}", login.access))
        .call()
        .context("usage unavailable")?
        .body_mut()
        .read_json()?;
    Ok(WINDOWS
        .iter()
        .filter_map(|(name, seconds)| {
            let limit = response.usage.remove(*name)?;
            Some(Window {
                seconds: *seconds,
                used: limit.percent,
                resets_at: limit.resets_at,
            })
        })
        .collect())
}
