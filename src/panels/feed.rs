use ratatui::{
    style::{Color, Stylize},
    text::Line,
};

use unicode_width::UnicodeWidthStr;

use crate::{
    constants::{DAY, HOUR},
    display::{
        canvas::{Canvas, cells, paint, wrap},
        theme::Theme,
    },
    state::Item,
    utils::age,
};

const NARROW: u16 = 38;
const AGE_WIDTH: u16 = 7;
const FRESH: i64 = 6 * HOUR;
const OLD: i64 = 7 * DAY;

pub struct Style {
    pub lines: usize,
    pub tag_color: fn(&Theme, &str) -> Color,
}

pub fn draw(canvas: &mut Canvas, items: &[Item], style: &Style) {
    if items.is_empty() {
        canvas.line(0, paint("waiting for data", canvas.theme.faint));
        return;
    }

    let tag_width = cells(items.iter().map(|item| item.tag.len()).max().unwrap_or(0)) + 1;
    let is_narrow = canvas.area.width < NARROW || canvas.area.width <= tag_width + AGE_WIDTH;
    let (indent, text_width) = if is_narrow {
        (0, canvas.area.width)
    } else {
        (tag_width, canvas.area.width - tag_width - AGE_WIDTH)
    };
    let maximum = if canvas.is_zoomed {
        usize::MAX
    } else {
        style.lines
    };

    let first = canvas.scroll.min(items.len() - 1);
    let mut row = 0;
    for item in &items[first..] {
        if row >= canvas.area.height {
            break;
        }
        let seconds = canvas.now.timestamp().as_second() - item.published.as_second();
        let color = if seconds > OLD {
            canvas.theme.muted
        } else {
            canvas.theme.text
        };

        canvas.line(
            row,
            paint(
                item.tag.as_str(),
                (style.tag_color)(canvas.theme, &item.tag),
            ),
        );
        let tag_link = item.discussion.as_ref().unwrap_or(&item.link);
        canvas.link(0, row, cells(item.tag.width()), tag_link);
        canvas.line_right(
            row,
            paint(
                age(canvas.now, item.published, item.date_only),
                canvas.theme.faint,
            ),
        );
        row += u16::from(is_narrow);

        for line in wrap(&item.title, text_width, maximum) {
            let width = cells(line.width());
            let mut span = paint(line, color);
            if seconds < FRESH && !item.date_only {
                span = span.bold();
            }
            canvas.line_at(indent, row, span);
            canvas.link(indent, row, width, &item.link);
            row += 1;
        }
        if canvas.is_zoomed && !item.detail.is_empty() {
            for line in wrap(&item.detail, text_width, 4) {
                canvas.line_at(indent, row, Line::from(paint(line, canvas.theme.muted)));
                row += 1;
            }
        }
    }
}
