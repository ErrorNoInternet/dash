use std::time::Duration;

use anyhow::Result;
use jiff::{ZonedDateTime, civil::Date};
use serde::Deserialize;

use crate::{
    constants::DAY,
    sources::{Context, Source},
    state::Update,
};

pub const SOURCE: Source = Source {
    name: "holidays",
    interval: Duration::from_secs(DAY.unsigned_abs()),
    fetch,
};

#[derive(Deserialize)]
struct Year {
    days: Vec<Holiday>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Holiday {
    date: Date,
    is_off_day: bool,
}

fn fetch(context: &Context) -> Result<Update> {
    let year = ZonedDateTime::now().year();
    let fetch_year = |year: i16| -> Result<Year> {
        context.json(&format!(
            "https://raw.githubusercontent.com/NateScarlet/holiday-cn/master/{year}.json"
        ))
    };
    let current = fetch_year(year)?;
    let next = fetch_year(year + 1).map_or_else(|_| Vec::new(), |year| year.days);
    Ok(Update::Holidays(
        current
            .days
            .into_iter()
            .chain(next)
            .filter(|holiday| holiday.is_off_day)
            .map(|holiday| holiday.date)
            .collect(),
    ))
}
