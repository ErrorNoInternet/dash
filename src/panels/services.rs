use ratatui::text::Line;

use crate::{
    display::{
        canvas::{Canvas, cells, paint},
        layout::{Height, Placement},
    },
    panels::Panel,
    state::{Service, State},
};

pub const PANEL: Panel = Panel {
    name: "services",
    sources: &["services"],
    minimum: 1,
    placement: Placement::Normal,
    height: |state, width| {
        Some(Height::Fixed(
            cells(healthy_rows(state, width).len() + troubled(state).count()).max(1),
        ))
    },
    draw,
};

fn troubled(state: &State) -> impl Iterator<Item = &Service> {
    state.services.iter().filter(|service| !service.healthy)
}

fn healthy_rows(state: &State, width: u16) -> Vec<Vec<&str>> {
    let mut rows: Vec<Vec<&str>> = Vec::new();
    let mut used = usize::from(width) + 1;
    for service in state.services.iter().filter(|service| service.healthy) {
        let needed = service.name.len() + 4;
        if used + needed > usize::from(width) {
            rows.push(Vec::new());
            used = 0;
        }
        used += needed;
        if let Some(row) = rows.last_mut() {
            row.push(&service.name);
        }
    }
    rows
}

fn draw(canvas: &mut Canvas, state: &State) {
    let theme = canvas.theme;
    if state.services.is_empty() {
        canvas.line(0, paint("waiting for data", theme.faint));
        return;
    }

    let mut row = 0;
    for service in troubled(state) {
        canvas.line(
            row,
            Line::from(vec![
                paint("■ ", theme.red),
                paint(format!("{} ", service.name), theme.text),
                paint(service.description.as_str(), theme.orange),
            ]),
        );
        row += 1;
    }
    for names in healthy_rows(state, canvas.area.width) {
        let spans = names.into_iter().flat_map(|name| {
            [
                paint("■ ", theme.green),
                paint(format!("{name}  "), theme.muted),
            ]
        });
        canvas.line(row, Line::from_iter(spans));
        row += 1;
    }
}
