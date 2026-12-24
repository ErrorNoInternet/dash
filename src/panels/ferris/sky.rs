use std::f64::consts::PI;

use jiff::ZonedDateTime;
use ratatui::style::Color;

use super::scene::Scene;
use crate::{
    constants::{DAY, HOUR},
    display::theme::Theme,
    sources::weather::Condition,
    state::Weather,
};

const KNOWN_NEW_MOON: i64 = 947_182_440;
const LUNAR_MONTH: f64 = 29.530_588_853 * 86_400.0;

const SUN: &[&str] = &[
    "   \\   /   ",
    "    .-.    ",
    "-- (   ) --",
    "    '-'    ",
    "   /   \\   ",
];
const SMALL_SUN: &[&str] = &["\\ | /", "- O -", "/ | \\"];
const FULL_MOON: &[&str] = &[" .--. ", "( o  )", "(   .)", " '--' "];
const HALF_MOON: [&[&str]; 2] = [
    &["  |-. ", "  |  )", "  |  )", "  |-' "],
    &[" .-|  ", "(  |  ", "(  |  ", " '-|  "],
];
const CRESCENT: [&[&str]; 2] = [
    &["  `-. ", "    \\ )", "    / )", "  .-' "],
    &[" .-'  ", "( /   ", "( \\   ", " '-.  "],
];
const CLOUD: &[&str] = &["    .--.   ", " .-(    ).  ", "(___.__)__) "];
const CLOUD_WIDTH: i32 = 12;
const BOLT: &[&str] = &["  /", " /_", "  /", " / "];

pub struct Sky {
    condition: Condition,
    is_day: bool,
    progress: f64,
    moon: f64,
    second: i64,
}

#[allow(clippy::cast_precision_loss)]
const fn float(value: i64) -> f64 {
    value as f64
}

#[allow(clippy::cast_possible_truncation)]
const fn round(value: f64) -> i32 {
    value.round() as i32
}

fn scatter(index: i32, salt: i32, range: i32) -> i32 {
    let mut value = index
        .wrapping_mul(0x9e35)
        .wrapping_add(salt.wrapping_mul(0x5bd1))
        .cast_unsigned();
    value ^= value >> 13;
    value = value.wrapping_mul(0x5bd1_e995);
    value ^= value >> 15;
    i32::try_from(value % range.max(1).unsigned_abs()).unwrap_or(0)
}

fn moon_phase(second: i64) -> f64 {
    (float(second - KNOWN_NEW_MOON) / LUNAR_MONTH).rem_euclid(1.0)
}

fn moon(phase: f64) -> &'static [&'static str] {
    let side = usize::from(phase > 0.5);
    match (phase - 0.5).abs() {
        distance if distance < 0.19 => FULL_MOON,
        distance if distance < 0.31 => HALF_MOON[side],
        distance if distance < 0.45 => CRESCENT[side],
        _ => &[],
    }
}

impl Sky {
    pub fn new(now: &ZonedDateTime, weather: Option<&Weather>) -> Self {
        let second = now.timestamp().as_second();
        let midnight = now
            .start_of_day()
            .map_or(second, |midnight| midnight.timestamp().as_second());
        let (sunrise, day_length) = weather
            .map(|weather| (weather.sunrise.as_second(), weather.sunset.as_second()))
            .map_or((7 * HOUR, 11 * HOUR), |(sunrise, sunset)| {
                (
                    (sunrise - midnight).rem_euclid(DAY),
                    (sunset - sunrise).clamp(0, DAY),
                )
            });
        let since_sunrise = (second - midnight - sunrise).rem_euclid(DAY);
        let is_day = since_sunrise < day_length;
        let progress = if is_day {
            float(since_sunrise) / float(day_length)
        } else {
            float(since_sunrise - day_length) / float((DAY - day_length).max(1))
        };
        Self {
            condition: weather.map_or(Condition::Clear, |weather| weather.condition),
            is_day,
            progress,
            moon: moon_phase(second),
            second,
        }
    }

    pub fn draw(&self, scene: &mut Scene, ground: i32, theme: &Theme) {
        if matches!(self.condition, Condition::Clear | Condition::Cloudy) {
            if !self.is_day {
                self.draw_stars(scene, ground, theme);
            }
            self.draw_orb(scene, ground, theme);
        }
        self.draw_weather(scene, ground, theme);
        self.draw_clouds(scene, ground, theme);
        self.draw_ground(scene, ground, theme);
    }

    fn seed(&self) -> i32 {
        i32::try_from(self.second.rem_euclid(DAY)).unwrap_or(0)
    }

    fn draw_stars(&self, scene: &mut Scene, ground: i32, theme: &Theme) {
        for index in 0..scene.width * ground / 32 {
            let twinkle = scatter(index, self.seed() / 4, 12) == 0;
            let (character, color) = match scatter(index, 3, 5) {
                0 if twinkle => ('*', theme.text),
                0 => ('+', theme.muted),
                _ => ('.', theme.faint),
            };
            let (x, y) = (scatter(index, 1, scene.width), scatter(index, 2, ground));
            scene.set(x, y, character, color);
        }
    }

    fn draw_orb(&self, scene: &mut Scene, ground: i32, theme: &Theme) {
        let (rows, color): (&[&str], Color) = match (self.is_day, ground >= 14) {
            (true, true) => (SUN, theme.yellow),
            (true, false) => (SMALL_SUN, theme.yellow),
            (false, _) => (moon(self.moon), theme.yellow),
        };
        let size = |length: usize| i32::try_from(length).unwrap_or(0);
        let height = size(rows.len());
        let width = size(rows.first().map_or(0, |row| row.len()));
        let left = round(f64::from(scene.width - width) * self.progress);
        let climb = (self.progress * PI).sin() * f64::from(ground - 1);
        let top = (ground - round(climb)).max(1);
        let visible = usize::try_from((ground - top).clamp(0, height)).unwrap_or(0);
        scene.stamp(left, top, &rows[..visible], color);
    }

    fn draw_clouds(&self, scene: &mut Scene, ground: i32, theme: &Theme) {
        let count = match self.condition {
            Condition::Clear | Condition::Fog => return,
            Condition::Cloudy => (scene.width / 30).max(1),
            _ => (scene.width / 16).max(2),
        };
        let track = scene.width + CLOUD_WIDTH;
        let drift = i32::try_from((self.second / 20).rem_euclid(track.into())).unwrap_or(0);
        for index in 0..count {
            let x = (index * track / count + scatter(index, 4, 5) + drift) % track - CLOUD_WIDTH;
            let y = 1 + scatter(index, 5, (ground / 4).max(1));
            let color = if index % 2 == 0 {
                theme.muted
            } else {
                theme.faint
            };
            scene.stamp(x, y, CLOUD, color);
        }
    }

    fn draw_weather(&self, scene: &mut Scene, ground: i32, theme: &Theme) {
        let seed = self.seed();
        let area = scene.width * ground;
        match self.condition {
            Condition::Drizzle | Condition::Rain | Condition::Thunderstorm => {
                let spacing = if self.condition == Condition::Drizzle {
                    30
                } else {
                    14
                };
                for index in 0..area / spacing {
                    let (character, color) = match index % 3 {
                        0 if self.condition != Condition::Drizzle => ('|', theme.blue),
                        1 => (',', theme.faint),
                        _ => ('\'', theme.faint),
                    };
                    let (x, y) = (
                        scatter(index, seed, scene.width),
                        scatter(index, seed + 1, ground),
                    );
                    scene.set(x, y, character, color);
                }
                if self.condition == Condition::Thunderstorm && seed % 9 == 0 {
                    let x = scatter(seed, 6, scene.width - 3);
                    scene.stamp(x, 4, BOLT, theme.yellow);
                }
            }
            Condition::Snow => {
                for index in 0..area / 20 {
                    let sway = (seed + index) % 4 / 2;
                    let x = (scatter(index, 7, scene.width) + sway) % scene.width;
                    let y = (scatter(index, 8, ground) + seed) % ground.max(1);
                    let (character, color) = match index % 3 {
                        0 => ('*', theme.text),
                        1 => ('+', theme.muted),
                        _ => ('.', theme.muted),
                    };
                    scene.set(x, y, character, color);
                }
            }
            Condition::Fog => {
                for index in 0..area / 60 {
                    let x = (scatter(index, 9, scene.width) + seed / 6) % scene.width;
                    let y = scatter(index, 10, ground);
                    scene.write(x, y, "~ - ~~ -", theme.faint);
                }
            }
            Condition::Clear | Condition::Cloudy | Condition::Overcast => {}
        }
    }

    fn draw_ground(&self, scene: &mut Scene, ground: i32, theme: &Theme) {
        let base = if self.is_day {
            theme.muted
        } else {
            theme.faint
        };
        for x in 0..scene.width {
            let (character, color) = match (self.condition, scatter(x, 11, 12)) {
                (Condition::Snow, 0..=3) => ('*', theme.text),
                (Condition::Snow, _) => ('_', theme.text),
                (condition, 0..=2) if condition.is_wet() => ('~', theme.blue),
                (_, 0) => (',', base),
                (_, 1) => ('.', base),
                _ => ('_', base),
            };
            scene.set(x, ground, character, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moon_phases_match_the_calendar() {
        let phase = |text: &str| moon_phase(text.parse::<jiff::Timestamp>().unwrap().as_second());
        assert_eq!(moon(phase("2026-12-24T01:28:00Z")), FULL_MOON);
        assert_eq!(moon(phase("2024-01-11T11:57:00Z")), [""; 0]);
        assert_eq!(moon(phase("2024-01-18T03:53:00Z")), HALF_MOON[0]);
    }

    #[test]
    fn day_and_night_without_a_location() {
        let sky = |text: &str| Sky::new(&text.parse().unwrap(), None);
        let noon = sky("2026-12-24T12:30[-05:00]");
        assert!(noon.is_day && (noon.progress - 0.5).abs() < 0.01);
        let night = sky("2026-12-24T00:30[-05:00]");
        assert!(!night.is_day && (night.progress - 0.5).abs() < 0.01);
    }

    #[test]
    fn midnight_sun_and_polar_night_are_whole_days() {
        let weather = |sunrise: &str, sunset: &str| Weather {
            temperature: 0.0,
            high: 0.0,
            low: 0.0,
            condition: Condition::Clear,
            sunrise: sunrise.parse().unwrap(),
            sunset: sunset.parse().unwrap(),
        };
        let sky = |text: &str, weather: &Weather| Sky::new(&text.parse().unwrap(), Some(weather));
        let midnight_sun = weather("2026-06-21T05:00:00Z", "2026-06-22T05:00:00Z");
        assert!(sky("2026-06-21T00:30[-05:00]", &midnight_sun).is_day);
        assert!(sky("2026-06-21T23:30[-05:00]", &midnight_sun).is_day);
        let polar_night = weather("2026-12-24T05:00:00Z", "2026-12-24T05:00:00Z");
        assert!(!sky("2026-12-24T12:00[-05:00]", &polar_night).is_day);
        let office = weather("2026-12-24T12:00:00Z", "2026-12-24T22:00:00Z");
        assert!(sky("2026-12-24T12:30[-05:00]", &office).is_day);
        assert!(!sky("2026-12-24T23:30[-05:00]", &office).is_day);
    }
}
