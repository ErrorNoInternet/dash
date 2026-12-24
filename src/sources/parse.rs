use std::sync::LazyLock;

use anyhow::{Context, Result};
use feed_rs::model::Entry;
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use regex_lite::Regex;

use crate::{state::Item, utils::html_text};

const DETAIL_LENGTH: usize = 400;

static BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<(h1|h2|h3|p)\b[^>]*>(.*?)</(?:h1|h2|h3|p)>").expect("valid pattern")
});

pub fn entries(text: &str) -> Result<Vec<Entry>> {
    Ok(feed_rs::parser::parse(text.as_bytes())
        .context("invalid feed")?
        .entries)
}

pub fn published(entry: &Entry) -> Option<Timestamp> {
    Some(entry.published.as_ref()?.timestamp())
}

pub fn first_paragraph(html: &str) -> Option<String> {
    BLOCK
        .captures_iter(html)
        .find(|block| &block[1] == "p")
        .map(|block| html_text(&block[2]))
}

fn slug(text: &str) -> String {
    text.split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_lowercase()
}

fn parse_date(text: &str, formats: &[&str]) -> Option<Date> {
    formats
        .iter()
        .find_map(|format| Date::strptime(format, text).ok())
}

pub fn release_notes(html: &str, tag: &str, link: &str, date_formats: &[&str]) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    let mut published = None;
    let mut date_level = None;
    let mut item_level = None;

    for block in BLOCK.captures_iter(html) {
        let (_, [level, body]) = block.extract();
        let text = html_text(body);
        let is_heading = level != "p";
        if text.is_empty() {
            continue;
        }

        if is_heading && let Some(date) = parse_date(&text, date_formats) {
            date_level.get_or_insert(level);
            item_level = None;
            published = date
                .to_zoned_datetime(TimeZone::UTC)
                .ok()
                .map(|midnight| midnight.timestamp());
        } else if !is_heading
            && let Some(item) = items.last_mut()
            && item.detail.is_empty()
            && Some(item.published) == published
        {
            text.strip_prefix("What: ")
                .unwrap_or(&text)
                .chars()
                .take(DETAIL_LENGTH)
                .for_each(|character| item.detail.push(character));
        } else if Some(level) == date_level {
            item_level = None;
            published = None;
        } else if is_heading
            && let Some(published) = published
            && *item_level.get_or_insert(level) == level
        {
            items.push(Item {
                tag: tag.to_owned(),
                link: format!("{link}#{}-{}", published.as_second(), slug(&text)),
                title: text,
                detail: String::new(),
                published,
                date_only: true,
                discussion: None,
            });
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGLISH_DATES: &[&str] = &["%B %d, %Y", "%b %d, %Y", "%b %d %Y"];

    #[test]
    fn release_notes_group_titles_under_dates() {
        let html = "<h1>Release notes</h1><p>intro</p>\
            <h1>December 23, 2026</h1><h2><b>Add sound</b></h2><p>first</p><p>second</p>\
            <h2>Voice</h2><h1>December 22, 2026</h1><h2>Dots</h2><p>third</p>";
        let items = release_notes(html, "chatgpt", "x", ENGLISH_DATES);
        let summary: Vec<_> = items
            .iter()
            .map(|item| (item.title.as_str(), item.detail.as_str()))
            .collect();
        assert_eq!(
            summary,
            [("Add sound", "first"), ("Voice", ""), ("Dots", "third")]
        );
        assert!(items[0].published > items[2].published);
    }

    #[test]
    fn release_notes_skip_sub_headings() {
        let html = "<h1>December 23, 2026</h1><h2>Chat</h2><p>chat text</p>\
            <h3>Web</h3><p>web text</p><h2>Other</h2><p>other text</p>";
        let titles: Vec<_> = release_notes(html, "chatgpt", "x", ENGLISH_DATES)
            .into_iter()
            .map(|item| item.title)
            .collect();
        assert_eq!(titles, ["Chat", "Other"]);
    }

    #[test]
    fn release_notes_end_at_a_heading_of_the_date_level() {
        let html = "<h2>2026.12.15</h2><h3>Feature</h3><p>What: new</p>\
            <h2>Change your region and language</h2><h3>Americas</h3>";
        let titles: Vec<_> = release_notes(html, "gemini", "x", &["%Y.%m.%d"])
            .into_iter()
            .map(|item| item.title)
            .collect();
        assert_eq!(titles, ["Feature"]);
    }

    #[test]
    fn release_notes_paragraph_belongs_to_its_own_date() {
        let html = "<h1>December 23, 2026</h1><h2>A</h2>\
            <h1>December 22, 2026</h1><p>intro</p><h2>B</h2>";
        let items = release_notes(html, "chatgpt", "x", ENGLISH_DATES);
        let summary: Vec<_> = items
            .iter()
            .map(|item| (item.title.as_str(), item.detail.as_str()))
            .collect();
        assert_eq!(summary, [("A", ""), ("B", "")]);
    }

    #[test]
    fn release_notes_read_abbreviated_month_dates() {
        let html = "<h1>Dec 12, 2024</h1><h2>Canvas</h2><p>new</p><h1>Feb 9 2023</h1><h2>Old</h2>";
        let items = release_notes(html, "chatgpt", "x", ENGLISH_DATES);
        let dates: Vec<_> = items
            .iter()
            .map(|item| item.published.to_string())
            .collect();
        assert_eq!(dates, ["2024-12-12T00:00:00Z", "2023-02-09T00:00:00Z"]);
    }
}
