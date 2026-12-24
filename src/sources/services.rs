use std::time::Duration;

use anyhow::{Result, ensure};
use serde::Deserialize;

use crate::{
    sources::{Context, Source},
    state::{Service, Update},
    utils::clean,
};

pub const SOURCE: Source = Source {
    name: "services",
    interval: Duration::from_mins(5),
    fetch,
};

#[derive(Deserialize)]
struct Page {
    status: Status,
}

#[derive(Deserialize)]
struct Status {
    indicator: String,
    description: String,
}

fn fetch(context: &Context) -> Result<Update> {
    let services: Vec<_> = context
        .config
        .services
        .iter()
        .map(|(name, url)| {
            let page = context.json::<Page>(&format!("{url}/api/v2/status.json"));
            let (healthy, description) = page.map_or_else(
                |_| (false, "status page unreachable".to_owned()),
                |page| {
                    let healthy = page.status.indicator == "none";
                    (healthy, clean(&page.status.description).to_lowercase())
                },
            );
            Service {
                name: name.clone(),
                healthy,
                description,
            }
        })
        .collect();
    ensure!(
        services.is_empty()
            || services
                .iter()
                .any(|service| service.description != "status page unreachable"),
        "no status page is reachable"
    );
    Ok(Update::Services(services))
}
