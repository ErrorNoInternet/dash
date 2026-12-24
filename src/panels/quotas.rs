use jiff::Timestamp;
use ratatui::text::Line;

use crate::{
    constants::{DAY, HOUR},
    display::{
        canvas::{Canvas, cells, paint},
        layout::{Height, Placement},
    },
    panels::Panel,
    protocol::Window,
    state::State,
    utils::duration,
};

pub const PANEL: Panel = Panel {
    name: "quotas",
    sources: &[],
    minimum: 2,
    placement: Placement::Normal,
    height: |state, _| {
        let rows: usize = state
            .quotas
            .iter()
            .map(|quota| quota.windows.len() + usize::from(quota.problem.is_some()))
            .sum();
        Some(Height::Fixed(cells(rows).max(1)))
    },
    draw,
};

const WINDOW_WIDTH: u16 = 4;
const PERCENT_WIDTH: u16 = 5;
const RESET_WIDTH: u16 = 8;
const MINIMUM_BAR: u16 = 6;
const LOW: f64 = 10.0;

struct Standing {
    left: f64,
    time_left: Option<f64>,
    resets_in: Option<i64>,
}

#[allow(clippy::cast_precision_loss)]
fn standing(window: &Window, now: Timestamp) -> Standing {
    let resets_in = window
        .resets_at
        .map(|reset| reset.as_second() - now.as_second())
        .filter(|seconds| *seconds > 0);
    let has_reset = window.resets_at.is_some() && resets_in.is_none();
    Standing {
        left: if has_reset {
            100.0
        } else {
            (100.0 - window.used).clamp(0.0, 100.0)
        },
        time_left: resets_in
            .map(|seconds| (seconds as f64 / window.seconds as f64 * 100.0).min(100.0)),
        resets_in,
    }
}

fn window_name(seconds: i64) -> String {
    if seconds < DAY {
        format!("{}h", seconds / HOUR)
    } else {
        format!("{}d", seconds / DAY)
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn portion(width: u16, percent: f64) -> u16 {
    (f64::from(width) * percent / 100.0).round() as u16
}

fn draw(canvas: &mut Canvas, state: &State) {
    let theme = canvas.theme;
    if state.quotas.is_empty() {
        canvas.line(0, paint("waiting for the agent", theme.faint));
        return;
    }

    let longest = state.quotas.iter().map(|quota| quota.provider.len()).max();
    let mut name_width = cells(longest.unwrap_or(0)) + 1;
    let mut reset_width = RESET_WIDTH;
    let bar_width = |name: u16, reset: u16| {
        canvas
            .area
            .width
            .saturating_sub(name + WINDOW_WIDTH + PERCENT_WIDTH + reset)
    };
    if bar_width(name_width, reset_width) < MINIMUM_BAR {
        reset_width = 0;
    }
    if bar_width(name_width, reset_width) < MINIMUM_BAR {
        name_width = 7;
    }
    let bar_width = bar_width(name_width, reset_width);

    let (full, empty) = if theme.is_rich {
        ("▆", "▁")
    } else {
        ("█", "░")
    };

    let mut row = 0;
    for quota in state.quotas.iter().skip(canvas.scroll) {
        let name: String = quota
            .provider
            .chars()
            .take(usize::from(name_width) - 1)
            .collect();
        canvas.line(row, paint(name, theme.text));

        for window in &quota.windows {
            let standing = standing(window, canvas.now.timestamp());
            let color = match standing.time_left {
                _ if standing.left < LOW => theme.red,
                Some(time_left) if standing.left < time_left => theme.yellow,
                _ => theme.green,
            };
            let filled = portion(bar_width, standing.left);
            let mut line = Line::from(vec![
                paint(format!("{:<4}", window_name(window.seconds)), theme.muted),
                paint(full.repeat(filled.into()), color),
                paint(empty.repeat((bar_width - filled).into()), theme.faint),
                paint(format!("{:>4.0}%", standing.left), color),
            ]);
            if reset_width > 0
                && let Some(seconds) = standing.resets_in
            {
                line.push_span(paint(format!(" {:>7}", duration(seconds)), theme.faint));
            }
            canvas.line_at(name_width, row, line);

            if let Some(time_left) = standing.time_left {
                let marker = portion(bar_width, time_left).min(bar_width.saturating_sub(1));
                canvas.line_at(
                    name_width + WINDOW_WIDTH + marker,
                    row,
                    paint("│", theme.text),
                );
            }
            row += 1;
        }
        if let Some(problem) = &quota.problem {
            canvas.line_at(name_width, row, paint(problem.as_str(), theme.orange));
            row += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_passed_reset_refills_the_window() {
        let window = Window {
            seconds: 5 * HOUR,
            used: 80.0,
            resets_at: Some("2026-12-24T04:30:00Z".parse().unwrap()),
        };
        let before = standing(&window, "2026-12-24T02:00:00Z".parse().unwrap());
        assert!((before.left - 20.0).abs() < f64::EPSILON);
        assert!((before.time_left.unwrap() - 50.0).abs() < f64::EPSILON);
        let after = standing(&window, "2026-12-24T05:00:00Z".parse().unwrap());
        assert!((after.left - 100.0).abs() < f64::EPSILON);
        assert!(after.time_left.is_none());
    }
}
