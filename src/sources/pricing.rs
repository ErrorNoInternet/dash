use std::{sync::LazyLock, time::Duration};

use anyhow::{Context as _, Result, ensure};
use jiff::{
    Timestamp, ToSpan,
    civil::{Date, Weekday},
    tz::TimeZone,
};
use regex_lite::Regex;
use serde::{Deserialize, Serialize};

use crate::{
    constants::DAY,
    sources::{Context, Source},
    state::Update,
    utils::html_text,
};

pub const SOURCE: Source = Source {
    name: "pricing",
    interval: Duration::from_hours(6),
    fetch,
};

const LOOKAHEAD_DAYS: i64 = 21;

static MODELS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(deepseek-[\w.-]+)(?: ?\(\d\))? (deepseek-[\w.-]+)(?: ?\(\d\))? BASE URL")
        .expect("valid pattern")
});
static RATES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"OFF-PEAK \$([\d.]+) \$([\d.]+) PEAK \$([\d.]+) \$([\d.]+)").expect("valid pattern")
});
static SCHEDULE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Peak hours are ([^A-Z]+) UTC").expect("valid pattern"));
static HOURS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d{2}):(\d{2}) ?[-–] ?(\d{2}):(\d{2})").expect("valid pattern"));

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Pricing {
    pub peaks: Vec<(i64, i64)>,
    pub models: Vec<Model>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Model {
    pub name: String,
    pub off_peak: Rates,
    pub peak: Rates,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Rates {
    pub cached: f64,
    pub input: f64,
    pub output: f64,
}

impl Default for Pricing {
    fn default() -> Self {
        Self {
            peaks: vec![(60, 4 * 60), (6 * 60, 10 * 60)],
            models: Vec::new(),
        }
    }
}

impl Pricing {
    pub fn is_peak(&self, holidays: &[Date], moment: Timestamp) -> bool {
        let utc = moment.to_zoned_datetime(TimeZone::UTC);
        let minute = i64::from(utc.hour()) * 60 + i64::from(utc.minute());
        !matches!(utc.weekday(), Weekday::Saturday | Weekday::Sunday)
            && !holidays.contains(&utc.date())
            && self
                .peaks
                .iter()
                .any(|(start, end)| (*start..*end).contains(&minute))
    }

    pub fn next_change(&self, holidays: &[Date], now: Timestamp) -> Option<Timestamp> {
        let is_peak = self.is_peak(holidays, now);
        let midnight = now
            .to_zoned_datetime(TimeZone::UTC)
            .start_of_day()
            .ok()?
            .timestamp();
        let edges: Vec<i64> = self
            .peaks
            .iter()
            .flat_map(|(start, end)| [*start, *end])
            .collect();
        (0..LOOKAHEAD_DAYS)
            .flat_map(|day| edges.iter().map(move |edge| day * DAY + edge * 60))
            .filter_map(|offset| midnight.checked_add(offset.seconds()).ok())
            .find(|edge| *edge > now && self.is_peak(holidays, *edge) != is_peak)
    }
}

fn parse(page: &str) -> Result<Pricing> {
    let text = html_text(page);
    let names = MODELS
        .captures(&text)
        .context("deepseek pricing missing model names")?;
    let rates = RATES
        .captures_iter(&text)
        .map(|row| {
            let mut values = [0.0; 4];
            for (index, value) in values.iter_mut().enumerate() {
                *value = row[index + 1].parse()?;
            }
            Ok(values)
        })
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        rates.len() == 3,
        "deepseek pricing has {} rate rows, expected 3",
        rates.len()
    );
    let column = |index: usize| Rates {
        cached: rates[0][index],
        input: rates[1][index],
        output: rates[2][index],
    };

    let schedule = SCHEDULE
        .captures(&text)
        .context("deepseek pricing missing peak hours")?;
    let peaks = HOURS
        .captures_iter(&schedule[1])
        .map(|hours| {
            let part = |index: usize| hours[index].parse::<i64>();
            Ok((part(1)? * 60 + part(2)?, part(3)? * 60 + part(4)?))
        })
        .collect::<Result<_>>()?;

    Ok(Pricing {
        peaks,
        models: (0..2)
            .map(|index| Model {
                name: names[index + 1].to_owned(),
                off_peak: column(index),
                peak: column(index + 2),
            })
            .collect(),
    })
}

fn fetch(context: &Context) -> Result<Update> {
    parse(&context.text("https://api-docs.deepseek.com/quick_start/pricing/")?).map(Update::Pricing)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn moment(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    #[test]
    fn weekends_and_holidays_are_off_peak() {
        let pricing = Pricing::default();
        let holidays = [date(2027, 1, 1)];
        assert!(pricing.is_peak(&holidays, moment("2026-12-24T01:00:00Z")));
        assert!(!pricing.is_peak(&holidays, moment("2026-12-24T04:00:00Z")));
        assert!(!pricing.is_peak(&holidays, moment("2026-12-26T02:00:00Z")));
        assert!(!pricing.is_peak(&holidays, moment("2027-01-01T02:00:00Z")));
    }

    #[test]
    fn next_change_skips_days_without_peaks() {
        let pricing = Pricing::default();
        let holidays = [date(2027, 1, 1)];
        assert_eq!(
            pricing.next_change(&holidays, moment("2026-12-31T11:00:00Z")),
            Some(moment("2027-01-04T01:00:00Z"))
        );
        assert_eq!(
            pricing.next_change(&holidays, moment("2026-12-24T02:00:00Z")),
            Some(moment("2026-12-24T04:00:00Z"))
        );
    }

    #[test]
    fn parses_rates_and_hours() {
        let page = "<td>deepseek-flash <sup>(1)</sup></td><td>deepseek-v4-pro</td>\
            <td>BASE URL</td><td>OFF-PEAK</td><td>$0.003</td><td>$0.022</td><td>PEAK</td>\
            <td>$0.006</td><td>$0.044</td><td>OFF-PEAK</td><td>$0.15</td><td>$0.66</td>\
            <td>PEAK</td><td>$0.3</td><td>$1.32</td><td>OFF-PEAK</td><td>$0.6</td>\
            <td>$1.98</td><td>PEAK</td><td>$1.2</td><td>$3.96</td>\
            <p>Peak hours are 01:00 - 04:00 and 06:00 - 10:00 UTC, Monday</p>";
        let pricing = parse(page).unwrap();
        assert_eq!(pricing.peaks, Pricing::default().peaks);
        assert_eq!(pricing.models[0].name, "deepseek-flash");
        assert!((pricing.models[0].peak.output - 1.2).abs() < f64::EPSILON);
        assert!((pricing.models[1].off_peak.input - 0.66).abs() < f64::EPSILON);
    }
}
