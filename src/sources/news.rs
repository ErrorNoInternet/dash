use std::time::Duration;

use anyhow::Result;
use jiff::Timestamp;
use serde::Deserialize;

use crate::{
    sources::{Context, Source},
    state::{Feed, Item, Update},
    utils::clean,
};

pub const SOURCE: Source = Source {
    name: "news",
    interval: Duration::from_mins(10),
    fetch,
};

#[derive(Deserialize)]
struct FrontPage {
    hits: Vec<Story>,
}

#[derive(Deserialize)]
struct Story {
    title: String,
    url: Option<String>,
    points: u32,
    num_comments: Option<u32>,
    created_at: Timestamp,
    #[serde(rename = "objectID")]
    id: String,
}

fn fetch(context: &Context) -> Result<Update> {
    let page: FrontPage = context
        .json("https://hn.algolia.com/api/v1/search?tags=story,front_page&hitsPerPage=30")?;
    let items = page
        .hits
        .into_iter()
        .map(|story| {
            let discussion = format!("https://news.ycombinator.com/item?id={}", story.id);
            Item {
                tag: story.points.to_string(),
                title: clean(&story.title),
                detail: format!("{} comments", story.num_comments.unwrap_or(0)),
                link: story.url.unwrap_or_else(|| discussion.clone()),
                discussion: Some(discussion),
                published: story.created_at,
                date_only: false,
            }
        })
        .collect();
    Ok(Update::Feed(Feed::News, items))
}
