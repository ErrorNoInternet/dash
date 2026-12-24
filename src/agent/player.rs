use std::{
    ffi::OsString,
    fs,
    io::Read,
    os::unix::ffi::OsStringExt,
    path::PathBuf,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use anyhow::Result;
use image::imageops::FilterType;
use serde::Deserialize;

use crate::{
    agent::processes::Processes,
    constants::{ART_SIZE, RECONNECT_DELAY},
    protocol::{Art, Lyric, Message, Player},
    utils::{clean, http_client},
};

const FORMAT: &str = "{{status}}\u{1f}{{position}}\u{1f}{{mpris:length}}\u{1f}{{title}}\u{1f}\
                      {{artist}}\u{1f}{{album}}\u{1f}{{mpris:artUrl}}";
const ANY_PLAYER: &str = "%any";
const MAXIMUM_DRIFT: u64 = 400;
const MAXIMUM_ART_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone)]
struct Track {
    player: Player,
    art: String,
}

impl Track {
    fn is_same(&self, other: &Self) -> bool {
        self.player.title == other.player.title && self.player.artist == other.player.artist
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LyricsRecord {
    synced_lyrics: Option<String>,
}

fn milliseconds(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(0)
}

pub fn watch(
    players: &[String],
    processes: &Processes,
    report: impl Fn(Message) -> bool + Send + 'static,
) {
    let players = players
        .iter()
        .map(String::as_str)
        .chain([ANY_PLAYER])
        .collect::<Vec<_>>()
        .join(",");
    let processes = processes.clone();
    thread::spawn(move || {
        loop {
            let result = follow(&players, &processes, &report);
            if processes.is_stopped() {
                return;
            }
            if let Err(error) = result {
                eprintln!("failed to follow players: {error:#}");
            }
            report(Message::Player(None));
            thread::sleep(RECONNECT_DELAY);
        }
    });
}

fn parse(line: &str) -> Option<Track> {
    let fields: Vec<_> = line.trim_end_matches('\n').split('\u{1f}').collect();
    let &[status, position, length, title, artist, album, art] = fields.as_slice() else {
        return None;
    };
    let time = |field: &str| field.parse::<u64>().unwrap_or(0) / 1000;
    let player = Player {
        title: clean(title),
        artist: clean(artist),
        album: clean(album),
        playing: status == "Playing",
        position: time(position),
        length: time(length),
    };
    (status != "Stopped" && !player.title.is_empty() && !player.artist.is_empty()).then(|| Track {
        player,
        art: art.to_owned(),
    })
}

fn has_changed(sent: &(Track, Instant), track: &Track) -> bool {
    let (previous, at) = sent;
    let expected = if previous.player.playing {
        previous.player.position + milliseconds(at.elapsed())
    } else {
        previous.player.position
    };
    !previous.is_same(track)
        || previous.player.playing != track.player.playing
        || previous.player.length != track.player.length
        || expected.abs_diff(track.player.position) > MAXIMUM_DRIFT
}

fn follow(players: &str, processes: &Processes, report: &impl Fn(Message) -> bool) -> Result<()> {
    let client = http_client();
    let mut sent: Option<(Track, Instant)> = None;
    let mut command = Command::new("playerctl");
    command.args([
        "--player", players, "--follow", "metadata", "--format", FORMAT,
    ]);

    processes.follow(&mut command, |line| {
        let Some(track) = parse(line) else {
            return sent.take().is_none() || report(Message::Player(None));
        };
        if sent.as_ref().is_some_and(|sent| !has_changed(sent, &track)) {
            return true;
        }

        let is_new = sent
            .as_ref()
            .is_none_or(|(previous, _)| !previous.is_same(&track));
        let received = Instant::now();
        if is_new {
            report(Message::Lyrics(Vec::new()));
            report(Message::Art(None));
        }
        if !report(Message::Player(Some(track.player.clone()))) {
            return false;
        }
        if is_new {
            let lyrics = lyrics(&client, &track.player)
                .inspect_err(|error| eprintln!("no lyrics: {error:#}"))
                .unwrap_or_default();
            report(Message::Lyrics(lyrics));
            let art = art(&client, &track.art)
                .inspect_err(|error| eprintln!("no album art: {error:#}"))
                .ok();
            report(Message::Art(art));
        }
        sent = Some((track, received));
        true
    })
}

fn lyrics(client: &ureq::Agent, player: &Player) -> Result<Vec<Lyric>> {
    let record: LyricsRecord = client
        .get("https://lrclib.net/api/get")
        .query("track_name", &player.title)
        .query("artist_name", &player.artist)
        .query("album_name", &player.album)
        .query("duration", (player.length / 1000).to_string())
        .call()
        .or_else(|_| {
            client
                .get("https://lrclib.net/api/get")
                .query("track_name", &player.title)
                .query("artist_name", &player.artist)
                .call()
        })?
        .body_mut()
        .read_json()?;
    Ok(parse_lyrics(&record.synced_lyrics.unwrap_or_default()))
}

fn parse_lyrics(text: &str) -> Vec<Lyric> {
    let mut lyrics: Vec<Lyric> = text
        .lines()
        .flat_map(|line| {
            let mut rest = line;
            let mut times = Vec::new();
            while let Some((tag, after)) =
                rest.strip_prefix('[').and_then(|tail| tail.split_once(']'))
            {
                let Some(milliseconds) = timestamp(tag) else {
                    break;
                };
                times.push(milliseconds);
                rest = after;
            }
            let line_text = clean(rest);
            times.into_iter().map(move |milliseconds| Lyric {
                milliseconds,
                text: line_text.clone(),
            })
        })
        .collect();
    lyrics.sort_by_key(|lyric| lyric.milliseconds);
    lyrics
}

fn timestamp(time: &str) -> Option<u64> {
    let (minutes, seconds) = time.split_once(':')?;
    let seconds = Duration::try_from_secs_f64(seconds.parse().ok()?).ok()?;
    Some(minutes.parse::<u64>().ok()? * 60_000 + milliseconds(seconds))
}

fn file_path(path: &str) -> PathBuf {
    let mut parts = path.split('%');
    let mut bytes = parts.next().unwrap_or_default().as_bytes().to_vec();
    for part in parts {
        if let Some(byte) = part
            .get(..2)
            .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        {
            bytes.push(byte);
            bytes.extend_from_slice(&part.as_bytes()[2..]);
        } else {
            bytes.push(b'%');
            bytes.extend_from_slice(part.as_bytes());
        }
    }
    PathBuf::from(OsString::from_vec(bytes))
}

fn art(client: &ureq::Agent, url: &str) -> Result<Art> {
    let bytes = if let Some(path) = url.strip_prefix("file://") {
        let mut bytes = Vec::new();
        fs::File::open(file_path(path))?
            .take(MAXIMUM_ART_BYTES)
            .read_to_end(&mut bytes)?;
        bytes
    } else {
        client.get(url).call()?.body_mut().read_to_vec()?
    };
    let image = image::load_from_memory(&bytes)?
        .resize_to_fill(ART_SIZE, ART_SIZE, FilterType::Triangle)
        .into_rgb8();
    Ok(Art {
        size: usize::try_from(ART_SIZE)?,
        pixels: image.pixels().map(|pixel| pixel.0).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synced_lyrics() {
        let lyrics = parse_lyrics("[ar:someone]\n[00:12.50] hello\n[01:02.03]\n");
        let summary: Vec<_> = lyrics
            .iter()
            .map(|lyric| (lyric.milliseconds, lyric.text.as_str()))
            .collect();
        assert_eq!(summary, [(12_500, "hello"), (62_030, "")]);
    }

    #[test]
    fn repeated_lines_are_sorted_under_each_time() {
        let lyrics = parse_lyrics("[00:12.50][01:30.00] chorus\n[00:20.00] next\n");
        let summary: Vec<_> = lyrics
            .iter()
            .map(|lyric| (lyric.milliseconds, lyric.text.as_str()))
            .collect();
        assert_eq!(
            summary,
            [(12_500, "chorus"), (20_000, "next"), (90_000, "chorus")]
        );
    }

    #[test]
    fn file_urls_are_percent_decoded() {
        assert_eq!(
            file_path("/home/a/Some%20Album/Caf%C3%A9.jpg"),
            PathBuf::from("/home/a/Some Album/Café.jpg")
        );
    }

    #[test]
    fn ignores_players_without_an_artist() {
        let line = ["Playing", "5000000", "25000000", "Home / X", "", "", ""].join("\u{1f}");
        assert!(parse(&line).is_none());
    }
}
