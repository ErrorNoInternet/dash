use std::{num::NonZeroU64, time::Duration};

pub const USER_AGENT: &str = concat!("dash/", env!("CARGO_PKG_VERSION"));
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(25);
pub const SOURCE_RETRY: Duration = Duration::from_mins(2);
pub const FEED_LENGTH: usize = 80;

pub const COLUMN_WIDTH: u16 = 46;
pub const COLUMN_GAP: u16 = 2;
pub const MAXIMUM_COLUMN_WIDTH: u16 = 2 * COLUMN_WIDTH;
pub const MAXIMUM_COLUMNS: u16 = 6;

pub const IDLE_AFTER_INPUT: Duration = Duration::from_mins(1);
pub const VITALS_INTERVAL: Duration = Duration::from_secs(5);
pub const MACHINE_SECONDS: NonZeroU64 = NonZeroU64::new(15).unwrap();
pub const VITALS_HISTORY: usize = 240;
pub const QUOTAS_INTERVAL: Duration = Duration::from_mins(5);
pub const NOTIFICATIONS_INTERVAL: Duration = Duration::from_mins(5);
pub const QUOTAS_COOLDOWN: Duration = Duration::from_secs(30);
pub const RECONNECT_DELAY: Duration = Duration::from_secs(10);

pub const HOUR: i64 = 60 * 60;
pub const DAY: i64 = 24 * HOUR;
pub const ART_SIZE: u32 = 48;
