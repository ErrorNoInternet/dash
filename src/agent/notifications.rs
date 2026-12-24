use std::{
    process::Command,
    sync::mpsc::{self, RecvTimeoutError, Sender},
    thread,
};

use anyhow::{Context, Result, ensure};
use jiff::Timestamp;
use serde::Deserialize;

use crate::{constants::NOTIFICATIONS_INTERVAL, protocol::Message, state::Item, utils::clean};

const REASONS: &[(&str, &str)] = &[
    ("approval_requested", "approve"),
    ("ci_activity", "ci"),
    ("review_requested", "review"),
    ("security_alert", "alert"),
    ("state_change", "state"),
    ("subscribed", "watch"),
    ("team_mention", "team"),
];

#[derive(Deserialize)]
struct Notification {
    id: String,
    reason: String,
    updated_at: Timestamp,
    subject: Subject,
    repository: Repository,
}

#[derive(Deserialize)]
struct Subject {
    title: String,
    url: Option<String>,
}

#[derive(Deserialize)]
struct Repository {
    name: String,
    full_name: String,
    html_url: String,
}

pub fn watch(report: impl Fn(Message) -> bool + Send + 'static) -> Sender<()> {
    let (refresh, refreshes) = mpsc::channel();
    thread::spawn(move || {
        loop {
            let items = fetch().map_err(|error| {
                eprintln!("failed to fetch notifications: {error:#}");
                error.to_string()
            });
            if !report(Message::Notifications(items)) {
                return;
            }
            match refreshes.recv_timeout(NOTIFICATIONS_INTERVAL) {
                Ok(()) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    refresh
}

fn fetch() -> Result<Vec<Item>> {
    let output = Command::new("timeout")
        .args(["30", "gh", "api", "notifications?per_page=50"])
        .output()
        .context("failed to run gh")?;
    ensure!(
        output.status.success(),
        "gh failed: {}",
        clean(&String::from_utf8_lossy(&output.stderr))
    );
    let notifications: Vec<Notification> =
        serde_json::from_slice(&output.stdout).context("unknown notification format")?;
    Ok(notifications.into_iter().map(item).collect())
}

fn item(notification: Notification) -> Item {
    let Notification {
        id,
        reason,
        updated_at,
        subject,
        repository,
    } = notification;
    let tag = REASONS
        .iter()
        .find(|(name, _)| *name == reason)
        .map_or(reason.as_str(), |(_, tag)| *tag);
    let link = subject
        .url
        .and_then(|url| web_page(&url, &repository.full_name))
        .unwrap_or_else(|| format!("{}#{id}", repository.html_url));
    Item {
        tag: tag.to_owned(),
        title: format!("{}: {}", repository.name, clean(&subject.title)),
        detail: repository.full_name,
        link,
        discussion: None,
        published: updated_at,
        date_only: false,
    }
}

fn web_page(url: &str, repository: &str) -> Option<String> {
    let path = url.strip_prefix(&format!("https://api.github.com/repos/{repository}/"))?;
    let (kind, id) = path.split_once('/')?;
    let page = match kind {
        "commits" => format!("commit/{id}"),
        "discussions" | "issues" => path.to_owned(),
        "pulls" => format!("pull/{id}"),
        "releases" => "releases".to_owned(),
        _ => return None,
    };
    Some(format!("https://github.com/{repository}/{page}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_to_web_pages() {
        let page =
            |path: &str| web_page(&format!("https://api.github.com/repos/a/b/{path}"), "a/b");
        assert_eq!(page("pulls/12").unwrap(), "https://github.com/a/b/pull/12");
        assert_eq!(page("issues/3").unwrap(), "https://github.com/a/b/issues/3");
        assert_eq!(
            page("releases/99").unwrap(),
            "https://github.com/a/b/releases"
        );
        assert!(page("check-suites/1").is_none());
    }
}
