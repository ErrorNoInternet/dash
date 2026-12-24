use crate::{
    display::{
        canvas::Canvas,
        layout::{Height, Placement},
    },
    panels::{Panel, feed},
    state::{Feed, State},
};

pub const PANEL: Panel = Panel {
    name: "changelogs",
    sources: &["claude", "chatgpt", "gemini"],
    minimum: 5,
    placement: Placement::Normal,
    height: |_, _| Some(Height::Fill(2)),
    draw,
};

const STYLE: feed::Style = feed::Style {
    lines: 2,
    tag_color: |theme, tag| match tag {
        "claude" => theme.orange,
        "chatgpt" => theme.green,
        _ => theme.blue,
    },
};

fn draw(canvas: &mut Canvas, state: &State) {
    feed::draw(canvas, state.feed(Feed::Changelogs), &STYLE);
}
