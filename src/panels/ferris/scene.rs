use ratatui::style::{Color, Style};

use crate::display::canvas::Canvas;

pub struct Scene {
    pub width: i32,
    pub height: i32,
    cells: Vec<Option<(char, Color)>>,
    pixels: Vec<Option<Color>>,
}

impl Scene {
    pub fn new(width: u16, height: u16) -> Self {
        let area = usize::from(width) * usize::from(height);
        Self {
            width: width.into(),
            height: height.into(),
            cells: vec![None; area],
            pixels: vec![None; area * 2],
        }
    }

    pub fn set(&mut self, x: i32, y: i32, character: char, color: Color) {
        if (0..self.width).contains(&x)
            && (0..self.height).contains(&y)
            && let Ok(index) = usize::try_from(y * self.width + x)
        {
            self.cells[index] = Some((character, color));
        }
    }

    pub fn write(&mut self, left: i32, y: i32, text: &str, color: Color) {
        for (x, character) in (left..).zip(text.chars()) {
            if character != ' ' {
                self.set(x, y, character, color);
            }
        }
    }

    pub fn stamp(&mut self, left: i32, top: i32, rows: &[&str], color: Color) {
        for (y, row) in (top..).zip(rows) {
            let end = row.trim_end();
            let indent = end
                .chars()
                .take_while(|character| *character == ' ')
                .count();
            for (x, character) in (left..).zip(end.chars()).skip(indent) {
                self.set(x, y, character, color);
            }
        }
    }

    pub fn paint(
        &mut self,
        left: i32,
        top: i32,
        rows: &[&str],
        color: impl Fn(char) -> Option<Color>,
    ) {
        for (y, row) in (top..).zip(rows) {
            for (x, code) in (left..).zip(row.chars()) {
                if (0..self.width).contains(&x)
                    && (0..self.height * 2).contains(&y)
                    && let Some(color) = color(code)
                    && let Ok(index) = usize::try_from(y * self.width + x)
                {
                    self.pixels[index] = Some(color);
                }
            }
        }
    }

    pub fn show(&self, canvas: &mut Canvas) {
        let width = usize::from(canvas.area.width).max(1);
        for (index, cell) in self.cells.iter().enumerate() {
            let (row, column) = (index / width, index % width);
            let upper = self.pixels[row * 2 * width + column];
            let lower = self.pixels[(row * 2 + 1) * width + column];
            let (character, style) = match (upper, lower) {
                (Some(upper), Some(lower)) if upper == lower => ('█', Style::new().fg(upper)),
                (Some(upper), Some(lower)) => ('▀', Style::new().fg(upper).bg(lower)),
                (Some(upper), None) => ('▀', Style::new().fg(upper)),
                (None, Some(lower)) => ('▄', Style::new().fg(lower)),
                (None, None) => match cell {
                    Some((character, color)) => (*character, Style::new().fg(*color)),
                    None => continue,
                },
            };
            if let (Ok(column), Ok(row)) = (u16::try_from(column), u16::try_from(row)) {
                canvas.put(column, row, character, style);
            }
        }
    }
}
