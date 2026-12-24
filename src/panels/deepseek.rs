use jiff::{SignedDuration, Timestamp};
use ratatui::{style::Stylize, text::Line};

use crate::{
    constants::{DAY, HOUR},
    display::{
        canvas::{Canvas, cells, paint},
        layout::{Height, Placement},
    },
    panels::Panel,
    sources::pricing::Rates,
    state::State,
    utils::duration,
};

pub const PANEL: Panel = Panel {
    name: "deepseek",
    sources: &["pricing", "holidays"],
    minimum: 3,
    placement: Placement::Normal,
    height: |state, _| Some(Height::Fixed(3 + cells(state.pricing.models.len()))),
    draw,
};

fn draw(canvas: &mut Canvas, state: &State) {
    let theme = canvas.theme;
    let now = canvas.now.timestamp();
    let pricing = &state.pricing;
    let is_peak = pricing.is_peak(&state.holidays, now);
    let (label, next, color) = if is_peak {
        ("peak", "half price", theme.red)
    } else {
        ("off-peak", "peak", theme.green)
    };

    canvas.line(0, paint(label, color).bold());
    if let Some(change) = pricing.next_change(&state.holidays, now) {
        let remaining = duration(change.as_second() - now.as_second());
        let until = change
            .to_zoned_datetime(canvas.now.time_zone().clone())
            .strftime(if change.as_second() - now.as_second() < DAY {
                "%H:%M"
            } else {
                "%a %H:%M"
            })
            .to_string()
            .to_lowercase();
        let mut line = Line::from(vec![
            paint(format!("{next} in "), theme.muted),
            paint(remaining.clone(), theme.text).bold(),
            paint(format!(" at {until}"), theme.faint),
        ]);
        if label.len() + line.width() >= usize::from(canvas.area.width) {
            line = Line::from(paint(remaining, theme.text).bold());
        }
        canvas.line_right(0, line);
    }

    draw_day(canvas, state, now);

    for (row, model) in (3..).zip(&pricing.models) {
        let Rates {
            cached,
            input,
            output,
        } = if is_peak {
            &model.peak
        } else {
            &model.off_peak
        };
        canvas.line(
            row,
            paint(model.name.trim_start_matches("deepseek-"), theme.text),
        );
        canvas.line_right(
            row,
            Line::from(vec![
                paint(" in ", theme.faint),
                paint(format!("${input}"), theme.text),
                paint(" hit ", theme.faint),
                paint(format!("${cached}"), theme.text),
                paint(" out ", theme.faint),
                paint(format!("${output}"), theme.text),
            ]),
        );
    }
}

fn draw_day(canvas: &mut Canvas, state: &State, now: Timestamp) {
    let theme = canvas.theme;
    let width = i64::from(canvas.area.width);
    let at = |column: u16| now + SignedDuration::from_secs(i64::from(column) * DAY / width);

    for column in 0..canvas.area.width {
        let bar = if state.pricing.is_peak(&state.holidays, at(column)) {
            paint("█", theme.red)
        } else {
            paint("▄", theme.green)
        };
        canvas.line_at(column, 1, bar);
    }

    let step = if width >= 40 { 3 } else { 6 };
    let local = now.as_second() + i64::from(canvas.now.offset().seconds());
    let next_hour = HOUR - local.rem_euclid(HOUR);
    for offset in (0..24).map(|hour| next_hour + hour * HOUR) {
        let moment = (now + SignedDuration::from_secs(offset))
            .to_zoned_datetime(canvas.now.time_zone().clone());
        let column = u16::try_from(offset * width / DAY).unwrap_or(0);
        if moment.hour() % step == 0 && column + 2 <= canvas.area.width {
            canvas.line_at(
                column,
                2,
                paint(moment.strftime("%H").to_string(), theme.faint),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use jiff::ZonedDateTime;
    use ratatui::{buffer::Buffer, layout::Rect};

    use super::*;
    use crate::display::theme::Theme;

    #[test]
    fn hour_labels_sit_on_local_hours() {
        let now: ZonedDateTime = "2026-12-24T10:15[+05:30]".parse().unwrap();
        let area = Rect::new(0, 0, 60, 3);
        let mut buffer = Buffer::empty(area);
        let theme = Theme::detect();
        let mut targets = Vec::new();
        let mut canvas = Canvas {
            buffer: &mut buffer,
            area,
            theme: &theme,
            now: &now,
            scroll: 0,
            is_zoomed: false,
            targets: &mut targets,
        };
        draw_day(&mut canvas, &State::default(), now.timestamp());
        assert_eq!(buffer[(4, 2)].symbol(), "1");
        assert_eq!(buffer[(5, 2)].symbol(), "2");
    }
}
