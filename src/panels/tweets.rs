use crate::{
    display::{
        canvas::Canvas,
        layout::{Height, Placement},
    },
    panels::{Panel, feed},
    state::{Feed, State},
};

pub const PANEL: Panel = Panel {
    name: "tweets",
    sources: &["tweets"],
    minimum: 6,
    placement: Placement::Normal,
    height: |_, _| Some(Height::Fill(3)),
    draw,
};

const STYLE: feed::Style = feed::Style {
    lines: 4,
    tag_color: |theme, tag| {
        let colors = [theme.blue, theme.green, theme.orange, theme.yellow];
        let hash = tag.bytes().map(usize::from).sum::<usize>();
        colors[hash % colors.len()]
    },
};

fn draw(canvas: &mut Canvas, state: &State) {
    feed::draw(canvas, state.feed(Feed::Tweets), &STYLE);
}
