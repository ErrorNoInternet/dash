use crate::{
    display::{
        canvas::{Canvas, cells},
        layout::{Height, Placement},
    },
    panels::{Panel, feed},
    state::{Feed, State},
};

pub const PANEL: Panel = Panel {
    name: "github",
    sources: &["notifications"],
    minimum: 2,
    placement: Placement::Normal,
    height: |state, _| {
        let count = state.feed(Feed::Notifications).len();
        let is_failing = state.failures.contains_key("notifications");
        (count > 0 || is_failing).then(|| Height::UpTo(cells(count * 2).min(MAXIMUM_ROWS)))
    },
    draw,
};

const MAXIMUM_ROWS: u16 = 12;

const STYLE: feed::Style = feed::Style {
    lines: 2,
    tag_color: |theme, tag| match tag {
        "alert" => theme.red,
        "assign" | "mention" | "review" | "team" => theme.yellow,
        _ => theme.blue,
    },
};

fn draw(canvas: &mut Canvas, state: &State) {
    feed::draw(canvas, state.feed(Feed::Notifications), &STYLE);
}
