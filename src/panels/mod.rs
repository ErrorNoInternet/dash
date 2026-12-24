pub mod changelogs;
mod clock;
mod deepseek;
mod digits;
mod feed;
pub mod ferris;
mod github;
mod machines;
mod news;
mod player;
mod quotas;
mod releases;
mod services;
mod tweets;

use crate::{
    display::{
        canvas::Canvas,
        layout::{Height, Placement},
    },
    state::State,
};

pub struct Panel {
    pub name: &'static str,
    pub sources: &'static [&'static str],
    pub minimum: u16,
    pub placement: Placement,
    pub height: fn(&State, u16) -> Option<Height>,
    pub draw: fn(&mut Canvas, &State),
}

impl Panel {
    pub const FRAME: u16 = 2;
}

pub const PANELS: &[Panel] = &[
    clock::PANEL,
    player::PANEL,
    deepseek::PANEL,
    quotas::PANEL,
    github::PANEL,
    releases::PANEL,
    tweets::PANEL,
    changelogs::PANEL,
    services::PANEL,
    machines::PANEL,
    news::PANEL,
    ferris::PANEL,
];

#[cfg(test)]
mod tests {
    use std::{
        collections::VecDeque,
        time::{Duration, Instant},
    };

    use jiff::{SignedDuration, ZonedDateTime, civil::date};
    use ratatui::{buffer::Buffer, layout::Rect};

    use super::PANELS;
    use crate::{
        display::{canvas::Canvas, theme::Theme},
        protocol::{Art, Lyric, Player, Quota, Vitals, Window},
        sources::{
            pricing::{Model, Pricing, Rates},
            weather::Condition,
        },
        state::{Feed, Item, Machine, Service, State, Weather},
    };

    const SIZES: [(u16, u16); 8] = [
        (1, 1),
        (1, 60),
        (8, 3),
        (24, 8),
        (40, 15),
        (45, 60),
        (160, 45),
        (200, 2),
    ];

    fn item(title: &str, published: &str, index: usize) -> Item {
        Item {
            tag: if index == 0 {
                "an absurdly long tag label".to_owned()
            } else {
                "ci".to_owned()
            },
            title: title.to_owned(),
            detail: "a detail line that wraps at narrow widths 日本語 🚀".to_owned(),
            link: "https://example.com/a?b=c".to_owned(),
            discussion: (index == 0).then(|| "https://news.ycombinator.com/item?id=1".to_owned()),
            published: published.parse().unwrap(),
            date_only: index % 2 == 1,
        }
    }

    fn feeds(state: &mut State) {
        let titles = [
            "日本語のタイトルです。とても長いタイトルがここに続きます🚀 emoji ❄️ and more words",
            "",
            "a very long single token aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        ];
        for feed in [
            Feed::Changelogs,
            Feed::News,
            Feed::Notifications,
            Feed::Releases,
            Feed::Tweets,
        ] {
            let items = titles
                .iter()
                .enumerate()
                .map(|(index, title)| {
                    let published = format!("2026-12-{:02}T10:00:00Z", 24 - index);
                    item(title, &published, index)
                })
                .collect();
            state.feeds.insert(feed, items);
        }
    }

    fn services(state: &mut State) {
        state.services = vec![
            Service {
                name: "claude".into(),
                healthy: true,
                description: String::new(),
            },
            Service {
                name: "discord with a long name".into(),
                healthy: false,
                description: "major outage 日本".into(),
            },
        ];
    }

    fn money(
        state: &mut State,
        now: &ZonedDateTime,
        condition: Condition,
        sunrise: &str,
        sunset: &str,
    ) {
        state.weather = Some(Weather {
            temperature: -40.5,
            high: 120.0,
            low: -3.0,
            condition,
            sunrise: sunrise.parse().unwrap(),
            sunset: sunset.parse().unwrap(),
        });
        state.holidays = vec![date(2026, 12, 25)];
        state.pricing = Pricing {
            models: vec![Model {
                name: "deepseek-v4-flash-with-a-long-name".into(),
                off_peak: Rates {
                    cached: 0.1,
                    input: 0.2,
                    output: 0.3,
                },
                peak: Rates {
                    cached: 1.0,
                    input: 2.0,
                    output: 3.0,
                },
            }],
            ..Pricing::default()
        };
        let soon = now.timestamp() + SignedDuration::from_secs(3600);
        let past = now.timestamp() - SignedDuration::from_secs(10);
        state.quotas = vec![
            Quota {
                provider: "claude".into(),
                windows: vec![
                    Window {
                        seconds: 5 * 3600,
                        used: 80.0,
                        resets_at: Some(soon),
                    },
                    Window {
                        seconds: 7 * 86_400,
                        used: 120.0,
                        resets_at: Some(past),
                    },
                ],
                problem: Some("usage unavailable".into()),
            },
            Quota {
                provider: "antigravity".into(),
                windows: Vec::new(),
                problem: None,
            },
        ];
    }

    fn media(state: &mut State) {
        state.player = Some((
            Player {
                title: "Title 日本語 with words".into(),
                artist: "Artist".into(),
                album: "Album name that is long".into(),
                playing: true,
                position: 1000,
                length: 0,
            },
            Instant::now(),
        ));
        state.art = Some(Art {
            size: 48,
            pixels: vec![[200, 30, 90]; 48 * 48],
        });
        state.lyrics = (0..40)
            .map(|index| Lyric {
                milliseconds: index * 1500,
                text: if index % 5 == 0 {
                    String::new()
                } else {
                    format!("line {index} 日本語のうたです")
                },
            })
            .collect();
    }

    fn machines(state: &mut State) {
        state.machines.insert(
            "host".into(),
            Machine {
                vitals: Vitals {
                    host: "host".into(),
                    cpu: 99,
                    memory: 50,
                    disk: Some(90),
                    temperature: Some(96),
                    uptime: 1_000_000,
                    interval: 5,
                },
                seen: Instant::now(),
                cpu: (0..240)
                    .map(|index| u8::try_from(index % 101).unwrap())
                    .collect(),
            },
        );
        state.machines.insert(
            "old".into(),
            Machine {
                vitals: Vitals {
                    host: "old".into(),
                    cpu: 0,
                    memory: 0,
                    disk: None,
                    temperature: None,
                    uptime: -5,
                    interval: 0,
                },
                seen: Instant::now()
                    .checked_sub(Duration::from_secs(1000))
                    .unwrap(),
                cpu: VecDeque::new(),
            },
        );
    }

    fn sample(now: &ZonedDateTime, condition: Condition, sunrise: &str, sunset: &str) -> State {
        let mut state = State::default();
        feeds(&mut state);
        services(&mut state);
        money(&mut state, now, condition, sunrise, sunset);
        media(&mut state);
        machines(&mut state);
        state.pet.feed(now.timestamp(), Some(900));
        for step in 0..30 {
            let later = now.checked_add(SignedDuration::from_secs(step)).unwrap();
            state.advance_pet(&later);
        }
        state
    }

    #[test]
    fn every_panel_survives_small_and_odd_sizes() {
        let theme = Theme::detect();
        let cases = [
            (
                "2026-12-24T00:00[-05:00]",
                Condition::Clear,
                "2026-12-24T12:00:00Z",
                "2026-12-24T21:00:00Z",
            ),
            (
                "2026-06-21T23:59:59[+01:00]",
                Condition::Rain,
                "2026-06-20T23:00:00Z",
                "2026-06-21T23:00:00Z",
            ),
            (
                "2026-12-31T23:59:59[+13:00]",
                Condition::Snow,
                "2026-12-30T11:00:00Z",
                "2026-12-30T11:00:00Z",
            ),
        ];
        for (text, condition, sunrise, sunset) in cases {
            let now: ZonedDateTime = text.parse().unwrap();
            let state = sample(&now, condition, sunrise, sunset);
            for (width, height) in SIZES {
                for panel in PANELS {
                    for is_zoomed in [false, true] {
                        let area = Rect::new(0, 0, width, height);
                        let mut buffer = Buffer::empty(area);
                        let mut targets = Vec::new();
                        let mut canvas = Canvas {
                            buffer: &mut buffer,
                            area,
                            theme: &theme,
                            now: &now,
                            scroll: 2,
                            is_zoomed,
                            targets: &mut targets,
                        };
                        (panel.draw)(&mut canvas, &state);
                    }
                }
            }
        }
    }
}
