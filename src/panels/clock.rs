use ratatui::{style::Stylize, text::Line};

use crate::{
    display::{
        canvas::{Canvas, paint},
        layout::{Height, Placement},
    },
    panels::{Panel, digits},
    state::State,
};

pub const PANEL: Panel = Panel {
    name: "clock",
    sources: &["weather"],
    minimum: 4,
    placement: Placement::Normal,
    height: |state, width| {
        let digits = digits::height(digits::scale("00:00", width, 5));
        Some(Height::UpTo(digits + rows_below(state)))
    },
    draw,
};

fn rows_below(state: &State) -> u16 {
    1 + u16::from(state.weather.is_some())
}

fn draw(canvas: &mut Canvas, state: &State) {
    let theme = canvas.theme;
    let time = canvas.now.strftime("%H:%M").to_string();
    let seconds = canvas.now.strftime(":%S").to_string();
    let rows = canvas.area.height.saturating_sub(rows_below(state));

    let scale = digits::scale(&time, canvas.area.width, rows);
    let mut row = 1;
    if scale == 0 {
        canvas.line(0, paint(format!("{time}{seconds}"), theme.text).bold());
    } else {
        digits::draw(canvas, &time, scale, theme.text);
        row = digits::height(scale);
    }

    let mut date = Line::from(paint(
        canvas.now.strftime("%A, %B %-d").to_string().to_lowercase(),
        theme.blue,
    ));
    if scale > 0 {
        date.push_span(paint(format!("  {time}{seconds}"), theme.faint));
    }
    canvas.line(row, date);

    if let Some(weather) = &state.weather {
        canvas.line(
            row + 1,
            Line::from(vec![
                paint(format!("{:.0}° ", weather.temperature), theme.yellow),
                paint(weather.condition.name(), theme.text),
                paint(
                    format!("  {:.0}° to {:.0}°", weather.low, weather.high),
                    theme.muted,
                ),
            ]),
        );
    }
}
