use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    fs,
    path::Path,
    time::Instant,
};

use anyhow::{Context, Result};
use jiff::{Timestamp, ZonedDateTime, civil::Date};
use serde::{Deserialize, Serialize};

use crate::{
    constants::{FEED_LENGTH, VITALS_HISTORY},
    panels::ferris::pet::{Pet, Surroundings, Worry},
    protocol::{Art, Lyric, Player, Quota, Vitals},
    sources::{pricing::Pricing, weather::Condition},
};

const HOT: u8 = 95;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Feed {
    Changelogs,
    News,
    Notifications,
    Releases,
    Tweets,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Item {
    pub tag: String,
    pub title: String,
    pub detail: String,
    pub link: String,
    #[serde(default)]
    pub discussion: Option<String>,
    pub published: Timestamp,
    pub date_only: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Service {
    pub name: String,
    pub healthy: bool,
    pub description: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Weather {
    pub temperature: f64,
    pub high: f64,
    pub low: f64,
    pub condition: Condition,
    pub sunrise: Timestamp,
    pub sunset: Timestamp,
}

#[derive(Debug)]
pub enum Update {
    Feed(Feed, Vec<Item>),
    Holidays(Vec<Date>),
    Pricing(Pricing),
    Services(Vec<Service>),
    Weather(Option<Weather>),
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct State {
    pub feeds: BTreeMap<Feed, Vec<Item>>,
    pub holidays: Vec<Date>,
    pub pet: Pet,
    pub pricing: Pricing,
    pub quotas: Vec<Quota>,
    pub services: Vec<Service>,
    pub weather: Option<Weather>,

    #[serde(skip)]
    pub art: Option<Art>,
    #[serde(skip)]
    pub failures: BTreeMap<&'static str, (Timestamp, String)>,
    #[serde(skip)]
    pub lyrics: Vec<Lyric>,
    #[serde(skip)]
    pub player: Option<(Player, Instant)>,
    #[serde(skip)]
    pub machines: BTreeMap<String, Machine>,
}

pub struct Machine {
    pub vitals: Vitals,
    pub seen: Instant,
    pub cpu: VecDeque<u8>,
}

impl State {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let directory = path.parent().context("cache path has no parent")?;
        fs::create_dir_all(directory)?;
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, serde_json::to_vec(self)?)?;
        fs::rename(temporary, path)?;
        Ok(())
    }

    pub fn feed(&self, feed: Feed) -> &[Item] {
        self.feeds.get(&feed).map_or(&[], Vec::as_slice)
    }

    pub fn apply(&mut self, update: Update) {
        match update {
            Update::Feed(feed @ (Feed::News | Feed::Notifications), items) => {
                self.feeds.insert(feed, items);
            }
            Update::Feed(feed, items) => {
                let known = self.feeds.entry(feed).or_default();
                let previous = std::mem::replace(known, items);
                known.extend(previous);
                let mut links = HashSet::new();
                known.retain(|item| links.insert(item.link.clone()));
                known.sort_by_key(|item| std::cmp::Reverse(item.published));
                known.truncate(FEED_LENGTH);
            }
            Update::Holidays(holidays) => self.holidays = holidays,
            Update::Pricing(pricing) => self.pricing = pricing,
            Update::Services(services) => self.services = services,
            Update::Weather(weather) => self.weather = weather,
        }
    }

    pub fn update_quotas(&mut self, quotas: Vec<Quota>) {
        let previous = std::mem::replace(&mut self.quotas, quotas);
        for quota in &mut self.quotas {
            if quota.windows.is_empty()
                && let Some(known) = previous
                    .iter()
                    .find(|known| known.provider == quota.provider)
            {
                quota.windows.clone_from(&known.windows);
            }
        }
    }

    pub fn record(&mut self, vitals: Vitals) {
        let mut cpu = self
            .machines
            .remove(&vitals.host)
            .map_or_else(VecDeque::new, |machine| machine.cpu);
        cpu.push_front(vitals.cpu);
        cpu.truncate(VITALS_HISTORY);
        self.machines.insert(
            vitals.host.clone(),
            Machine {
                vitals,
                seen: Instant::now(),
                cpu,
            },
        );
    }

    pub fn keep_tags(&mut self, feed: Feed, tags: &[&str]) {
        if let Some(items) = self.feeds.get_mut(&feed) {
            items.retain(|item| tags.contains(&item.tag.as_str()));
        }
    }

    pub fn advance_pet(&mut self, now: &ZonedDateTime) {
        let is_hot = self
            .machines
            .values()
            .any(|machine| machine.vitals.temperature >= Some(HOT));
        let has_empty_quota = self
            .quotas
            .iter()
            .flat_map(|quota| &quota.windows)
            .any(|window| window.used >= 100.0 && window.resets_at > Some(now.timestamp()));
        let worries = [
            (
                self.services.iter().any(|service| !service.healthy),
                Worry::ServiceDown,
            ),
            (is_hot, Worry::HotMachine),
            (has_empty_quota, Worry::QuotaEmpty),
        ];
        let worry = worries
            .into_iter()
            .find_map(|(applies, worry)| applies.then_some(worry));
        let has_music = self
            .player
            .as_ref()
            .is_some_and(|(player, _)| player.playing);
        self.pet.advance(now, &Surroundings { has_music, worry });
    }

    pub fn position(&self) -> Option<u64> {
        let (player, received) = self.player.as_ref()?;
        let elapsed = if player.playing {
            u64::try_from(received.elapsed().as_millis()).unwrap_or(0)
        } else {
            0
        };
        let position = player.position + elapsed;
        Some(match player.length {
            0 => position,
            length => position.min(length.max(player.position)),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn playing(length: u64, seconds_ago: u64) -> State {
        let player = Player {
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            playing: true,
            position: 1_000,
            length,
        };
        State {
            player: Some((
                player,
                Instant::now()
                    .checked_sub(Duration::from_secs(seconds_ago))
                    .unwrap(),
            )),
            ..State::default()
        }
    }

    #[test]
    fn position_keeps_moving_when_the_length_is_unknown() {
        assert!(
            playing(0, 5)
                .position()
                .is_some_and(|position| position >= 6_000)
        );
    }

    #[test]
    fn position_stops_at_the_known_length() {
        assert_eq!(playing(7_000, 10).position(), Some(7_000));
    }
}
