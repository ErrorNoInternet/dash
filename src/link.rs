use std::{
    env,
    io::{self, BufRead, BufReader, Write},
    net::Shutdown,
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::{self, Child, Command, Stdio},
    thread,
};

use anyhow::{Context, Result, bail, ensure};

use crate::protocol::Message;

const SYSTEM_DIRECTORY: &str = "/run/dash";

const SSH_OPTIONS: &[&str] = &[
    "-T",
    "-a",
    "-oBatchMode=yes",
    "-oConnectTimeout=10",
    "-oServerAliveInterval=15",
];

pub fn ssh(host: &str, script: &str) -> Result<Command> {
    if host.starts_with('-') {
        bail!("invalid host {host}");
    }
    let mut command = Command::new("ssh");
    command.args(SSH_OPTIONS).args([host, script]);
    Ok(command)
}

enum Connection {
    Local(UnixStream),
    Remote(Child),
}

pub struct Link {
    connection: Connection,
    writer: Option<Box<dyn Write>>,
    reader: Option<Box<dyn BufRead + Send>>,
}

impl Link {
    pub fn open(host: Option<&str>) -> Result<Self> {
        let mut link = host.map_or_else(Self::local, Self::remote)?;
        let mut greeting = String::new();
        let greeted = link
            .reader
            .as_mut()
            .is_some_and(|reader| reader.read_line(&mut greeting).is_ok())
            && matches!(serde_json::from_str(&greeting), Ok(Message::Hello(_)));
        ensure!(greeted, "no dashboard answered");
        Ok(link)
    }

    fn local() -> Result<Self> {
        let stream = UnixStream::connect(socket_path()?).context("no dashboard is running")?;
        Ok(Self {
            writer: Some(Box::new(stream.try_clone()?)),
            reader: Some(Box::new(BufReader::new(stream.try_clone()?))),
            connection: Connection::Local(stream),
        })
    }

    fn remote(host: &str) -> Result<Self> {
        let mut child = ssh(host, "exec dash connect")?
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("failed to start ssh")?;
        let writer = child.stdin.take().context("ssh has no stdin")?;
        let reader = child.stdout.take().context("ssh has no stdout")?;
        Ok(Self {
            writer: Some(Box::new(writer)),
            reader: Some(Box::new(BufReader::new(reader))),
            connection: Connection::Remote(child),
        })
    }

    pub fn send(&mut self, message: &Message) -> Result<()> {
        let writer = self.writer.as_mut().context("connection is closed")?;
        write_message(writer, message)
    }

    pub fn take_reader(&mut self) -> Option<Box<dyn BufRead + Send>> {
        self.reader.take()
    }

    pub fn finish(mut self) -> Result<()> {
        drop(self.writer.take());
        if let Connection::Local(stream) = &self.connection {
            stream.shutdown(Shutdown::Write)?;
        }
        if let Some(reader) = self.reader.take() {
            read_messages(reader).for_each(drop);
        }
        if let Connection::Remote(child) = &mut self.connection {
            child.wait()?;
        }
        Ok(())
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        match &mut self.connection {
            Connection::Local(stream) => {
                stream.shutdown(Shutdown::Both).ok();
            }
            Connection::Remote(child) => {
                child.kill().ok();
                child.wait().ok();
            }
        }
    }
}

pub fn write_message(writer: &mut impl Write, message: &Message) -> Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    writer.write_all(&line)?;
    writer.flush()?;
    Ok(())
}

pub fn read_messages(reader: impl BufRead) -> impl Iterator<Item = Message> {
    reader
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(&line).ok())
}

pub fn socket_path() -> Result<PathBuf> {
    let directory = if Path::new(SYSTEM_DIRECTORY).is_dir() {
        PathBuf::from(SYSTEM_DIRECTORY)
    } else {
        env::var_os("XDG_RUNTIME_DIR")
            .context("missing XDG_RUNTIME_DIR")?
            .into()
    };
    Ok(directory.join("dash.sock"))
}

pub fn bridge() -> Result<()> {
    let mut input = UnixStream::connect(socket_path()?).context("no dashboard is running")?;
    let mut output = input.try_clone()?;

    thread::spawn(move || {
        io::copy(&mut io::stdin().lock(), &mut input).ok();
        input.shutdown(Shutdown::Write).ok();
    });

    let mut stdout = io::stdout().lock();
    let mut buffer = BufReader::new(&mut output);
    loop {
        let bytes = buffer.fill_buf()?;
        if bytes.is_empty() {
            process::exit(0);
        }
        stdout.write_all(bytes)?;
        stdout.flush()?;
        let count = bytes.len();
        buffer.consume(count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropping_a_link_stops_and_reaps_its_process() {
        let child = Command::new("sleep").arg("600").spawn().unwrap();
        let process = Path::new("/proc").join(child.id().to_string());
        drop(Link {
            connection: Connection::Remote(child),
            writer: None,
            reader: None,
        });
        assert!(!process.exists());
    }
}
