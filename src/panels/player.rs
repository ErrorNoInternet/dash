use std::cmp::Ordering;

use ratatui::{
    layout::Rect,
    style::{Color, Stylize},
    text::Line,
};

use crate::{
    display::{
        canvas::{Canvas, cells, paint, wrap},
        layout::{Height, Placement},
    },
    panels::Panel,
    protocol::Art,
    state::State,
};

pub const PANEL: Panel = Panel {
    name: "playing",
    sources: &[],
    minimum: 7,
    placement: Placement::Corner,
    height: |state, _| {
        state.player.as_ref()?;
        Some(if state.lyrics.is_empty() {
            Height::Fixed(ART_ROWS)
        } else {
            Height::Fill(3)
        })
    },
    draw,
};

const ART_ROWS: u16 = 7;
const LARGE_ART_ROWS: u16 = 14;
const COMPACT: u16 = 12;
const TEXT_WIDTH: u16 = 16;

fn time(milliseconds: u64) -> String {
    let seconds = milliseconds / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn draw(canvas: &mut Canvas, state: &State) {
    let Some((player, _)) = &state.player else {
        return;
    };
    let has_lyrics = !state.lyrics.is_empty();
    let art_rows = if canvas.area.height >= LARGE_ART_ROWS * 2 {
        LARGE_ART_ROWS
    } else {
        ART_ROWS
    };
    let art = state.art.as_ref().filter(|_| {
        canvas.theme.is_rich
            && (canvas.area.height >= COMPACT || !has_lyrics)
            && canvas.area.height >= ART_ROWS
            && canvas.area.width >= art_rows * 2 + TEXT_WIDTH
    });

    let mut heading = canvas.area;
    if let Some(art) = art {
        let (width, gap) = (art_rows * 2, 2);
        let area = Rect::new(heading.x, heading.y, width, art_rows);
        draw_art(&mut canvas.within(area), art);
        heading.x += width + gap;
        heading.width -= width + gap;
        heading.height = art_rows;
    } else {
        heading.height = heading.height.min(3);
    }
    draw_track(&mut canvas.within(heading), state, art.is_some());

    let used = heading.height + 1;
    if has_lyrics && canvas.area.height > used {
        let mut area = canvas.area;
        area.y += used;
        area.height -= used;
        draw_lyrics(&mut canvas.within(area), state);
    } else if player.playing && !has_lyrics && canvas.area.height > used + 1 {
        canvas.line(used, paint("no synced lyrics", canvas.theme.faint));
    }
}

fn draw_art(canvas: &mut Canvas, art: &Art) {
    let (width, height) = (canvas.area.width, canvas.area.height * 2);
    let average = |column: u16, half_row: u16| {
        let span = |index: u16, count: u16| {
            let start = usize::from(index) * art.size / usize::from(count);
            let end = (usize::from(index) + 1) * art.size / usize::from(count);
            start..end.max(start + 1)
        };
        let mut sum = [0_u32; 3];
        let mut count = 0_u32;
        for y in span(half_row, height) {
            for x in span(column, width) {
                if let Some(pixel) = art.pixels.get(y * art.size + x) {
                    for (sum, channel) in sum.iter_mut().zip(pixel) {
                        *sum += u32::from(*channel);
                    }
                    count += 1;
                }
            }
        }
        let [red, green, blue] = sum.map(|sum| u8::try_from(sum / count.max(1)).unwrap_or(u8::MAX));
        Color::Rgb(red, green, blue)
    };
    for row in 0..canvas.area.height {
        for column in 0..width {
            let (top, bottom) = (average(column, row * 2), average(column, row * 2 + 1));
            canvas.block(column, row, top, bottom);
        }
    }
}

fn draw_track(canvas: &mut Canvas, state: &State, is_tall: bool) {
    let theme = canvas.theme;
    let Some((player, _)) = &state.player else {
        return;
    };
    let width = canvas.area.width;
    let mut row = 0;
    let (title_lines, artist_lines) = if is_tall { (2, 1) } else { (1, 1) };
    for line in wrap(&player.title, width, title_lines) {
        canvas.line(row, paint(line, theme.text).bold());
        row += 1;
    }
    for line in wrap(&player.artist, width, artist_lines) {
        canvas.line(row, paint(line, theme.blue));
        row += 1;
    }
    if is_tall {
        for line in wrap(&player.album, width, 1) {
            canvas.line(row, paint(line, theme.muted));
        }
        row = canvas.area.height - 1;
    }

    let position = state.position().unwrap_or(0);
    let state = if player.playing { "" } else { "paused " };
    let left = format!("{state}{} ", time(position));
    let right = format!(" {}", time(player.length));
    let bar = usize::from(width).saturating_sub(left.len() + right.len());
    let filled = usize::try_from(position)
        .unwrap_or(0)
        .saturating_mul(bar)
        .checked_div(usize::try_from(player.length).unwrap_or(0))
        .unwrap_or(0)
        .min(bar);
    canvas.line(
        row,
        Line::from(vec![
            paint(left, theme.muted),
            paint("─".repeat(filled), theme.accent),
            paint("─".repeat(bar - filled), theme.faint),
            paint(right, theme.muted),
        ]),
    );
}

fn draw_lyrics(canvas: &mut Canvas, state: &State) {
    let theme = canvas.theme;
    let position = state.position().unwrap_or(0);
    let current = state
        .lyrics
        .iter()
        .rposition(|lyric| lyric.milliseconds <= position);

    let lines: Vec<(Option<usize>, String)> = state
        .lyrics
        .iter()
        .enumerate()
        .flat_map(|(index, lyric)| {
            let text = if lyric.text.is_empty() {
                "~"
            } else {
                &lyric.text
            };
            wrap(text, canvas.area.width, 3)
                .into_iter()
                .map(move |line| (Some(index), line))
        })
        .collect();
    let height = usize::from(canvas.area.height);
    let focus = lines
        .iter()
        .position(|(index, _)| *index == current)
        .unwrap_or(0);
    let first = focus
        .saturating_sub(height / 3)
        .min(lines.len().saturating_sub(height));

    for (row, (index, line)) in lines.iter().enumerate().skip(first).take(height) {
        let span = match index.cmp(&current) {
            Ordering::Less => paint(line.as_str(), theme.faint),
            Ordering::Equal => paint(line.as_str(), theme.yellow).bold(),
            Ordering::Greater => paint(line.as_str(), theme.muted),
        };
        canvas.line(cells(row - first), span);
    }
}
