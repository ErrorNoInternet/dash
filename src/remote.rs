use std::{
    io::{Write, stdout},
    process, thread,
};

use anyhow::Result;
use ratatui::crossterm::{
    event::{self, Event},
    terminal::{disable_raw_mode, enable_raw_mode},
};

use crate::{
    display::keys::{self, HELP},
    link::{Link, read_messages},
    protocol::{Action, Message},
};

pub fn send(host: Option<&str>, action: Action) -> Result<()> {
    let mut link = Link::open(host)?;
    link.send(&Message::Act(action))?;
    link.finish()
}

pub fn run(host: Option<&str>) -> Result<()> {
    let mut link = Link::open(host)?;
    println!("controlling {}", host.unwrap_or("this machine"));
    for (key, meaning) in HELP {
        println!("  {key:<7}{meaning}");
    }
    stdout().flush()?;

    enable_raw_mode()?;
    if let Some(reader) = link.take_reader() {
        thread::spawn(move || {
            read_messages(reader).for_each(drop);
            disable_raw_mode().ok();
            eprintln!("dashboard closed the connection");
            process::exit(1);
        });
    }
    let result = forward(&mut link);
    disable_raw_mode()?;
    result
}

fn forward(link: &mut Link) -> Result<()> {
    loop {
        let Event::Key(key) = event::read()? else {
            continue;
        };
        match keys::action(key) {
            Some(Action::Quit) => return Ok(()),
            Some(action) => link.send(&Message::Act(action))?,
            None => {}
        }
    }
}
