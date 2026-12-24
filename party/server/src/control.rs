//! Commands for whoever runs the server. They go through a socket in the data folder, which only the server's own user can open.
//!
//! The same program is the other end: it sends its arguments as one line, and prints what comes back.

use crate::server::{Server, now};
use party_messages::{Address, to_hex};
use std::fs::{self, Permissions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream as Stream;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};
use tokio::time::timeout;

const SOCKET: &str = "control";
const LONGEST: u64 = 1024;
const TIME: Duration = Duration::from_secs(5);

pub const HELP: &str = "\
Without a command, this runs the party server. While it runs, these work:

  address <host> [port]   what to give to the others: the host is how they reach this computer,
                          and the port the one that they see, if it is another one
  start-key               the key that lets someone start a party here
  new-start-key           replaces it; the parties and the address stay
  parties                 every party with its number, its size and when it was last used
  delete <number>         deletes a party; the first digits are enough
  version
";

pub(crate) fn listen(folder: &Path) -> io::Result<UnixListener> {
    let path = folder.join(SOCKET);
    // One is left over when a server did not stop by itself. The folder is closed to everyone else already.
    match Stream::connect(&path) {
        Ok(_) => return Err(io::Error::new(ErrorKind::AddrInUse, "another party server uses this data folder")),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(_) => fs::remove_file(&path)?,
    }
    let listener = UnixListener::bind(&path)?;
    fs::set_permissions(&path, Permissions::from_mode(0o600))?;
    Ok(listener)
}

pub(crate) async fn answer(listener: UnixListener, server: Rc<Server>) {
    loop {
        match listener.accept().await {
            // One after the other is enough.
            Ok((stream, _)) => _ = timeout(TIME, one(stream, &server)).await,
            Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    }
}
async fn one(mut stream: UnixStream, server: &Server) -> io::Result<()> {
    let mut line = String::new();
    (&mut stream).take(LONGEST).read_to_string(&mut line).await?;
    let words: Vec<&str> = line.split_whitespace().collect();
    let answer = match run(&words, server) {
        Ok(text) => format!("+{text}\n"),
        Err(text) => format!("-{text}\n"),
    };
    stream.write_all(answer.as_bytes()).await?;
    stream.shutdown().await
}

fn run(words: &[&str], server: &Server) -> Result<String, String> {
    let mut parties = server.parties.borrow_mut();
    match words {
        ["address", host, port @ ..] if port.len() < 2 => {
            let port = port.first().map_or(Ok(server.port()), |p| p.parse()).map_err(|_| "The port has to be a number from 1024 to 65535.")?;
            let address = Address::new(host, port, server.key.public).ok_or("That is no host name or address, or the port is below 1024.")?;
            Ok(address.to_string())
        }
        ["start-key"] => Ok(to_hex(parties.start_key())),
        ["new-start-key"] => {
            parties.new_start_key().map_err(|e| format!("The new key could not be saved, so the old one stays: {}.", e.kind()))?;
            Ok(to_hex(parties.start_key()))
        }
        ["parties"] => {
            let all = parties.list(now());
            if all.is_empty() {
                return Ok("There are no parties.".into());
            }
            let line = |(party, members, days): &([u8; 32], usize, u32)| {
                let size = match members {
                    0 => "ended".into(),
                    1 => "1 member".into(),
                    n => format!("{n} members"),
                };
                let when = match days {
                    0 => "today".into(),
                    1 => "yesterday".into(),
                    n => format!("{n} days ago"),
                };
                format!("{}  {size}, last used {when}", &to_hex(party)[..16])
            };
            Ok(all.iter().map(line).collect::<Vec<_>>().join("\n"))
        }
        ["delete", number] => {
            let number = number.to_ascii_lowercase();
            let fits: Vec<_> = parties.list(0).into_iter().map(|(p, ..)| p).filter(|p| to_hex(p).starts_with(&number)).collect();
            match fits[..] {
                [party] if number.len() >= 4 => {
                    parties.delete(party);
                    Ok("Deleted. A member with the start key can still bring it back.".into())
                }
                [] => Err("There is no party with this number.".into()),
                _ => Err("More digits are needed.".into()),
            }
        }
        _ => Err("There is no such command. Use help to see all of them.".into()),
    }
}

/// Sends a command to the server that uses this folder. An error is for the host to read.
pub fn ask(folder: &Path, words: &[String]) -> Result<String, String> {
    let talk = || {
        let mut stream = Stream::connect(folder.join(SOCKET))?;
        stream.set_read_timeout(Some(TIME))?;
        stream.write_all(words.join(" ").as_bytes())?;
        stream.shutdown(std::net::Shutdown::Write)?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer).map(|_| answer)
    };
    let answer = talk().map_err(|e| format!("The server does not answer. Is it running, and is this its user? ({e})"))?;
    match answer.trim_end().split_at_checked(1) {
        Some(("+", text)) => Ok(text.into()),
        Some((_, text)) => Err(text.into()),
        None => Err("The server gave no answer.".into()),
    }
}
