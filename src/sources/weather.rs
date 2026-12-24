use std::time::Duration;

use anyhow::{Context as _, Result};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::{
    sources::{Context, Source},
    state::{Update, Weather},
};

pub const SOURCE: Source = Source {
    name: "weather",
    interval: Duration::from_mins(15),
    fetch,
};

#[derive(Deserialize)]
struct Forecast {
    current: Current,
    daily: Daily,
}

#[derive(Deserialize)]
struct Current {
    temperature_2m: f64,
    weather_code: u8,
}

#[derive(Deserialize)]
struct Daily {
    temperature_2m_max: Vec<f64>,
    temperature_2m_min: Vec<f64>,
    sunrise: Vec<i64>,
    sunset: Vec<i64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    Clear,
    Cloudy,
    Drizzle,
    Fog,
    Overcast,
    Rain,
    Snow,
    Thunderstorm,
}

impl Condition {
    const fn from_code(code: u8) -> Self {
        match code {
            1 | 2 => Self::Cloudy,
            3 => Self::Overcast,
            45 | 48 => Self::Fog,
            51..=57 => Self::Drizzle,
            61..=67 | 80..=82 => Self::Rain,
            71..=77 | 85 | 86 => Self::Snow,
            95.. => Self::Thunderstorm,
            _ => Self::Clear,
        }
    }

    pub const fn is_wet(self) -> bool {
        matches!(self, Self::Drizzle | Self::Rain | Self::Thunderstorm)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Cloudy => "partly cloudy",
            Self::Drizzle => "drizzle",
            Self::Fog => "fog",
            Self::Overcast => "overcast",
            Self::Rain => "rain",
            Self::Snow => "snow",
            Self::Thunderstorm => "thunderstorm",
        }
    }
}

fn first<T: Copy>(values: &[T]) -> Result<T> {
    values.first().copied().context("forecast has no days")
}

fn fetch(context: &Context) -> Result<Update> {
    let Some(location) = &context.config.weather else {
        return Ok(Update::Weather(None));
    };
    let unit = if location.fahrenheit {
        "fahrenheit"
    } else {
        "celsius"
    };
    let forecast: Forecast = context.json(&format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}\
         &current=temperature_2m,weather_code&daily=temperature_2m_max,temperature_2m_min,sunrise,sunset\
         &forecast_days=1&timezone=auto&timeformat=unixtime&temperature_unit={unit}",
        location.latitude, location.longitude
    ))?;
    let moment =
        |seconds: &[i64]| -> Result<Timestamp> { Ok(Timestamp::from_second(first(seconds)?)?) };
    Ok(Update::Weather(Some(Weather {
        temperature: forecast.current.temperature_2m,
        high: first(&forecast.daily.temperature_2m_max)?,
        low: first(&forecast.daily.temperature_2m_min)?,
        condition: Condition::from_code(forecast.current.weather_code),
        sunrise: moment(&forecast.daily.sunrise)?,
        sunset: moment(&forecast.daily.sunset)?,
    })))
}
