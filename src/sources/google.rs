use std::time::Duration;

use anyhow::{Result, ensure};

use crate::{
    sources::{Context, Source, parse::release_notes},
    state::{Feed, Update},
};

pub const SOURCE: Source = Source {
    name: "gemini",
    interval: Duration::from_mins(30),
    fetch,
};

const PAGE: &str = "https://gemini.google/release-notes/";

fn fetch(context: &Context) -> Result<Update> {
    let items = release_notes(&context.text(PAGE)?, "gemini", PAGE, &["%Y.%m.%d"]);
    ensure!(!items.is_empty(), "gemini release notes have no entries");
    Ok(Update::Feed(Feed::Changelogs, items))
}
