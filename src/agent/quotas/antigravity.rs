use std::process::Command;

use anyhow::{Context, Result, ensure};
use jiff::Timestamp;
use serde::Deserialize;

use crate::{
    constants::{DAY, HOUR},
    protocol::Window,
};

#[derive(Deserialize)]
struct Output {
    command: Report,
}

#[derive(Deserialize)]
struct Report {
    data: Data,
}

#[derive(Deserialize)]
struct Data {
    groups: Vec<Group>,
}

#[derive(Deserialize)]
struct Group {
    buckets: Vec<Bucket>,
}

#[derive(Deserialize)]
struct Bucket {
    window: String,
    remaining_fraction: f64,
    reset_time: Option<Timestamp>,
}

pub fn fetch(_: &ureq::Agent) -> Result<Vec<Window>> {
    let output = Command::new("timeout")
        .args(["60", "agy", "usage", "--json"])
        .output()
        .context("failed to run agy")?;
    ensure!(output.status.success(), "agy usage failed");
    let output: Output =
        serde_json::from_slice(&output.stdout).context("unknown agy usage format")?;
    Ok(output
        .command
        .data
        .groups
        .into_iter()
        .flat_map(|group| group.buckets)
        .map(|bucket| Window {
            seconds: if bucket.window == "weekly" {
                7 * DAY
            } else {
                5 * HOUR
            },
            used: (1.0 - bucket.remaining_fraction) * 100.0,
            resets_at: bucket.reset_time,
        })
        .collect())
}
