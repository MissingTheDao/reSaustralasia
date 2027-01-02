//! How two PCs of one home find each other. There is no page for it yet: one is told to wait at an address, and the other one where that is.

use std::io::ErrorKind;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use crate::journal;
use crate::line::{Arrival, Line};
use crate::nearby::is_at_home;
use crate::online::{hello, Message};

/// So long one waits for the other.
const PATIENCE: Duration = Duration::from_secs(60);
const LOOK_AGAIN: Duration = Duration::from_millis(50);
/// A broken line may come back for so long. After that the other one has left.
const COMES_BACK: Duration = Duration::from_secs(12);
/// Somebody who comes back greets at once. Otherwise it is nobody, or a line that was dead before.
const FOR_A_WORD: Duration = Duration::from_secs(3);

/// How the two have found each other, and can again.
#[derive(Debug)]
pub enum Meeting {
    Host(TcpListener),
    Join(SocketAddr),
}

impl Meeting {
    /// Looks for the other one while the game goes on drawing. What comes is a new line and how many steps the other one has taken. Nothing more comes: it has not come back.
    pub fn again(&self, pass: u32, steps: u32) -> Receiver<(Line, u32)> {
        let (found, comes) = channel();
        let way = match self {
            Meeting::Host(door) => door.try_clone().map(Meeting::Host),
            Meeting::Join(address) => Ok(Meeting::Join(*address)),
        };
        std::thread::spawn(move || {
            let until = Instant::now() + COMES_BACK;
            let Ok(way) = way else { return };
            while Instant::now() < until {
                let line = way.stream(until).and_then(|stream| greet(stream, FOR_A_WORD));
                match line.and_then(|line| known(line, pass, steps)) {
                    Ok(back) => {
                        journal::note("the other PC is back");
                        let _ = found.send(back);
                        return;
                    }
                    Err(_) => std::thread::sleep(LOOK_AGAIN),
                }
            }
        });
        comes
    }

    fn stream(&self, until: Instant) -> Result<TcpStream, String> {
        let fails = |e: std::io::Error| e.to_string();
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err("no other PC has come".into());
            }
            match self {
                Meeting::Host(door) => match door.accept() {
                    Ok((stream, from)) if is_at_home(&from) => {
                        stream.set_nonblocking(false).map_err(fails)?;
                        return Ok(stream);
                    }
                    Ok(_) => journal::note("somebody from outside has to go"),
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                    Err(e) => return Err(fails(e)),
                },
                Meeting::Join(address) => {
                    if let Ok(stream) = TcpStream::connect_timeout(address, left) {
                        return Ok(stream);
                    }
                }
            }
            std::thread::sleep(LOOK_AGAIN);
        }
    }
}

/// Only the one from before comes in again.
fn known(mut line: Line, pass: u32, steps: u32) -> Result<(Line, u32), String> {
    line.send(&Message::Again { pass, steps });
    loop {
        match line.wait(FOR_A_WORD) {
            Some(Arrival::Message(Message::StillHere)) => {}
            Some(Arrival::Message(Message::Again { pass: its, steps })) if its == pass => return Ok((line, steps)),
            _ => {
                line.cut();
                return Err("somebody else".into());
            }
        }
    }
}

fn checked(address: SocketAddr) -> Result<SocketAddr, String> {
    if is_at_home(&address) { Ok(address) } else { Err(format!("{address} is not at home")) }
}

/// The other one comes here.
pub fn host(address: SocketAddr) -> Result<(Line, Meeting), String> {
    let fails = |e: std::io::Error| format!("{address}: {e}");
    let door = TcpListener::bind(checked(address)?).map_err(fails)?;
    door.set_nonblocking(true).map_err(fails)?;
    journal::note("waits for another PC");
    meet(Meeting::Host(door))
}

/// This one goes to the other.
pub fn join(address: SocketAddr) -> Result<(Line, Meeting), String> {
    meet(Meeting::Join(checked(address)?))
}

fn meet(way: Meeting) -> Result<(Line, Meeting), String> {
    let line = greet(way.stream(Instant::now() + PATIENCE)?, PATIENCE)?;
    Ok((line, way))
}

/// Only the same program goes on.
fn greet(stream: TcpStream, patience: Duration) -> Result<Line, String> {
    let mut line = Line::over(stream).map_err(|e| e.to_string())?;
    line.send(&hello());
    loop {
        match line.wait(patience) {
            Some(Arrival::Message(Message::StillHere)) => {}
            Some(Arrival::Message(said)) if said == hello() => {
                journal::note("the other PC is there");
                return Ok(line);
            }
            Some(Arrival::Message(Message::Hello { program, .. })) => {
                line.end();
                return Err(format!("the other PC has version {program:?} and this one {:?}: both need the same", env!("CARGO_PKG_VERSION")));
            }
            other => {
                line.cut();
                return Err(format!("the other PC does not greet: {other:?}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_from_outside_comes_in() {
        for (address, is_home) in [("127.0.0.1:1", true), ("192.168.1.20:1", true), ("10.0.0.2:1", true), ("[::1]:1", true), ("8.8.8.8:1", false), ("[2001:4860::1]:1", false), ("0.0.0.0:1", false)] {
            assert_eq!(checked(address.parse().unwrap()).is_ok(), is_home, "{address}");
        }
    }

    #[test]
    fn another_version_is_sent_away() {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = door.local_addr().unwrap();
        let old = std::thread::spawn(move || {
            let mut line = Line::over(door.accept().unwrap().0).unwrap();
            line.send(&Message::Hello { version: 0, program: "0.0.1".into() });
            while !matches!(line.wait(PATIENCE), Some(Arrival::Message(Message::Leaves)) | None) {}
        });
        assert!(join(address).err().unwrap().contains("0.0.1"));
        old.join().unwrap();
    }
}
