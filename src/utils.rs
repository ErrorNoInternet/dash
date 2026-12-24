use std::sync::LazyLock;

use anyhow::{Context, Result};
use jiff::{Timestamp, ZonedDateTime, tz::TimeZone};
use regex_lite::Regex;

use crate::constants::{DAY, HOUR, REQUEST_TIMEOUT, USER_AGENT};

static BLOCK_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)</?(?:br|div|h[1-6]|li|p|table|tbody|td|th|thead|tr|ul)\b[^>]*>")
        .expect("valid pattern")
});
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").expect("valid pattern"));

pub fn http_client() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(REQUEST_TIMEOUT))
        .user_agent(USER_AGENT)
        .build()
        .into()
}

pub fn html_text(html: &str) -> String {
    let spaced = BLOCK_TAG.replace_all(html, " ");
    clean(&html_escape::decode_html_entities(
        &TAG.replace_all(&spaced, ""),
    ))
}

const fn is_displayable(character: char) -> bool {
    !matches!(
        character,
        '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{2600}'..='\u{27bf}'
            | '\u{2b00}'..='\u{2bff}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{1f000}'..='\u{1faff}'
            | '\u{e0000}'..
    )
}

pub fn clean(text: &str) -> String {
    text.split(|character: char| character.is_whitespace() || character.is_control())
        .map(|word| {
            word.chars()
                .filter(|c| is_displayable(*c))
                .collect::<String>()
        })
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn duration(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let (days, hours, minutes) = (seconds / DAY, seconds % DAY / HOUR, seconds % HOUR / 60);
    match (days, hours, minutes) {
        (0, 0, 0) => format!("{seconds}s"),
        (0, 0, _) => format!("{minutes}m"),
        (0, _, _) => format!("{hours}h {minutes:02}m"),
        _ => format!("{days}d {hours}h"),
    }
}

pub fn age(now: &ZonedDateTime, moment: Timestamp, date_only: bool) -> String {
    let zone = if date_only {
        TimeZone::UTC
    } else {
        now.time_zone().clone()
    };
    let date = moment.to_zoned_datetime(zone).date();
    let days = date.until(now.date()).map_or(0, |span| span.get_days());
    let seconds = now.timestamp().as_second() - moment.as_second();

    match (days, seconds) {
        (i32::MIN..=0, _) if date_only => "today".to_owned(),
        (_, i64::MIN..60) if !date_only => "now".to_owned(),
        (_, 60..HOUR) if !date_only => format!("{}m", seconds / 60),
        (_, HOUR..DAY) if !date_only => format!("{}h", seconds / HOUR),
        (..=6, _) => format!("{}d", days.max(1)),
        _ => date.strftime("%b %-d").to_string().to_lowercase(),
    }
}

pub fn select<T: Copy>(
    kind: &str,
    names: &[String],
    known: &[T],
    name_of: impl Fn(&T) -> &'static str,
) -> Result<Vec<T>> {
    if names.is_empty() {
        return Ok(known.to_vec());
    }
    names
        .iter()
        .map(|name| {
            known
                .iter()
                .find(|item| name_of(item) == name)
                .copied()
                .with_context(|| {
                    let known: Vec<_> = known.iter().map(&name_of).collect();
                    format!(
                        "unknown {kind} {name}, expected one of {}",
                        known.join(", ")
                    )
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_removes_escapes_and_emoji() {
        assert_eq!(clean("a\u{1b}[31m  b\n🚀 c ❄\u{fe0f}"), "a [31m b c");
    }

    #[test]
    fn html_text_keeps_inline_tags_tight() {
        assert_eq!(
            html_text("<p>it&#x27;s <b>new</b>.<br/>see <a href='x'>docs</a>.</p>"),
            "it's new. see docs."
        );
    }

    #[test]
    fn age_uses_calendar_days_for_dates() {
        let now: ZonedDateTime = "2026-12-23T23:30[-05:00]".parse().unwrap();
        let age = |moment: &str, date_only| age(&now, moment.parse().unwrap(), date_only);
        assert_eq!(age("2026-12-23T00:00:00Z", true), "today");
        assert_eq!(age("2026-12-22T00:00:00Z", true), "1d");
        assert_eq!(age("2026-12-01T00:00:00Z", true), "dec 1");
        assert_eq!(age("2026-12-24T04:18:00Z", false), "12m");
        assert_eq!(age("2026-12-23T14:30:00Z", false), "14h");
    }
}
