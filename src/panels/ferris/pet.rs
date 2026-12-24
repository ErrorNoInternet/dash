use jiff::{Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};

use crate::constants::HOUR;

pub const SPRITE_WIDTH: i32 = 15;
pub const SPRITE_HEIGHT: i32 = 7;
pub const CROWN: i32 = 1;
pub const BEACH_WIDTH: i32 = 1000;

const STEP: i32 = 45;
const HUNGRY_AFTER: i64 = 10 * HOUR;
const MEAL_SECONDS: u8 = 5;
const HAPPY_SECONDS: u8 = 20;
const CUDDLE_SECONDS: u8 = 6;

const SHELL: [&str; 6] = [
    "...............",
    ".....o.o.o.....",
    "....ooooooo....",
    "....ooooooo....",
    "...ooooooooo...",
    "...oroooooro...",
];
const LEGS_IN: [&str; 2] = ["..d.........d..", ".d..d.....d..d."];
const LEGS_OUT: [&str; 2] = ["..d.........d..", "d..d.......d..d"];
const CLAWS_DOWN: [[&str; 3]; 2] = [["o.o.", "ooo.", ".ooo"], [".o.o", ".ooo", "ooo."]];
const CLAWS_UP: [[&str; 4]; 2] = [
    ["o.o.", "ooo.", ".o..", ".ooo"],
    [".o.o", ".ooo", "..o.", "ooo."],
];

type Face = [&'static str; 3];

const AWAKE: Face = [".wk.wk.", ".kk.kk.", "......."];
const CLOSED: Face = [".......", ".dd.dd.", "......."];
const DELIGHTED: Face = [".k...k.", "k.k.k.k", "......."];
const SMILING: Face = [".wk.wk.", ".kk.kk.", "...k..."];

pub struct Layer {
    pub left: i32,
    pub top: i32,
    pub rows: &'static [&'static str],
}

const fn layer(left: i32, top: i32, rows: &'static [&'static str]) -> Layer {
    Layer { left, top, rows }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Activity {
    Dancing,
    Eating,
    Fetching,
    Happy,
    Hungry,
    Sleeping,
    #[default]
    Strolling,
    Worried(Worry),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Worry {
    HotMachine,
    QuotaEmpty,
    ServiceDown,
}

impl Worry {
    pub const fn caption(self) -> &'static str {
        match self {
            Self::HotMachine => "thinks a machine is too hot",
            Self::QuotaEmpty => "noticed a quota ran out",
            Self::ServiceDown => "heard a service is down",
        }
    }
}

pub struct Surroundings {
    pub has_music: bool,
    pub worry: Option<Worry>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Pet {
    fed_at: Option<Timestamp>,

    #[serde(skip)]
    pub activity: Activity,
    #[serde(skip)]
    pub food: Option<i32>,
    #[serde(skip)]
    pub position: i32,
    #[serde(skip)]
    target: i32,
    #[serde(skip)]
    second: i64,
    #[serde(skip)]
    meal: u8,
    #[serde(skip)]
    joy: u8,
}

const fn scramble(seed: i64) -> i64 {
    let mut value = seed.unsigned_abs().wrapping_mul(0x9e37_79b9_7f4a_7c15);
    value ^= value >> 29;
    value = value.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    (value >> 34).cast_signed()
}

fn somewhere(second: i64) -> i32 {
    i32::try_from(scramble(second) % i64::from(BEACH_WIDTH + 1)).unwrap_or(0)
}

impl Pet {
    pub fn feed(&mut self, now: Timestamp, place: Option<i32>) {
        if self.food.is_none() {
            self.food = Some(place.unwrap_or_else(|| somewhere(now.as_second())));
            self.fed_at = Some(now);
        }
    }

    pub fn cuddle(&mut self) {
        self.joy = self.joy.max(CUDDLE_SECONDS);
        if self.food.is_none() {
            self.activity = Activity::Happy;
        }
    }

    pub fn advance(&mut self, now: &ZonedDateTime, surroundings: &Surroundings) {
        let second = now.timestamp().as_second();
        if self.second == second {
            return;
        }
        self.second = second;
        self.activity = self.choose(now, surroundings);

        match self.activity {
            Activity::Eating => {
                self.meal -= 1;
                if self.meal == 0 {
                    self.food = None;
                    self.joy = HAPPY_SECONDS;
                }
            }
            Activity::Fetching => {
                self.target = self.food.unwrap_or(self.position);
                self.walk(STEP * 2);
                if self.position == self.target {
                    self.meal = MEAL_SECONDS;
                }
            }
            Activity::Happy => self.joy -= 1,
            Activity::Hungry | Activity::Strolling => {
                if self.position != self.target {
                    self.walk(STEP);
                } else if scramble(second) % 8 == 0 {
                    self.target = somewhere(second + 1);
                }
            }
            Activity::Dancing | Activity::Sleeping | Activity::Worried(_) => {}
        }
    }

    fn choose(&self, now: &ZonedDateTime, surroundings: &Surroundings) -> Activity {
        let is_hungry = self
            .fed_at
            .is_none_or(|fed| now.timestamp().as_second() - fed.as_second() > HUNGRY_AFTER);
        if self.meal > 0 {
            Activity::Eating
        } else if self.food.is_some() {
            Activity::Fetching
        } else if self.joy > 0 {
            Activity::Happy
        } else if surroundings.has_music {
            Activity::Dancing
        } else if !(7..23).contains(&now.hour()) {
            Activity::Sleeping
        } else if let Some(worry) = surroundings.worry {
            Activity::Worried(worry)
        } else if is_hungry {
            Activity::Hungry
        } else {
            Activity::Strolling
        }
    }

    fn walk(&mut self, step: i32) {
        let distance = self.target - self.position;
        self.position += distance.clamp(-step, step);
    }

    const fn is_even(&self) -> bool {
        self.second % 2 == 0
    }

    pub const fn is_hopping(&self) -> bool {
        self.is_even() && matches!(self.activity, Activity::Dancing | Activity::Happy)
    }

    const fn face(&self) -> &'static Face {
        match self.activity {
            Activity::Dancing => &SMILING,
            Activity::Eating if self.is_even() => &SMILING,
            Activity::Eating | Activity::Happy => &DELIGHTED,
            Activity::Sleeping => &CLOSED,
            _ if self.second % 7 == 0 => &CLOSED,
            _ => &AWAKE,
        }
    }

    const fn raised_claws(&self) -> [bool; 2] {
        match self.activity {
            Activity::Dancing => [self.is_even(), !self.is_even()],
            Activity::Fetching | Activity::Worried(_) => [true, true],
            Activity::Happy => [self.is_even(), self.is_even()],
            Activity::Strolling => [false, self.second % 30 < 3],
            _ => [false, false],
        }
    }

    const fn is_walking(&self) -> bool {
        self.position != self.target
            && matches!(
                self.activity,
                Activity::Fetching | Activity::Hungry | Activity::Strolling
            )
    }

    pub fn sprite(&self) -> [Layer; 5] {
        let claw = |side: usize| -> &'static [&'static str] {
            if self.raised_claws()[side] {
                &CLAWS_UP[side]
            } else {
                &CLAWS_DOWN[side]
            }
        };
        let claw_top = |side: usize| if self.raised_claws()[side] { 0 } else { 2 };
        let legs = if self.is_walking() && self.is_even() {
            &LEGS_OUT
        } else {
            &LEGS_IN
        };
        [
            layer(0, claw_top(0), claw(0)),
            layer(SPRITE_WIDTH - 4, claw_top(1), claw(1)),
            layer(0, 0, &SHELL),
            layer(0, 5, legs),
            layer(4, 3, self.face()),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALM: Surroundings = Surroundings {
        has_music: false,
        worry: None,
    };

    fn at(text: &str) -> ZonedDateTime {
        text.parse().unwrap()
    }

    #[test]
    fn the_body_is_symmetrical() {
        for row in SHELL.iter().chain(&LEGS_IN).chain(&LEGS_OUT) {
            assert_eq!(i32::try_from(row.len()).unwrap(), SPRITE_WIDTH, "{row}");
            assert_eq!(row.chars().rev().collect::<String>(), *row);
        }
    }

    #[test]
    fn a_crate_is_fetched_eaten_and_enjoyed() {
        let mut now = at("2026-12-24T03:00[-05:00]");
        let mut pet = Pet::default();
        pet.advance(&now, &CALM);
        assert_eq!(pet.activity, Activity::Sleeping);

        pet.feed(now.timestamp(), None);
        let mut seen = Vec::new();
        for _ in 0..60 {
            now = now.checked_add(jiff::SignedDuration::from_secs(1)).unwrap();
            pet.advance(&now, &CALM);
            if seen.last() != Some(&pet.activity) {
                seen.push(pet.activity);
            }
        }
        assert_eq!(
            seen,
            [
                Activity::Fetching,
                Activity::Eating,
                Activity::Happy,
                Activity::Sleeping
            ]
        );
        assert!(pet.food.is_none());
    }

    #[test]
    fn a_cuddle_wakes_him_for_a_moment() {
        let mut now = at("2026-12-24T03:00[-05:00]");
        let mut pet = Pet::default();
        pet.advance(&now, &CALM);
        pet.cuddle();
        assert_eq!(pet.activity, Activity::Happy);
        for _ in 0..=CUDDLE_SECONDS {
            now = now.checked_add(jiff::SignedDuration::from_secs(1)).unwrap();
            pet.advance(&now, &CALM);
        }
        assert_eq!(pet.activity, Activity::Sleeping);
    }

    #[test]
    fn hunger_returns_during_the_day() {
        let mut pet = Pet::default();
        pet.advance(&at("2026-12-24T12:00[-05:00]"), &CALM);
        assert_eq!(pet.activity, Activity::Hungry);
        pet.fed_at = Some(at("2026-12-24T11:00[-05:00]").timestamp());
        pet.advance(&at("2026-12-24T12:01[-05:00]"), &CALM);
        assert_eq!(pet.activity, Activity::Strolling);
    }
}
