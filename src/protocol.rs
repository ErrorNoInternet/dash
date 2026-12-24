use clap::ValueEnum;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::state::Item;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Message {
    Act(Action),
    Art(Option<Art>),
    Hello(String),
    Lyrics(Vec<Lyric>),
    Notifications(Result<Vec<Item>, String>),
    Player(Option<Player>),
    Quotas(Vec<Quota>),
    Vitals(Vitals),
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize, ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Back,
    Down,
    Feed,
    FocusNext,
    FocusPrevious,
    Help,
    PageNext,
    PagePrevious,
    Pause,
    Pet,
    Quit,
    Refresh,
    Top,
    Up,
    Zoom,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Art {
    pub size: usize,
    pub pixels: Vec<[u8; 3]>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Lyric {
    pub milliseconds: u64,
    pub text: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Player {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub position: u64,
    pub length: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Quota {
    pub provider: String,
    pub windows: Vec<Window>,
    pub problem: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Window {
    pub seconds: i64,
    pub used: f64,
    pub resets_at: Option<Timestamp>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Vitals {
    pub host: String,
    pub cpu: u8,
    pub memory: u8,
    pub disk: Option<u8>,
    pub temperature: Option<u8>,
    pub uptime: i64,
    pub interval: u64,
}
