use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::protocol::Action;

pub const HELP: &[(&str, &str)] = &[
    ("tab", "focus next panel"),
    ("j k", "scroll"),
    ("g", "scroll to top"),
    ("z", "zoom panel"),
    ("h l", "change page"),
    ("space", "hold page"),
    ("f", "feed ferris"),
    ("p", "pet ferris"),
    ("r", "refresh"),
    ("esc", "back"),
    ("?", "help"),
    ("q", "quit"),
];

pub fn action(key: KeyEvent) -> Option<Action> {
    if key.kind == KeyEventKind::Release {
        return None;
    }
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return (key.code == KeyCode::Char('c')).then_some(Action::Quit);
    }
    match key.code {
        KeyCode::BackTab => Some(Action::FocusPrevious),
        KeyCode::Char(' ') => Some(Action::Pause),
        KeyCode::Char('?') => Some(Action::Help),
        KeyCode::Char('f') => Some(Action::Feed),
        KeyCode::Char('g') | KeyCode::Home => Some(Action::Top),
        KeyCode::Char('h') | KeyCode::Left | KeyCode::PageUp => Some(Action::PagePrevious),
        KeyCode::Char('j') | KeyCode::Down => Some(Action::Down),
        KeyCode::Char('k') | KeyCode::Up => Some(Action::Up),
        KeyCode::Char('l') | KeyCode::Right | KeyCode::PageDown => Some(Action::PageNext),
        KeyCode::Char('p') => Some(Action::Pet),
        KeyCode::Char('q') => Some(Action::Quit),
        KeyCode::Char('r') => Some(Action::Refresh),
        KeyCode::Char('z') | KeyCode::Enter => Some(Action::Zoom),
        KeyCode::Esc => Some(Action::Back),
        KeyCode::Tab => Some(Action::FocusNext),
        _ => None,
    }
}
