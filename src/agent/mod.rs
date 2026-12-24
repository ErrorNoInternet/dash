mod machines;
mod notifications;
mod player;
mod processes;
mod quotas;

use std::{convert::Infallible, sync::mpsc, thread, time::Instant};

use anyhow::{Result, bail};

use crate::{
    agent::{processes::Processes, quotas::Provider},
    config::Config,
    constants::RECONNECT_DELAY,
    link::{Link, read_messages},
    protocol::{Action, Message, Quota},
    vitals,
};

enum Event {
    Closed,
    Message(Message),
    Refresh,
}

struct Agent {
    config: Config,
    providers: Vec<Provider>,
    quotas: Option<(Vec<Quota>, Instant)>,
}

pub fn run(config: Config, host: Option<&str>) -> Result<()> {
    let mut agent = Agent {
        providers: quotas::providers(&config.quotas)?,
        config,
        quotas: None,
    };
    let mut reported = String::new();
    loop {
        let Err(error) = agent.serve(host);
        let error = format!("{error:#}");
        if error != reported {
            eprintln!("disconnected: {error}");
            reported = error;
        }
        thread::sleep(RECONNECT_DELAY);
    }
}

impl Agent {
    fn serve(&mut self, host: Option<&str>) -> Result<Infallible> {
        let mut link = Link::open(host)?;
        eprintln!("connected");
        let processes = Processes::default();
        let result = self.forward(&mut link, &processes);
        processes.stop();
        result
    }

    fn forward(&mut self, link: &mut Link, processes: &Processes) -> Result<Infallible> {
        let (events, received) = mpsc::channel();

        if let Some(reader) = link.take_reader() {
            let events = events.clone();
            thread::spawn(move || {
                for message in read_messages(reader) {
                    if matches!(message, Message::Act(Action::Refresh)) {
                        events.send(Event::Refresh).ok();
                    }
                }
                events.send(Event::Closed).ok();
            });
        }

        let report = move |message| events.send(Event::Message(message)).is_ok();
        player::watch(&self.config.players, processes, report.clone());
        let refresh_quotas =
            quotas::watch(self.providers.clone(), self.quotas.clone(), report.clone());
        let refresh_notifications = notifications::watch(report.clone());
        machines::watch(&self.config.machines, processes, &report);
        vitals::watch(move |vitals| report(Message::Vitals(vitals)));

        if let Some((quotas, _)) = &self.quotas {
            link.send(&Message::Quotas(quotas.clone()))?;
        }
        loop {
            match received.recv()? {
                Event::Closed => bail!("dashboard closed the connection"),
                Event::Message(message) => {
                    if let Message::Quotas(quotas) = &message {
                        self.quotas = Some((quotas.clone(), Instant::now()));
                    }
                    link.send(&message)?;
                }
                Event::Refresh => {
                    refresh_quotas.send(())?;
                    refresh_notifications.send(())?;
                }
            }
        }
    }
}
