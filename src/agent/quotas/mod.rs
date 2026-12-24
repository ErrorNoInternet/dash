mod antigravity;
mod claude;
mod codex;
mod opencode;

use std::{
    env, fs,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::Instant,
};

use anyhow::{Context, Result, ensure};
use jiff::Timestamp;
use serde::de::DeserializeOwned;

use crate::{
    constants::{QUOTAS_COOLDOWN, QUOTAS_INTERVAL},
    protocol::{Message, Quota, Window},
    utils::{http_client, select},
};

type Fetch = fn(&ureq::Agent) -> Result<Vec<Window>>;
pub type Provider = (&'static str, Fetch);

const PROVIDERS: &[Provider] = &[
    ("claude", claude::fetch),
    ("opencode go", opencode::fetch),
    ("codex", codex::fetch),
    ("antigravity", antigravity::fetch),
];

pub fn providers(names: &[String]) -> Result<Vec<Provider>> {
    select("quota", names, PROVIDERS, |(name, _)| name)
}

fn is_due(refreshes: &Receiver<()>, fetched: Instant) -> bool {
    loop {
        let remaining = QUOTAS_INTERVAL.saturating_sub(fetched.elapsed());
        match refreshes.recv_timeout(remaining) {
            Ok(()) if fetched.elapsed() < QUOTAS_COOLDOWN => {}
            Ok(()) | Err(RecvTimeoutError::Timeout) => return true,
            Err(RecvTimeoutError::Disconnected) => return false,
        }
    }
}

pub fn watch(
    providers: Vec<Provider>,
    known: Option<(Vec<Quota>, Instant)>,
    report: impl Fn(Message) -> bool + Send + 'static,
) -> Sender<()> {
    let (refresh, refreshes) = mpsc::channel();
    thread::spawn(move || {
        let client = http_client();
        let (mut quotas, mut fetched) = known.map_or_else(
            || {
                let quotas = providers.iter().map(|(name, _)| Quota {
                    provider: (*name).to_owned(),
                    windows: Vec::new(),
                    problem: None,
                });
                (quotas.collect::<Vec<_>>(), None)
            },
            |(quotas, fetched)| (quotas, Some(fetched)),
        );
        while fetched.is_none_or(|fetched| is_due(&refreshes, fetched)) {
            for ((name, fetch), quota) in providers.iter().zip(&mut quotas) {
                match fetch(&client) {
                    Ok(windows) => {
                        quota.windows = windows;
                        quota.problem = None;
                    }
                    Err(error) => {
                        eprintln!("failed to fetch {name} quota: {error:#}");
                        quota.problem = Some(error.to_string());
                    }
                }
            }
            if !report(Message::Quotas(quotas.clone())) {
                return;
            }
            fetched = Some(Instant::now());
        }
    });
    refresh
}

fn credentials<T: DeserializeOwned>(path: &str) -> Result<T> {
    let path = env::home_dir()
        .context("missing home directory")?
        .join(path);
    let text = fs::read_to_string(path).context("not logged in")?;
    serde_json::from_str(&text).context("unknown credential format")
}

fn ensure_fresh(expires_at: i64) -> Result<()> {
    ensure!(
        expires_at > Timestamp::now().as_millisecond(),
        "login expired"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn recent_quotas_are_not_fetched_again() {
        let reports = |known| {
            let (sender, reports) = mpsc::channel();
            let refresh = watch(Vec::new(), known, move |message| {
                sender.send(message).is_ok()
            });
            let is_fetched = reports.recv_timeout(Duration::from_millis(300)).is_ok();
            drop(refresh);
            is_fetched
        };
        assert!(reports(None));
        assert!(!reports(Some((Vec::new(), Instant::now()))));
    }
}
