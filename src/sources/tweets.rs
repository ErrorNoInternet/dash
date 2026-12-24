use std::time::Duration;

use anyhow::Result;

use crate::{
    sources::{
        Context, Source,
        parse::{entries, first_paragraph, published},
    },
    state::{Feed, Item, Update},
    utils::clean,
};

pub const SOURCE: Source = Source {
    name: "tweets",
    interval: Duration::from_mins(10),
    fetch,
};

fn without_links(text: &str) -> String {
    text.split(' ')
        .filter(|word| !word.contains("t.co/"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse(text: &str, nitter: &str, label: &str) -> Result<Vec<Item>> {
    let items = entries(text)?
        .into_iter()
        .filter_map(|entry| {
            let title = clean(&entry.title.as_ref()?.content);
            if title.starts_with("R to @") {
                return None;
            }
            let prefix = if title.starts_with("RT by @") {
                "RT "
            } else {
                ""
            };
            let body = entry
                .summary
                .as_ref()
                .and_then(|summary| first_paragraph(&summary.content))
                .filter(|body| !body.is_empty())
                .unwrap_or(title);
            let body = without_links(&body);
            if body.is_empty() {
                return None;
            }
            Some(Item {
                tag: label.to_owned(),
                title: format!("{prefix}{body}"),
                detail: String::new(),
                link: entry
                    .links
                    .first()?
                    .href
                    .replacen(nitter, "https://x.com", 1),
                published: published(&entry)?,
                date_only: false,
                discussion: None,
            })
        })
        .collect();
    Ok(items)
}

fn fetch(context: &Context) -> Result<Update> {
    let results: Vec<_> = context
        .config
        .accounts
        .iter()
        .map(|(handle, label)| {
            let text = context.text(&format!("{}/{handle}/rss", context.config.nitter))?;
            parse(&text, &context.config.nitter, label)
        })
        .collect();
    if results.iter().any(Result::is_ok) {
        let items = results.into_iter().flatten().flatten().collect();
        return Ok(Update::Feed(Feed::Tweets, items));
    }
    let items = results.into_iter().collect::<Result<Vec<_>>>()?;
    Ok(Update::Feed(Feed::Tweets, items.concat()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retweets_without_text_are_dropped() {
        let text = r#"<?xml version="1.0"?>
            <rss version="2.0"><channel><title>a</title>
            <item>
              <title>RT by @a: https://t.co/abc</title>
              <link>https://nitter.cf/a/status/1#m</link>
              <description>&lt;p&gt;https://t.co/abc&lt;/p&gt;</description>
              <pubDate>Wed, 23 Dec 2026 10:00:00 GMT</pubDate>
            </item>
            <item>
              <title>hello</title>
              <link>https://nitter.cf/a/status/2#m</link>
              <description>&lt;p&gt;hello&lt;/p&gt;</description>
              <pubDate>Wed, 23 Dec 2026 11:00:00 GMT</pubDate>
            </item>
            </channel></rss>"#;
        let titles: Vec<_> = parse(text, "https://nitter.cf", "a")
            .unwrap()
            .into_iter()
            .map(|item| item.title)
            .collect();
        assert_eq!(titles, ["hello"]);
    }
}
