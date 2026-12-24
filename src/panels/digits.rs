use ratatui::style::Color;

use crate::display::canvas::{Canvas, cells};

const ROWS: usize = 5;

const fn glyph(character: char) -> (usize, [u8; ROWS]) {
    match character {
        '0' => (3, [0b111, 0b101, 0b101, 0b101, 0b111]),
        '1' => (3, [0b010, 0b110, 0b010, 0b010, 0b111]),
        '2' => (3, [0b111, 0b001, 0b111, 0b100, 0b111]),
        '3' => (3, [0b111, 0b001, 0b111, 0b001, 0b111]),
        '4' => (3, [0b101, 0b101, 0b111, 0b001, 0b001]),
        '5' => (3, [0b111, 0b100, 0b111, 0b001, 0b111]),
        '6' => (3, [0b111, 0b100, 0b111, 0b101, 0b111]),
        '7' => (3, [0b111, 0b001, 0b001, 0b001, 0b001]),
        '8' => (3, [0b111, 0b101, 0b111, 0b101, 0b111]),
        '9' => (3, [0b111, 0b101, 0b111, 0b001, 0b111]),
        ':' => (1, [0b0, 0b1, 0b0, 0b1, 0b0]),
        _ => (1, [0; ROWS]),
    }
}

fn is_set(text: &str, column: usize, row: usize) -> bool {
    let mut start = 0;
    for character in text.chars() {
        let (width, rows) = glyph(character);
        if (start..start + width).contains(&column) {
            return row < ROWS && rows[row] >> (width - 1 - (column - start)) & 1 == 1;
        }
        start += width + 1;
    }
    false
}

fn width(text: &str) -> usize {
    text.chars()
        .map(|character| glyph(character).0 + 1)
        .sum::<usize>()
        .saturating_sub(1)
}

pub fn scale(text: &str, columns: u16, rows: u16) -> usize {
    (usize::from(columns) / width(text)).min(usize::from(rows) * 2 / ROWS)
}

pub fn height(scale: usize) -> u16 {
    cells((ROWS * scale).div_ceil(2))
}

pub fn draw(canvas: &mut Canvas, text: &str, scale: usize, color: Color) {
    let pixel = |column: usize, half_row: usize| {
        if is_set(text, column / scale, half_row / scale) {
            color
        } else {
            Color::Reset
        }
    };
    for row in 0..usize::from(height(scale)) {
        for column in 0..width(text) * scale {
            let (top, bottom) = (pixel(column, row * 2), pixel(column, row * 2 + 1));
            canvas.block(cells(column), cells(row), top, bottom);
        }
    }
}
