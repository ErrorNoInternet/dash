use std::time::Duration;

use ratatui::text::Line;

use crate::{
    display::{
        canvas::{Canvas, cells, paint},
        layout::{Height, Placement},
        theme::Theme,
    },
    panels::Panel,
    state::{Machine, State},
    utils::duration,
};

pub const PANEL: Panel = Panel {
    name: "machines",
    sources: &[],
    minimum: 2,
    placement: Placement::Normal,
    height: |state, _| Some(Height::Fixed(cells(state.machines.len() * 2).max(2))),
    draw,
};

const MISSED_REPORTS: u64 = 4;
const BARS: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
const CONSOLE_BARS: [&str; 8] = ["▄", "▄", "▄", "▄", "█", "█", "█", "█"];

const fn level(theme: &Theme, percent: u8) -> ratatui::style::Color {
    match percent {
        0..60 => theme.green,
        60..85 => theme.yellow,
        _ => theme.red,
    }
}

fn summary<'a>(machine: &Machine, theme: &Theme) -> Line<'a> {
    let vitals = &machine.vitals;
    let mut line = Line::from(vec![
        paint("cpu ", theme.faint),
        paint(format!("{}% ", vitals.cpu), level(theme, vitals.cpu)),
        paint("mem ", theme.faint),
        paint(format!("{}%", vitals.memory), level(theme, vitals.memory)),
    ]);
    if let Some(disk) = vitals.disk {
        line.push_span(paint(" disk ", theme.faint));
        line.push_span(paint(format!("{disk}%"), level(theme, disk)));
    }
    line
}

fn draw(canvas: &mut Canvas, state: &State) {
    let theme = canvas.theme;
    let bars = if theme.is_rich { BARS } else { CONSOLE_BARS };

    for (row, machine) in (0..).step_by(2).zip(state.machines.values()) {
        let silence = machine.seen.elapsed();
        canvas.line(
            row,
            Line::from(vec![
                paint(machine.vitals.host.clone(), theme.text),
                paint(
                    format!(" up {}", duration(machine.vitals.uptime)),
                    theme.faint,
                ),
            ]),
        );
        if silence > Duration::from_secs(machine.vitals.interval.saturating_mul(MISSED_REPORTS)) {
            let seconds = i64::try_from(silence.as_secs()).unwrap_or(i64::MAX);
            let age = duration(seconds);
            canvas.line_right(row, paint(format!(" silent for {age}"), theme.faint));
            continue;
        }
        canvas.line_right(row, summary(machine, theme));

        let columns = (0..canvas.area.width).rev();
        for (column, cpu) in columns.zip(&machine.cpu) {
            let bar = bars[usize::from(*cpu).min(99) * bars.len() / 100];
            canvas.line_at(column, row + 1, paint(bar, level(theme, *cpu)));
        }
    }
}
