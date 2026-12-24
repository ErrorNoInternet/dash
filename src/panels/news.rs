use crate::{
    display::{
        canvas::Canvas,
        layout::{Height, Placement},
    },
    panels::{Panel, feed},
    state::{Feed, State},
};

pub const PANEL: Panel = Panel {
    name: "hacker news",
    sources: &["news"],
    minimum: 5,
    placement: Placement::Normal,
    height: |_, _| Some(Height::Fill(2)),
    draw,
};

const STYLE: feed::Style = feed::Style {
    lines: 2,
    tag_color: |theme, _| theme.orange,
};

fn draw(canvas: &mut Canvas, state: &State) {
    feed::draw(canvas, state.feed(Feed::News), &STYLE);
}
