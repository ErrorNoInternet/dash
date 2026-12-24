use std::{collections::BTreeMap, thread};

use anyhow::Result;

use crate::{
    agent::processes::Processes,
    config::Machine,
    constants::RECONNECT_DELAY,
    link::ssh,
    protocol::{Message, Vitals},
    vitals::{cpu_percent, cpu_times, disk_percent, memory_percent, uptime},
};

const END: &str = "end";

pub fn watch(
    machines: &BTreeMap<String, Machine>,
    processes: &Processes,
    report: &(impl Fn(Message) -> bool + Clone + Send + 'static),
) {
    for (name, machine) in machines.clone() {
        let processes = processes.clone();
        let report = report.clone();
        thread::spawn(move || {
            loop {
                let result = follow(&name, &machine, &processes, &report);
                if processes.is_stopped() {
                    return;
                }
                match result {
                    Ok(()) => eprintln!("{name}: connection closed"),
                    Err(error) => eprintln!("{name}: {error:#}"),
                }
                thread::sleep(RECONNECT_DELAY);
            }
        });
    }
}

fn follow(
    name: &str,
    machine: &Machine,
    processes: &Processes,
    report: impl Fn(Message) -> bool,
) -> Result<()> {
    let script = format!(
        "exec sh -c 'pause=1; while cat /proc/uptime /proc/meminfo && head -n 1 /proc/stat && df -P / | tail -n 1 && echo {END}; do sleep $pause; pause={}; done'",
        machine.seconds,
    );
    let mut text = String::new();
    let mut previous = None;
    processes.follow(&mut ssh(&machine.host, &script)?, |line| {
        if line != END {
            text.push_str(line);
            text.push('\n');
            return true;
        }
        let current = cpu_times(&text);
        let is_wanted = previous.replace(current).is_none_or(|previous| {
            report(Message::Vitals(Vitals {
                host: name.to_owned(),
                cpu: cpu_percent(previous, current),
                memory: memory_percent(&text).unwrap_or(0),
                disk: disk_percent(&text),
                temperature: None,
                uptime: uptime(&text).unwrap_or(0),
                interval: machine.seconds.get(),
            }))
        });
        text.clear();
        is_wanted
    })
}
