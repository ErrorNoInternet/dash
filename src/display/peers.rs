use std::{
    collections::HashMap,
    fs,
    io::BufReader,
    net::Shutdown,
    os::unix::net::{UnixListener, UnixStream},
    path::Path,
    sync::mpsc::Sender,
    thread,
    time::Duration,
};

use anyhow::{Context, Result};

use crate::{
    constants::RECONNECT_DELAY,
    display::Event,
    link::{read_messages, socket_path, write_message},
    protocol::{Message, Player},
    state::State,
    vitals::hostname,
};

pub const LOCAL: usize = 0;
const WRITE_TIMEOUT: Duration = Duration::from_millis(200);

#[derive(Default)]
pub struct Peers {
    streams: HashMap<usize, UnixStream>,
    agent: Option<usize>,
    pub is_viewer: bool,
}

impl Peers {
    pub fn add(&mut self, peer: usize, mut stream: UnixStream, state: &State) {
        let messages = [
            Some(Message::Hello(hostname())),
            (!state.quotas.is_empty()).then(|| Message::Quotas(state.quotas.clone())),
            state.player.as_ref().map(|(player, _)| {
                Message::Player(Some(Player {
                    position: state.position().unwrap_or(player.position),
                    ..player.clone()
                }))
            }),
            (!state.lyrics.is_empty()).then(|| Message::Lyrics(state.lyrics.clone())),
            state.art.clone().map(|art| Message::Art(Some(art))),
        ];
        let is_greeted = stream.set_write_timeout(Some(WRITE_TIMEOUT)).is_ok()
            && messages
                .iter()
                .flatten()
                .all(|message| write_message(&mut stream, message).is_ok());
        if is_greeted {
            self.streams.insert(peer, stream);
        } else {
            hang_up(&stream);
        }
    }

    pub fn remove(&mut self, peer: usize) -> bool {
        self.streams.remove(&peer);
        self.agent.take_if(|agent| *agent == peer).is_some()
    }

    pub fn relay(&mut self, from: usize, message: &Message) {
        if from != LOCAL && matches!(message, Message::Quotas(_) | Message::Vitals(_)) {
            self.agent = Some(from);
        }
        self.streams.retain(|peer, stream| {
            let is_kept = *peer == from || write_message(stream, message).is_ok();
            if !is_kept {
                hang_up(stream);
            }
            is_kept
        });
    }

    pub const fn has_agent(&self) -> bool {
        self.agent.is_some()
    }
}

pub fn listen(events: &Sender<Event>) -> Result<bool> {
    let path = socket_path()?;
    if let Ok(stream) = UnixStream::connect(&path) {
        let events = events.clone();
        thread::spawn(move || follow(&path, stream, &events));
        return Ok(true);
    }

    if path.exists() {
        fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)
        .with_context(|| format!("failed to listen on {}", path.display()))?;
    let events = events.clone();
    thread::spawn(move || {
        for (peer, stream) in (LOCAL + 1..).zip(listener.incoming().flatten()) {
            let Ok(writer) = stream.try_clone() else {
                continue;
            };
            if events.send(Event::Connected(peer, writer)).is_err() {
                return;
            }
            let events = events.clone();
            thread::spawn(move || receive(peer, stream, &events));
        }
    });
    Ok(false)
}

fn hang_up(stream: &UnixStream) {
    stream.shutdown(Shutdown::Both).ok();
}

fn follow(path: &Path, mut stream: UnixStream, events: &Sender<Event>) {
    loop {
        receive(1, stream, events);
        stream = loop {
            thread::sleep(RECONNECT_DELAY);
            if let Ok(next) = UnixStream::connect(path) {
                break next;
            }
        };
    }
}

fn receive(peer: usize, stream: UnixStream, events: &Sender<Event>) {
    for message in read_messages(BufReader::new(stream)) {
        if events.send(Event::Message(peer, message)).is_err() {
            return;
        }
    }
    events.send(Event::Disconnected(peer)).ok();
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;
    use crate::protocol::Vitals;

    #[test]
    fn a_peer_that_stops_reading_is_hung_up() {
        let (ours, _theirs) = UnixStream::pair().unwrap();
        let mut reader = ours.try_clone().unwrap();
        reader
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut peers = Peers::default();
        peers.add(1, ours, &State::default());
        let vitals = Message::Vitals(Vitals {
            host: "host".to_owned(),
            cpu: 0,
            memory: 0,
            disk: None,
            temperature: None,
            uptime: 0,
            interval: 5,
        });
        for _ in 0..1_000_000 {
            if peers.streams.is_empty() {
                break;
            }
            peers.relay(LOCAL, &vitals);
        }
        assert!(peers.streams.is_empty());
        assert_eq!(reader.read(&mut [0; 1]).unwrap(), 0);
    }
}
