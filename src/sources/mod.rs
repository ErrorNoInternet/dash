mod anthropic;
mod google;
mod holidays;
mod news;
mod openai;
mod parse;
pub mod pricing;
mod releases;
mod services;
mod tweets;
pub mod weather;

use std::{
    sync::{
        Arc,
        mpsc::{self, RecvTimeoutError, Sender},
    },
    thread,
    time::Duration,
};

use anyhow::{Context as _, Result};
use serde::de::DeserializeOwned;

use crate::{config::Config, constants::SOURCE_RETRY, state::Update, utils::http_client};

pub struct Source {
    pub name: &'static str,
    pub interval: Duration,
    pub fetch: fn(&Context) -> Result<Update>,
}

pub const SOURCES: &[Source] = &[
    pricing::SOURCE,
    holidays::SOURCE,
    releases::SOURCE,
    tweets::SOURCE,
    anthropic::SOURCE,
    openai::SOURCE,
    google::SOURCE,
    services::SOURCE,
    news::SOURCE,
    weather::SOURCE,
];

pub struct Context {
    pub client: ureq::Agent,
    pub config: Config,
}

impl Context {
    fn new(config: Config) -> Self {
        Self {
            client: http_client(),
            config,
        }
    }

    fn text(&self, url: &str) -> Result<String> {
        self.client
            .get(url)
            .call()
            .and_then(|mut response| response.body_mut().read_to_string())
            .with_context(|| format!("failed to fetch {url}"))
    }

    fn json<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        serde_json::from_str(&self.text(url)?).with_context(|| format!("invalid json from {url}"))
    }
}

pub fn watch(
    config: Config,
    report: impl Fn(&'static str, Result<Update>) -> bool + Clone + Send + 'static,
) -> Vec<Sender<()>> {
    let context = Arc::new(Context::new(config));
    SOURCES
        .iter()
        .filter(|source| context.config.follows(source.name))
        .map(|source| {
            let (refresh, refreshes) = mpsc::channel();
            let context = Arc::clone(&context);
            let report = report.clone();
            thread::spawn(move || {
                loop {
                    let result = (source.fetch)(&context);
                    let delay = if result.is_ok() {
                        source.interval
                    } else {
                        source.interval.min(SOURCE_RETRY)
                    };
                    if !report(source.name, result) {
                        return;
                    }
                    match refreshes.recv_timeout(delay) {
                        Ok(()) => refreshes.try_iter().for_each(drop),
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
            });
            refresh
        })
        .collect()
}

pub fn print(config: Config, name: &str) -> Result<()> {
    let source = SOURCES
        .iter()
        .find(|source| source.name == name)
        .with_context(|| {
            let names: Vec<_> = SOURCES.iter().map(|source| source.name).collect();
            format!(
                "unknown source {name}, expected one of {}",
                names.join(", ")
            )
        })?;
    println!("{:#?}", (source.fetch)(&Context::new(config))?);
    Ok(())
}
