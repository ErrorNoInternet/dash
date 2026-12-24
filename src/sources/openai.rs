use std::time::Duration;

use anyhow::{Context as _, Result, ensure};

use crate::{
    sources::{Context, Source, parse::release_notes},
    state::{Feed, Update},
};

pub const SOURCE: Source = Source {
    name: "chatgpt",
    interval: Duration::from_mins(30),
    fetch,
};

const PAGE: &str = "https://help.openai.com/en/articles/6825453-chatgpt-release-notes";

fn fetch(context: &Context) -> Result<Update> {
    let page = context.text(PAGE)?;
    let (_, article) = page
        .split_once("article-content")
        .context("chatgpt release notes missing article")?;
    let (article, _) = article
        .split_once("</article>")
        .context("chatgpt release notes missing end of article")?;
    let items = release_notes(
        article,
        "chatgpt",
        PAGE,
        &["%B %d, %Y", "%b %d, %Y", "%b %d %Y"],
    );
    ensure!(!items.is_empty(), "chatgpt release notes have no entries");
    Ok(Update::Feed(Feed::Changelogs, items))
}
