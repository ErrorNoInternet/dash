use std::{
    collections::HashMap,
    io::{BufRead, BufReader},
    process::{Child, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use anyhow::{Context, Result, ensure};

#[derive(Default)]
struct Registry {
    is_stopped: bool,
    children: HashMap<u32, Child>,
}

#[derive(Clone, Default)]
pub struct Processes(Arc<Mutex<Registry>>);

impl Processes {
    fn registry(&self) -> MutexGuard<'_, Registry> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn start(&self, command: &mut Command) -> Result<(u32, ChildStdout)> {
        let mut registry = self.registry();
        ensure!(!registry.is_stopped, "stopped");
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .with_context(|| format!("failed to start {}", command.get_program().display()))?;
        let output = child.stdout.take().context("process has no stdout")?;
        let process = child.id();
        registry.children.insert(process, child);
        drop(registry);
        Ok((process, output))
    }

    pub fn follow(
        &self,
        command: &mut Command,
        mut receive: impl FnMut(&str) -> bool,
    ) -> Result<()> {
        let (process, output) = self.start(command)?;
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if !receive(&line) {
                break;
            }
        }
        let child = self.registry().children.remove(&process);
        if let Some(mut child) = child {
            child.kill().ok();
            child.wait()?;
        }
        Ok(())
    }

    pub fn is_stopped(&self) -> bool {
        self.registry().is_stopped
    }

    pub fn stop(&self) {
        let mut registry = self.registry();
        registry.is_stopped = true;
        for (_, mut child) in registry.children.drain() {
            child.kill().ok();
            child.wait().ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, thread};

    use super::*;

    #[test]
    fn stopping_ends_a_silent_process() {
        let processes = Processes::default();
        let (started, starts) = mpsc::channel();
        let follower = thread::spawn({
            let processes = processes.clone();
            move || {
                processes.follow(
                    Command::new("sh").args(["-c", "echo ready; exec sleep 600"]),
                    |_| started.send(()).is_ok(),
                )
            }
        });
        starts.recv().unwrap();
        processes.stop();
        follower.join().unwrap().unwrap();
        assert!(processes.is_stopped());
        assert!(processes.start(&mut Command::new("true")).is_err());
    }
}
