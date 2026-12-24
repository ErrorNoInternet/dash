use std::num::NonZeroU16;

use jiff::ZonedDateTime;
use ratatui::{
    buffer::{Buffer, CellDiffOption},
    layout::Rect,
    style::{Color, Style},
    text::{Line, Span},
};

use unicode_width::UnicodeWidthStr;

use crate::display::{mouse::Target, theme::Theme};

pub struct Canvas<'a> {
    pub buffer: &'a mut Buffer,
    pub area: Rect,
    pub theme: &'a Theme,
    pub now: &'a ZonedDateTime,
    pub scroll: usize,
    pub is_zoomed: bool,
    pub targets: &'a mut Vec<(Rect, Target)>,
}

impl Canvas<'_> {
    pub fn line<'b>(&mut self, row: u16, line: impl Into<Line<'b>>) {
        self.line_at(0, row, line);
    }

    pub fn line_at<'b>(&mut self, column: u16, row: u16, line: impl Into<Line<'b>>) {
        if row < self.area.height && column < self.area.width {
            self.buffer.set_line(
                self.area.x + column,
                self.area.y + row,
                &line.into(),
                self.area.width - column,
            );
        }
    }

    pub fn put(&mut self, column: u16, row: u16, character: char, style: Style) {
        if row < self.area.height && column < self.area.width {
            self.buffer[(self.area.x + column, self.area.y + row)]
                .set_char(character)
                .set_style(style);
        }
    }

    pub fn line_right<'b>(&mut self, row: u16, line: impl Into<Line<'b>>) {
        let line = line.into();
        let column = self.area.width.saturating_sub(cells(line.width()));
        self.line_at(column, row, line);
    }

    pub fn link(&mut self, column: u16, row: u16, width: u16, url: &str) {
        if !self.theme.has_links || !is_safe_url(url) {
            return;
        }
        let area = Rect::new(self.area.x + column, self.area.y + row, width, 1);
        self.target(area, Target::Link(url.to_owned()));
        let mut covered = 0;
        for position in area.intersection(self.area).positions() {
            if position.x < covered {
                continue;
            }
            let cell = &mut self.buffer[position];
            let width = cells(cell.symbol().width()).max(1);
            covered = position.x + width;
            let symbol = format!("\x1b]8;;{url}\x1b\\{}\x1b]8;;\x1b\\", cell.symbol());
            cell.set_symbol(&symbol);
            if let Some(width) = NonZeroU16::new(width) {
                cell.set_diff_option(CellDiffOption::ForcedWidth(width));
            }
        }
    }

    pub fn target(&mut self, area: Rect, target: Target) {
        self.targets.push((area.intersection(self.area), target));
    }

    pub fn block(&mut self, column: u16, row: u16, top: Color, bottom: Color) {
        if row < self.area.height && column < self.area.width {
            let cell = &mut self.buffer[(self.area.x + column, self.area.y + row)];
            match (top, bottom) {
                (Color::Reset, Color::Reset) => cell.set_symbol(" "),
                (Color::Reset, bottom) => cell.set_symbol("▄").set_fg(bottom),
                (top, Color::Reset) => cell.set_symbol("▀").set_fg(top),
                (top, bottom) if top == bottom => cell.set_symbol("█").set_fg(top),
                (top, bottom) => cell.set_symbol("▀").set_fg(top).set_bg(bottom),
            };
        }
    }

    pub fn within(&mut self, area: Rect) -> Canvas<'_> {
        Canvas {
            area: area.intersection(self.area),
            buffer: self.buffer,
            theme: self.theme,
            now: self.now,
            scroll: self.scroll,
            is_zoomed: self.is_zoomed,
            targets: self.targets,
        }
    }
}

fn is_safe_url(url: &str) -> bool {
    ["http://", "https://"]
        .iter()
        .any(|scheme| url.starts_with(scheme))
        && url.bytes().all(|byte| byte.is_ascii_graphic())
}

pub fn cells(count: usize) -> u16 {
    u16::try_from(count).unwrap_or(u16::MAX)
}

pub fn paint<'a>(text: impl Into<std::borrow::Cow<'a, str>>, color: Color) -> Span<'a> {
    Span::styled(text, Style::new().fg(color))
}

pub fn wrap(text: &str, width: u16, maximum: usize) -> Vec<String> {
    let mut lines: Vec<String> = textwrap::wrap(text, usize::from(width.max(1)))
        .into_iter()
        .map(std::borrow::Cow::into_owned)
        .collect();
    if lines.len() > maximum {
        lines.truncate(maximum);
        if let Some(last) = lines.last_mut() {
            while last.width() >= usize::from(width.max(1)) {
                last.pop();
            }
            last.push('…');
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsafe_urls_are_not_linked() {
        assert!(is_safe_url("https://example.com/a?b=c#d"));
        assert!(!is_safe_url("https://example.com/\x1b\\\x1b[2J"));
        assert!(!is_safe_url("file:///etc/passwd"));
    }
}
