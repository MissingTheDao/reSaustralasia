//! What lies between two PCs: whole messages go in at one end and come out at the other, in their order. Two threads do the waiting, so that the game never does.

use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::online::Message;

/// A message is never longer. The longest is the beginning of a battle, with a few hundred bytes.
const MOST_BYTES: usize = 64 * 1024;
/// When nothing was said for so long, something is, so that the other one knows that there is somebody.
const SAY_SOMETHING: Duration = Duration::from_secs(1);
/// When nothing was heard for so long, the line is dead.
const SILENCE: Duration = Duration::from_secs(5);
/// For the last words.
const GOODBYE: Duration = Duration::from_secs(2);

#[derive(Debug, PartialEq, Eq)]
pub enum Arrival {
    Message(Message),
    /// The line has ended.
    Gone,
    Silent,
    /// Something else than a message has come.
    Garbled,
}

pub struct Line {
    out: Sender<Message>,
    arrivals: Receiver<Arrival>,
    /// The stream and who writes on it. None: both ends are in this program.
    outside: Option<(TcpStream, JoinHandle<()>)>,
}

impl Line {
    /// Both ends in one program, for tests.
    pub fn pair() -> (Line, Line) {
        let end = |out, heard: Receiver<Message>| {
            let (arrives, arrivals) = channel();
            std::thread::spawn(move || {
                while heard.recv().is_ok_and(|message| arrives.send(read_again(&message)).is_ok()) {}
                let _ = arrives.send(Arrival::Gone);
            });
            Line { out, arrivals, outside: None }
        };
        let ((to_one, by_one), (to_other, by_other)) = (channel(), channel());
        (end(to_other, by_one), end(to_one, by_other))
    }

    pub fn over(stream: TcpStream) -> std::io::Result<Line> {
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(SILENCE))?;
        stream.set_write_timeout(Some(SILENCE))?;
        let (mut reads, mut writes) = (stream.try_clone()?, stream.try_clone()?);
        let (arrives, arrivals) = channel();
        std::thread::Builder::new().name("line in".into()).spawn(move || {
            loop {
                let arrival = read(&mut reads);
                let is_last = !matches!(arrival, Arrival::Message(ref message) if *message != Message::Leaves);
                // Even when nobody asks any more the rest is read, or the line would break before the other one has heard everything.
                let _ = arrives.send(arrival);
                if is_last {
                    let _ = reads.shutdown(Shutdown::Write);
                    return;
                }
            }
        })?;
        let (out, said) = channel::<Message>();
        let writer = std::thread::Builder::new().name("line out".into()).spawn(move || {
            loop {
                let message = match said.recv_timeout(SAY_SOMETHING) {
                    Ok(message) => message,
                    Err(RecvTimeoutError::Timeout) => Message::StillHere,
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                // Whoever reads notices that the line has ended.
                if write(&mut writes, &message).is_err() {
                    break;
                }
            }
            let _ = writes.shutdown(Shutdown::Write);
        })?;
        Ok(Line { out, arrivals, outside: Some((stream, writer)) })
    }

    pub fn send(&mut self, message: &Message) {
        // When nobody takes it any more the line has ended, and that arrives.
        let _ = self.out.send(message.clone());
    }

    /// What has arrived, without waiting.
    pub fn heard(&mut self) -> Option<Arrival> {
        self.arrivals.try_recv().ok()
    }

    /// The same, but it waits for so long.
    pub fn wait(&mut self, most: Duration) -> Option<Arrival> {
        self.arrivals.recv_timeout(most).ok()
    }

    /// It is dead. The other end hears that, too, if it still hears anything.
    pub fn cut(self) {
        if let Some((stream, _)) = &self.outside {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    pub fn end(mut self) {
        self.send(&Message::Leaves);
        let Line { out, arrivals, outside } = self;
        drop(out);
        let Some((stream, writer)) = outside else { return };
        let _ = stream.set_write_timeout(Some(GOODBYE));
        let _ = writer.join();
        // Until the other one has heard it and ends the line, too.
        let until = std::time::Instant::now() + GOODBYE;
        while let Some(left) = until.checked_duration_since(std::time::Instant::now()) {
            if !matches!(arrivals.recv_timeout(left), Ok(Arrival::Message(message)) if message != Message::Leaves) {
                break;
            }
        }
        let _ = stream.shutdown(Shutdown::Both);
    }
}

fn read_again(message: &Message) -> Arrival {
    Message::read(&message.bytes()).map_or(Arrival::Garbled, Arrival::Message)
}

fn write(out: &mut impl Write, message: &Message) -> std::io::Result<()> {
    let bytes = message.bytes();
    let mut all = (bytes.len() as u32).to_le_bytes().to_vec();
    all.extend(bytes);
    out.write_all(&all)
}

fn read(from: &mut impl Read) -> Arrival {
    let fails = |e: std::io::Error| match e.kind() {
        ErrorKind::WouldBlock | ErrorKind::TimedOut => Arrival::Silent,
        _ => Arrival::Gone,
    };
    let mut length = [0; 4];
    if let Err(e) = from.read_exact(&mut length) {
        return fails(e);
    }
    let length = u32::from_le_bytes(length) as usize;
    if length > MOST_BYTES {
        return Arrival::Garbled;
    }
    let mut bytes = vec![0; length];
    match from.read_exact(&mut bytes) {
        Ok(()) => Message::read(&bytes).map_or(Arrival::Garbled, Arrival::Message),
        Err(e) => fails(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn streams() -> (TcpStream, TcpStream) {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let one = TcpStream::connect(door.local_addr().unwrap()).unwrap();
        (one, door.accept().unwrap().0)
    }

    const WAIT: Duration = Duration::from_secs(5);

    #[test]
    fn everything_arrives_even_if_one_leaves_at_once() {
        let (one, other) = streams();
        let (mut one, mut other) = (Line::over(one).unwrap(), Line::over(other).unwrap());
        // Unread words at the one that leaves must not break the line.
        (0..2000).for_each(|number| other.send(&Message::Parted { number }));
        (0..2000).for_each(|number| one.send(&Message::Followed { number, state: number }));
        one.end();
        for number in 0..2000 {
            assert_eq!(other.wait(WAIT), Some(Arrival::Message(Message::Followed { number, state: number })));
        }
        assert_eq!(other.wait(WAIT), Some(Arrival::Message(Message::Leaves)));
    }

    #[test]
    fn a_line_that_breaks_and_nonsense_are_noticed() {
        let (one, other) = streams();
        let mut line = Line::over(other).unwrap();
        drop(one);
        assert_eq!(line.wait(WAIT), Some(Arrival::Gone));
        for nonsense in [&[255u8, 255, 255, 255][..], &[1, 0, 0, 0, 99]] {
            let (mut one, other) = streams();
            let mut line = Line::over(other).unwrap();
            one.write_all(nonsense).unwrap();
            assert_eq!(line.wait(WAIT), Some(Arrival::Garbled));
        }
    }

    #[test]
    fn whoever_has_nothing_to_say_is_still_heard() {
        let (one, other) = streams();
        let (_one, mut other) = (Line::over(one).unwrap(), Line::over(other).unwrap());
        assert_eq!(other.wait(WAIT), Some(Arrival::Message(Message::StillHere)));
    }
}
