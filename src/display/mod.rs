pub mod canvas;
pub mod keys;
pub mod layout;
pub mod mouse;
mod peers;
pub mod theme;

use std::{
    collections::HashMap,
    os::unix::net::UnixStream,
    sync::mpsc::{self, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Result, bail};
use jiff::{Timestamp, ZonedDateTime};
use ratatui::{
    buffer::Buffer,
    crossterm::event::{self, Event as TerminalEvent},
    layout::{Position, Rect},
    style::Stylize,
    text::Line,
};

use self::{
    canvas::{Canvas, cells, paint},
    keys::HELP,
    layout::{Height, Page, Slot, arrange, column_width},
    mouse::{Capture, Gesture, Target},
    peers::Peers,
    theme::Theme,
};
use crate::{
    config::{self, Config},
    constants::IDLE_AFTER_INPUT,
    panels::{PANELS, Panel, changelogs},
    protocol::{Action, Message},
    sources,
    state::{Feed, State, Update},
    utils::select,
    vitals,
};

const FOOTER_THRESHOLD: u16 = 12;

pub enum Event {
    Act(Action),
    Connected(usize, UnixStream),
    Disconnected(usize),
    Fetched(&'static str, Result<Update>),
    Message(usize, Message),
    Point(Gesture, Position),
    Resized,
}

struct App {
    state: State,
    panels: Vec<&'static Panel>,
    theme: Theme,
    rotate: Duration,
    peers: Peers,
    refresh_sources: Vec<Sender<()>>,

    page: usize,
    pages: Vec<Page>,
    focus: Option<&'static str>,
    scroll: HashMap<&'static str, usize>,
    is_zoomed: bool,
    is_paused: bool,
    is_helping: bool,
    last_input: Option<Instant>,
    page_shown: Instant,
    targets: Vec<(Rect, Target)>,
}

pub fn run(config: Config) -> Result<()> {
    let mut app = App::new(&config)?;
    let (events, received) = mpsc::channel();

    app.peers.is_viewer = peers::listen(&events)?;
    let sender = events.clone();
    app.refresh_sources = sources::watch(config, move |name, result| {
        sender.send(Event::Fetched(name, result)).is_ok()
    });
    let sender = events.clone();
    vitals::watch(move |vitals| {
        sender
            .send(Event::Message(peers::LOCAL, Message::Vitals(vitals)))
            .is_ok()
    });
    thread::spawn(move || read_terminal(&events));

    let mut terminal = ratatui::init();
    let capture = Capture::start();
    let result = loop {
        app.tick();
        if let Err(error) = terminal.draw(|frame| app.draw(frame.buffer_mut())) {
            break Err(error.into());
        }
        let first = match received.recv_timeout(app.until_next_frame()) {
            Ok(event) => event,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break Ok(()),
        };
        if std::iter::once(first)
            .chain(received.try_iter())
            .any(|event| !app.handle(event))
        {
            break Ok(());
        }
    };
    drop(capture);
    ratatui::restore();
    result
}

pub fn snapshot(
    config: Config,
    (width, height): (u16, u16),
    panel: Option<&str>,
    page: usize,
) -> Result<()> {
    let config = Config {
        panels: panel.map_or(config.panels, |panel| vec![panel.to_owned()]),
        ..config
    };
    let mut app = App::new(&config)?;
    app.theme.has_links = false;
    app.tick();
    app.page = page;
    app.is_zoomed = panel.is_some();
    let area = Rect::new(0, 0, width, height);
    let mut buffer = Buffer::empty(area);
    app.draw(&mut buffer);
    for row in area.rows() {
        let line: String = row
            .positions()
            .map(|position| buffer[position].symbol())
            .collect();
        println!("{}", line.trim_end());
    }
    Ok(())
}

fn read_terminal(events: &Sender<Event>) {
    while let Ok(event) = event::read() {
        let event = match event {
            TerminalEvent::Key(key) => keys::action(key).map(Event::Act),
            TerminalEvent::Mouse(mouse) => {
                mouse::gesture(mouse).map(|(gesture, position)| Event::Point(gesture, position))
            }
            TerminalEvent::Resize(..) => Some(Event::Resized),
            _ => None,
        };
        if event.is_some_and(|event| events.send(event).is_err()) {
            return;
        }
    }
}

impl App {
    fn new(config: &Config) -> Result<Self> {
        if config.rotate_seconds == 0 {
            bail!("rotate_seconds must be at least 1");
        }
        let mut state = State::load(&config::cache_path());
        let labels: Vec<_> = config.accounts.values().map(String::as_str).collect();
        state.keep_tags(Feed::Tweets, &labels);
        let changelogs = select(
            "changelog",
            &config.changelogs,
            changelogs::PANEL.sources,
            |name| name,
        )?;
        state.keep_tags(Feed::Changelogs, &changelogs);

        let mut panels = select(
            "panel",
            &config.panels,
            &PANELS.iter().collect::<Vec<_>>(),
            |panel| panel.name,
        )?;
        panels.retain(|panel| match panel.name {
            "services" => !config.services.is_empty(),
            "tweets" => !config.accounts.is_empty(),
            _ => true,
        });
        Ok(Self {
            state,
            panels,
            theme: Theme::detect(),
            rotate: Duration::from_secs(config.rotate_seconds),
            peers: Peers::default(),
            refresh_sources: Vec::new(),
            page: 0,
            pages: Vec::new(),
            focus: None,
            scroll: HashMap::new(),
            is_zoomed: false,
            is_paused: false,
            is_helping: false,
            last_input: None,
            page_shown: Instant::now(),
            targets: Vec::new(),
        })
    }

    fn until_next_frame(&self) -> Duration {
        let into_second = u64::try_from(Timestamp::now().subsec_millisecond()).unwrap_or(0);
        let tick = 1000 - into_second.min(999);
        let lyric = self.state.position().and_then(|position| {
            let (player, _) = self.state.player.as_ref()?;
            let next = self
                .state
                .lyrics
                .iter()
                .find(|lyric| lyric.milliseconds > position)?;
            let is_reachable = player.length == 0 || next.milliseconds <= player.length;
            (player.playing && is_reachable).then_some(next.milliseconds - position + 1)
        });
        Duration::from_millis(lyric.map_or(tick, |lyric| lyric.min(tick)))
    }

    fn is_idle(&self) -> bool {
        self.last_input
            .is_none_or(|input| input.elapsed() > IDLE_AFTER_INPUT)
    }

    fn tick(&mut self) {
        self.state.advance_pet(&ZonedDateTime::now());
        if self.page_shown.elapsed() >= self.rotate {
            if self.is_idle() && !self.is_paused && !self.is_zoomed {
                self.focus = None;
                self.turn_page(1);
            } else {
                self.page_shown = Instant::now();
            }
        }
    }

    fn turn_page(&mut self, step: isize) {
        let count = isize::try_from(self.pages.len().max(1)).unwrap_or(1);
        let page = isize::try_from(self.page).unwrap_or(0) + step;
        self.page = page.rem_euclid(count).unsigned_abs();
        self.page_shown = Instant::now();
    }

    fn handle(&mut self, event: Event) -> bool {
        match event {
            Event::Act(action) | Event::Message(_, Message::Act(action)) => {
                return self.act(action);
            }
            Event::Connected(peer, stream) => self.peers.add(peer, stream, &self.state),
            Event::Disconnected(peer) => {
                if self.peers.remove(peer) {
                    self.state.player = None;
                }
            }
            Event::Fetched(name, Ok(update)) => {
                self.state.failures.remove(name);
                self.state.apply(update);
                self.save();
            }
            Event::Fetched(name, Err(error)) => {
                self.state
                    .failures
                    .entry(name)
                    .or_insert_with(|| (Timestamp::now(), format!("{error:#}")));
            }
            Event::Message(peer, message) => {
                self.peers.relay(peer, &message);
                self.receive(message);
            }
            Event::Point(gesture, position) => self.point(gesture, position),
            Event::Resized => {}
        }
        true
    }

    fn receive(&mut self, message: Message) {
        match message {
            Message::Art(art) => self.state.art = art,
            Message::Lyrics(lyrics) => self.state.lyrics = lyrics,
            Message::Notifications(Ok(items)) => {
                self.state.failures.remove("notifications");
                self.state.apply(Update::Feed(Feed::Notifications, items));
                self.save();
            }
            Message::Notifications(Err(error)) => {
                self.state
                    .failures
                    .entry("notifications")
                    .or_insert_with(|| (Timestamp::now(), error));
            }
            Message::Player(player) => {
                self.state.player = player.map(|player| (player, Instant::now()));
            }
            Message::Quotas(quotas) => {
                self.state.update_quotas(quotas);
                self.save();
            }
            Message::Vitals(vitals) => self.state.record(vitals),
            Message::Act(_) | Message::Hello(_) => {}
        }
    }

    fn save(&mut self) {
        if self.peers.is_viewer {
            return;
        }
        match self.state.save(&config::cache_path()) {
            Ok(()) => {
                self.state.failures.remove("cache");
            }
            Err(error) => {
                self.state
                    .failures
                    .insert("cache", (Timestamp::now(), format!("{error:#}")));
            }
        }
    }

    fn point(&mut self, gesture: Gesture, position: Position) {
        self.last_input = Some(Instant::now());
        self.page_shown = Instant::now();
        if self.is_helping {
            self.is_helping = false;
            return;
        }
        let target = mouse::topmost(&self.targets, position, |target| {
            matches!(gesture, Gesture::Click) || matches!(target, Target::Panel(_))
        });
        match (gesture, target.cloned()) {
            (Gesture::Click, Some(Target::Beach(food))) => {
                self.state.pet.feed(Timestamp::now(), Some(food));
                self.save();
            }
            (Gesture::Click, Some(Target::Ferris)) => self.state.pet.cuddle(),
            (Gesture::Click, Some(Target::Link(url))) => mouse::open(&url),
            (Gesture::Scroll(step), Some(Target::Panel(name))) => {
                self.focus = Some(name);
                self.scroll_by(step);
            }
            _ => {}
        }
    }

    fn act(&mut self, action: Action) -> bool {
        self.last_input = Some(Instant::now());
        self.page_shown = Instant::now();
        match action {
            Action::Back => {
                if self.is_helping {
                    self.is_helping = false;
                } else if self.is_zoomed {
                    self.is_zoomed = false;
                } else {
                    self.focus = None;
                    self.scroll.clear();
                }
            }
            Action::Down => self.scroll_by(1),
            Action::Feed => {
                self.state.pet.feed(Timestamp::now(), None);
                self.save();
            }
            Action::FocusNext => self.move_focus(1),
            Action::FocusPrevious => self.move_focus(-1),
            Action::Help => self.is_helping = !self.is_helping,
            Action::PageNext | Action::PagePrevious => {
                self.focus = None;
                self.is_zoomed = false;
                self.turn_page(if action == Action::PageNext { 1 } else { -1 });
            }
            Action::Pet => self.state.pet.cuddle(),
            Action::Pause => self.is_paused = !self.is_paused,
            Action::Quit => return false,
            Action::Refresh => {
                for refresh in &self.refresh_sources {
                    refresh.send(()).ok();
                }
                self.peers.relay(peers::LOCAL, &Message::Act(action));
            }
            Action::Top => {
                if let Some(focus) = self.focus {
                    self.scroll.remove(focus);
                }
            }
            Action::Up => self.scroll_by(-1),
            Action::Zoom => {
                if self.focus.is_none() {
                    self.move_focus(1);
                }
                self.is_zoomed = !self.is_zoomed && self.focus.is_some();
            }
        }
        true
    }

    fn scroll_by(&mut self, step: isize) {
        if self.focus.is_none() {
            self.move_focus(1);
        }
        if let Some(focus) = self.focus {
            let offset = self.scroll.entry(focus).or_default();
            *offset = offset.saturating_add_signed(step);
        }
    }

    fn move_focus(&mut self, step: isize) {
        let panels = &self.panels;
        let order: Vec<(usize, &'static str)> = self
            .pages
            .iter()
            .enumerate()
            .flat_map(|(page, slots)| {
                slots
                    .iter()
                    .map(move |(panel, _)| (page, panels[*panel].name))
            })
            .collect();
        let count = isize::try_from(order.len()).unwrap_or(0);
        if count == 0 {
            return;
        }
        let current = self
            .focus
            .and_then(|focus| order.iter().position(|(_, name)| *name == focus));
        let next = current.map_or_else(
            || order.iter().position(|(page, _)| *page == self.page),
            |current| {
                let next = isize::try_from(current).unwrap_or(0) + step;
                Some(next.rem_euclid(count).unsigned_abs())
            },
        );
        if let Some((page, name)) = next.and_then(|next| order.get(next)) {
            self.page = *page;
            self.focus = Some(name);
        }
    }

    fn arrange(&self, area: Rect) -> Vec<Page> {
        let width = column_width(area);
        let slots: Vec<Slot> = self
            .panels
            .iter()
            .enumerate()
            .filter_map(|(index, panel)| {
                let height = (panel.height)(&self.state, width)?;
                let minimum = match height {
                    Height::Fixed(rows) => rows,
                    Height::Fill(_) | Height::UpTo(_) => panel.minimum,
                };
                Some(Slot {
                    panel: index,
                    minimum: minimum + Panel::FRAME,
                    height: match height {
                        Height::UpTo(rows) => Height::UpTo(rows + Panel::FRAME),
                        height => height,
                    },
                    placement: panel.placement,
                })
            })
            .collect();
        arrange(&slots, area)
    }

    fn draw(&mut self, buffer: &mut Buffer) {
        let mut area = buffer.area;
        if area.is_empty() {
            return;
        }
        let now = ZonedDateTime::now();
        let mut targets = Vec::new();
        let has_footer = area.height >= FOOTER_THRESHOLD;
        area.height -= u16::from(has_footer);

        self.pages = self.arrange(area);
        let focused = self.focus.and_then(|focus| {
            self.pages.iter().position(|page| {
                page.iter()
                    .any(|(panel, _)| self.panels[*panel].name == focus)
            })
        });
        if self.focus.is_some() && focused.is_none() {
            self.focus = None;
            self.is_zoomed = false;
        }
        self.page = focused
            .unwrap_or(self.page)
            .min(self.pages.len().saturating_sub(1));
        let Some(page) = self.pages.get(self.page).cloned() else {
            return;
        };
        let zoomed = page
            .iter()
            .find(|(panel, _)| self.focus.is_none() || Some(self.panels[*panel].name) == self.focus)
            .filter(|_| self.is_zoomed)
            .map(|(panel, _)| vec![(*panel, area)]);
        for (panel, area) in zoomed.unwrap_or(page) {
            self.draw_panel(buffer, &mut targets, area, self.panels[panel], &now);
        }
        if has_footer {
            self.draw_footer(buffer, &mut targets, &now);
        }
        if self.is_helping {
            self.draw_help(buffer, &mut targets, &now);
        }
        self.targets = targets;
    }

    fn draw_panel(
        &self,
        buffer: &mut Buffer,
        targets: &mut Vec<(Rect, Target)>,
        area: Rect,
        panel: &Panel,
        now: &ZonedDateTime,
    ) {
        let is_focused = self.focus == Some(panel.name);
        let mut canvas = Canvas {
            buffer,
            area,
            theme: &self.theme,
            now,
            scroll: self.scroll.get(panel.name).copied().unwrap_or(0),
            is_zoomed: self.is_zoomed,
            targets,
        };
        canvas.target(area, Target::Panel(panel.name));

        if area.height > panel.minimum {
            let color = if is_focused {
                self.theme.yellow
            } else {
                self.theme.accent
            };
            canvas.line(0, paint("─".repeat(area.width.into()), self.theme.faint));
            canvas.line(0, paint(format!("{} ", panel.name), color).bold());
            let failure = panel
                .sources
                .iter()
                .find_map(|source| Some((source, self.state.failures.get(source)?)));
            if let Some((source, (since, _))) = failure {
                let age = crate::utils::age(now, *since, false);
                canvas.line_right(
                    0,
                    paint(format!(" {source} failing {age}"), self.theme.orange),
                );
            }
            canvas.area.y += 1;
            canvas.area.height -= 1;
            if canvas.area.height > panel.minimum {
                canvas.area.height -= 1;
            }
        }
        (panel.draw)(&mut canvas, &self.state);
    }

    fn draw_footer(
        &self,
        buffer: &mut Buffer,
        targets: &mut Vec<(Rect, Target)>,
        now: &ZonedDateTime,
    ) {
        let theme = &self.theme;
        let row = buffer.area.height - 1;
        let mut canvas = Canvas {
            area: buffer.area,
            buffer,
            theme,
            now,
            scroll: 0,
            is_zoomed: false,
            targets,
        };

        let mut left = Line::default();
        if self.pages.len() > 1 {
            for page in 0..self.pages.len() {
                let color = if page == self.page {
                    theme.accent
                } else {
                    theme.faint
                };
                left.push_span(paint("■ ", color));
            }
        }
        if self.is_paused {
            left.push_span(paint("held ", theme.yellow));
        }
        if let Some((_, error)) = self.state.failures.get("cache") {
            left.push_span(paint(format!("cache: {error}"), theme.red));
        }
        canvas.line(row, left);

        let status = if self.peers.has_agent() {
            paint("agent ■", theme.green)
        } else {
            paint("no agent ■", theme.faint)
        };
        canvas.line_right(row, status);
    }

    fn draw_help(
        &self,
        buffer: &mut Buffer,
        targets: &mut Vec<(Rect, Target)>,
        now: &ZonedDateTime,
    ) {
        let width = 28.min(buffer.area.width);
        let height = cells(HELP.len() + 2).min(buffer.area.height);
        let area = Rect::new(
            (buffer.area.width - width) / 2,
            (buffer.area.height - height) / 2,
            width,
            height,
        );
        for position in area.positions() {
            buffer[position].reset();
        }
        let mut canvas = Canvas {
            buffer,
            area,
            theme: &self.theme,
            now,
            scroll: 0,
            is_zoomed: false,
            targets,
        };
        let rule = "─".repeat(width.into());
        canvas.line(0, paint(rule.clone(), self.theme.yellow));
        for (row, (key, meaning)) in (1..).zip(HELP) {
            canvas.line(
                row,
                Line::from(vec![
                    paint(format!(" {key:<7}"), self.theme.yellow),
                    paint(*meaning, self.theme.text),
                ]),
            );
        }
        canvas.line(height - 1, paint(rule, self.theme.yellow));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{Lyric, Player};

    fn app() -> App {
        App {
            state: State::default(),
            panels: PANELS.iter().collect(),
            theme: Theme::detect(),
            rotate: Duration::from_secs(20),
            peers: Peers::default(),
            refresh_sources: Vec::new(),
            page: 0,
            pages: Vec::new(),
            focus: None,
            scroll: HashMap::new(),
            is_zoomed: false,
            is_paused: false,
            is_helping: false,
            last_input: None,
            page_shown: Instant::now(),
            targets: Vec::new(),
        }
    }

    #[test]
    fn a_vanished_panel_gives_up_focus_and_zoom() {
        let mut app = app();
        let mut buffer = Buffer::empty(Rect::new(0, 0, 160, 45));
        app.state.player = Some((
            Player {
                title: "title".to_owned(),
                artist: "artist".to_owned(),
                album: String::new(),
                playing: true,
                position: 0,
                length: 0,
            },
            Instant::now(),
        ));
        app.focus = Some("playing");
        app.is_zoomed = true;
        app.draw(&mut buffer);
        assert!(app.is_zoomed);

        app.state.player = None;
        app.draw(&mut buffer);
        assert_eq!(app.focus, None);
        assert!(!app.is_zoomed);
    }

    #[test]
    fn a_lyric_past_the_end_does_not_hurry_the_next_frame() {
        let mut app = app();
        let player = Player {
            title: "title".to_owned(),
            artist: "artist".to_owned(),
            album: String::new(),
            playing: true,
            position: 10_000,
            length: 10_000,
        };
        app.state.player = Some((player, Instant::now()));
        let usual = app.until_next_frame();
        app.state.lyrics = vec![Lyric {
            milliseconds: 10_001,
            text: "late".to_owned(),
        }];
        assert!(app.until_next_frame() + Duration::from_millis(100) >= usual);
    }
}
