use std::{fs, path::Path, thread};

use crate::{constants::VITALS_INTERVAL, protocol::Vitals};

const SENSORS: &[&str] = &["coretemp", "cpu_thermal", "k10temp", "zenpower"];

pub fn hostname() -> String {
    fs::read_to_string("/proc/sys/kernel/hostname")
        .map_or_else(|_| "unknown".to_owned(), |name| name.trim().to_owned())
}

pub fn watch(mut report: impl FnMut(Vitals) -> bool + Send + 'static) {
    thread::spawn(move || {
        let host = hostname();
        let mut previous = cpu_times(&contents("/proc/stat"));
        loop {
            thread::sleep(VITALS_INTERVAL);
            let current = cpu_times(&contents("/proc/stat"));
            let vitals = Vitals {
                host: host.clone(),
                cpu: cpu_percent(previous, current),
                memory: memory_percent(&contents("/proc/meminfo")).unwrap_or(0),
                disk: disk(),
                temperature: temperature(),
                uptime: uptime(&contents("/proc/uptime")).unwrap_or(0),
                interval: VITALS_INTERVAL.as_secs(),
            };
            previous = current;
            if !report(vitals) {
                return;
            }
        }
    });
}

fn contents(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

fn percent(part: u64, whole: u64) -> u8 {
    u8::try_from(part * 100 / whole.max(1)).map_or(100, |percent| percent.min(100))
}

pub fn cpu_times(text: &str) -> (u64, u64) {
    let times: Vec<u64> = text
        .lines()
        .find(|line| line.starts_with("cpu "))
        .unwrap_or_default()
        .split_whitespace()
        .skip(1)
        .take(8)
        .filter_map(|time| time.parse().ok())
        .collect();
    let idle = times.iter().skip(3).take(2).sum();
    (idle, times.iter().sum())
}

pub fn cpu_percent(previous: (u64, u64), current: (u64, u64)) -> u8 {
    let total = current.1.saturating_sub(previous.1);
    let idle = current.0.saturating_sub(previous.0);
    percent(total.saturating_sub(idle), total)
}

pub fn memory_percent(text: &str) -> Option<u8> {
    let field = |name: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(name))?
            .split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()
    };
    let total = field("MemTotal:")?;
    Some(percent(
        total.saturating_sub(field("MemAvailable:")?),
        total,
    ))
}

fn disk() -> Option<u8> {
    let disk = rustix::fs::statvfs("/").ok()?;
    let used = disk.f_blocks.saturating_sub(disk.f_bfree);
    let usable = used + disk.f_bavail;
    u8::try_from((used * 100).div_ceil(usable.max(1))).ok()
}

pub fn disk_percent(text: &str) -> Option<u8> {
    text.lines()
        .find_map(|line| line.strip_suffix("% /"))?
        .split_whitespace()
        .last()?
        .parse()
        .ok()
}

fn read(path: &Path) -> Option<String> {
    Some(fs::read_to_string(path).ok()?.trim().to_owned())
}

fn temperature() -> Option<u8> {
    fs::read_dir("/sys/class/hwmon")
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            read(&path.join("name")).is_some_and(|name| SENSORS.contains(&name.as_str()))
        })
        .filter_map(|path| read(&path.join("temp1_input"))?.parse::<u32>().ok())
        .filter_map(|millidegrees| u8::try_from(millidegrees / 1000).ok())
        .max()
}

pub fn uptime(text: &str) -> Option<i64> {
    text.split('.').next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vitals_are_found_in_joined_files() {
        let text = "2544527.03 9653752.63\nMemTotal: 1000 kB\nMemAvailable: 750 kB\ncpu  50 0 0 40 10 0 0 0 7 7\n/dev/sda1 100 32 68 32% /\n";
        assert_eq!(uptime(text), Some(2_544_527));
        assert_eq!(memory_percent(text), Some(25));
        assert_eq!(cpu_times(text), (50, 100));
        assert_eq!(disk_percent(text), Some(32));
    }
}
