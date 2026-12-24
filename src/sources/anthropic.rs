use std::time::Duration;

use anyhow::Result;

use crate::{
    sources::{
        Context, Source,
        parse::{entries, published},
    },
    state::{Feed, Item, Update},
    utils::{clean, html_text},
};

pub const SOURCE: Source = Source {
    name: "claude",
    interval: Duration::from_mins(30),
    fetch,
};

fn fetch(context: &Context) -> Result<Update> {
    let items = entries(&context.text("https://claude.com/changelog/rss.xml")?)?
        .into_iter()
        .filter_map(|entry| {
            Some(Item {
                tag: "claude".to_owned(),
                published: published(&entry)?,
                link: entry.links.first()?.href.clone(),
                title: clean(&entry.title?.content),
                detail: entry
                    .summary
                    .map_or_default(|summary| html_text(&summary.content)),
                date_only: false,
                discussion: None,
            })
        })
        .collect();
    Ok(Update::Feed(Feed::Changelogs, items))
}
