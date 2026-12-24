use unicode_width::UnicodeWidthStr;

use crate::{
    display::{
        canvas::Canvas,
        canvas::{cells, paint},
        layout::{Height, Placement},
    },
    panels::Panel,
    state::{Feed, State},
    utils::age,
};

pub const PANEL: Panel = Panel {
    name: "releases",
    sources: &["releases"],
    minimum: 5,
    placement: Placement::Normal,
    height: |_, _| Some(Height::Fill(2)),
    draw,
};

fn draw(canvas: &mut Canvas, state: &State) {
    let theme = canvas.theme;
    let items = state.feed(Feed::Releases);
    if items.is_empty() {
        canvas.line(0, paint("waiting for data", theme.faint));
        return;
    }

    let first = canvas.scroll.min(items.len() - 1);
    for (row, item) in (0..canvas.area.height).zip(&items[first..]) {
        let tag = match item.tag.as_str() {
            "leak" => theme.orange,
            "new" => theme.green,
            "open" => theme.blue,
            _ => theme.yellow,
        };
        let column = cells(item.tag.width()).max(4) + 1;
        canvas.line(row, paint(item.tag.as_str(), tag));
        canvas.line_at(column, row, paint(item.title.as_str(), theme.text));
        canvas.link(column, row, cells(item.title.width()), &item.link);

        let age = age(canvas.now, item.published, false);
        let right = format!("  {} {age:>6}", item.detail);
        canvas.line_right(row, paint(right, theme.faint));
    }
}
