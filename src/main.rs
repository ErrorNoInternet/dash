#![warn(clippy::pedantic, clippy::nursery)]

mod agent;
mod config;
mod constants;
mod display;
mod link;
mod panels;
mod protocol;
mod remote;
mod sources;
mod state;
mod utils;
mod vitals;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::{config::Config, protocol::Action};

/// terminal dashboard
#[derive(Parser)]
struct Arguments {
    #[arg(long, global = true, default_value_os_t = config::default_path())]
    config: PathBuf,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// push quotas, notifications, lyrics and vitals from this machine to a dashboard
    Agent {
        /// ssh host running the dashboard, this machine if omitted
        host: Option<String>,
    },
    /// control a dashboard with this keyboard
    Remote {
        /// ssh host running the dashboard, this machine if omitted
        host: Option<String>,
    },
    /// send one action to a dashboard
    Send {
        action: Action,

        /// ssh host running the dashboard, this machine if omitted
        host: Option<String>,
    },
    /// print one frame from cached data
    Snapshot {
        #[arg(long, default_value_t = 160)]
        width: u16,

        #[arg(long, default_value_t = 45)]
        height: u16,

        /// show only this panel
        #[arg(long)]
        panel: Option<String>,

        #[arg(long, default_value_t = 0)]
        page: usize,
    },
    /// fetch one source and print the result
    Fetch { source: String },
    /// connect stdin and stdout to the dashboard on this machine
    #[command(hide = true)]
    Connect,
}

fn main() -> Result<()> {
    let arguments = Arguments::parse();
    let config = || Config::load(&arguments.config);

    match arguments.command {
        None => display::run(config()?),
        Some(Command::Agent { host }) => agent::run(config()?, host.as_deref()),
        Some(Command::Remote { host }) => remote::run(host.as_deref()),
        Some(Command::Send { action, host }) => remote::send(host.as_deref(), action),
        Some(Command::Snapshot {
            width,
            height,
            panel,
            page,
        }) => display::snapshot(config()?, (width, height), panel.as_deref(), page),
        Some(Command::Fetch { source }) => sources::print(config()?, &source),
        Some(Command::Connect) => link::bridge(),
    }
}
