use std::{
    env,
    io::{Write, stdout},
    panic,
    process::{Command, Stdio},
    thread,
};

use ratatui::{
    crossterm::event::{MouseButton, MouseEvent, MouseEventKind},
    layout::{Position, Rect},
};

const CAPTURE: &[u8] = b"\x1b[?1000h\x1b[?1006h";
const RELEASE: &[u8] = b"\x1b[?1006l\x1b[?1000l";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Beach(i32),
    Ferris,
    Link(String),
    Panel(&'static str),
}

#[derive(Clone, Copy)]
pub enum Gesture {
    Click,
    Scroll(isize),
}

pub const fn gesture(event: MouseEvent) -> Option<(Gesture, Position)> {
    let gesture = match event.kind {
        MouseEventKind::Down(MouseButton::Left) => Gesture::Click,
        MouseEventKind::ScrollDown => Gesture::Scroll(1),
        MouseEventKind::ScrollUp => Gesture::Scroll(-1),
        _ => return None,
    };
    Some((gesture, Position::new(event.column, event.row)))
}

pub fn topmost(
    targets: &[(Rect, Target)],
    position: Position,
    accepts: impl Fn(&Target) -> bool,
) -> Option<&Target> {
    targets
        .iter()
        .rev()
        .find(|(area, target)| area.contains(position) && accepts(target))
        .map(|(_, target)| target)
}

pub struct Capture {
    is_active: bool,
}

impl Capture {
    pub fn start() -> Self {
        let is_active = ["WAYLAND_DISPLAY", "DISPLAY"]
            .iter()
            .any(|name| env::var_os(name).is_some_and(|value| !value.is_empty()));
        if is_active {
            write(CAPTURE);
            let hook = panic::take_hook();
            panic::set_hook(Box::new(move |info| {
                write(RELEASE);
                hook(info);
            }));
        }
        Self { is_active }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if self.is_active {
            write(RELEASE);
        }
    }
}

fn write(sequence: &[u8]) {
    let mut terminal = stdout();
    terminal
        .write_all(sequence)
        .and_then(|()| terminal.flush())
        .ok();
}

pub fn open(url: &str) {
    let browser = Command::new("xdg-open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut browser) = browser {
        thread::spawn(move || browser.wait());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_drawn_target_wins() {
        let targets = [
            (Rect::new(0, 0, 10, 5), Target::Panel("ferris")),
            (Rect::new(2, 1, 3, 2), Target::Ferris),
        ];
        let at = |column, row| topmost(&targets, Position::new(column, row), |_| true);
        assert_eq!(at(3, 2), Some(&Target::Ferris));
        assert_eq!(at(0, 0), Some(&Target::Panel("ferris")));
        assert_eq!(at(10, 0), None);
    }
}
