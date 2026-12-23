//! One connection of the live stream: opened with the token and a nonce of `api.json`, read on a
//! thread of its own, and ended by the cockpit or by the daemon.
//!
//! The connection is shared through an `Arc`, since `&TcpStream` reads, writes and shuts down, and
//! never cloned (clippy refuses `TcpStream::try_clone`: on Windows a child process would inherit
//! the clone). Its read timeout is [`hive_tui::live::SILENT_MOST_MS`]: a daemon that writes nothing,
//! not even `: alive`, for that long is taken for gone, and the cockpit connects again.
//!
//! The thread folds the frames of each read into the news that waits for the cockpit, and wakes it
//! only where none waited (`hive_tui::cockpit::inputs`): it holds no frame for the drawing, and
//! `: alive` wakes nobody. Every frame and the end carry the number of their connection, which the
//! cockpit gave as it asked for it. What comes of a connection before the one that the cockpit
//! follows is passed over in one place, by the cockpit and the slot of its news
//! (`hive_tui::cockpit`, `hive_tui::cockpit::inputs`): the thread sends every frame it reads as it
//! comes. A connection that the cockpit ended stops at its next read, which the end of the socket
//! ends, and its thread does not say how it ended once it sees the mark of the end, since that end
//! is the cockpit's own.

use std::io::{self, Read as _, Write as _};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use hive_api::contract::proof::Nonce;
use hive_tui::cockpit::inputs::{Gone, Post};
use hive_tui::cockpit::{Connection, Ended};
use hive_tui::live::{self, Given, Got, Reader, SILENT_MOST_MS};
use hive_tui::load::Asked;

use super::api;
use crate::cli::client::CONNECT_MOST;
use crate::daemon::home::read_api_file;
use crate::daemon::sources::nonce_bytes;

/// How many bytes one read of the connection takes at most.
const READ_MOST: usize = 64 * 1024;

/// Where the thread of a connection hands what came: the post of the cockpit, which folds it into
/// the news that waits ([`Post`]), or a test that keeps every frame. The frames are those of the
/// stream of events where nothing else is named.
pub trait Sink<G = Got>: Send + 'static {
    /// What the frames of one read of the connection gave, in their order.
    fn frames(&self, connection: Connection, frames: Vec<G>) -> Result<(), Gone>;
    /// How the connection ended, after its last frames.
    fn ended(&self, connection: Connection, how: Ended) -> Result<(), Gone>;
}

impl Sink for Post {
    fn frames(&self, connection: Connection, frames: Vec<Got>) -> Result<(), Gone> {
        Post::frames(self, connection, frames)
    }

    fn ended(&self, connection: Connection, how: Ended) -> Result<(), Gone> {
        Post::ended(self, connection, how)
    }
}

/// The connection of the stream.
pub struct Stream {
    connection: Arc<TcpStream>,
    ended: Arc<AtomicBool>,
}

impl Stream {
    /// Connects to the daemon of `home`, as `api.json` names it, and asks for the stream at
    /// `target` after `last` where it is given. The reader takes the answer to this request.
    pub fn open<G: Given>(
        home: &Path,
        target: &str,
        last: Option<&G::Place>,
    ) -> Result<(Self, Reader<G>), Asked> {
        let file = read_api_file(home).map_err(|error| api::not_found(&error))?;
        let nonce = Nonce::from_bytes(
            nonce_bytes().map_err(|why| Asked::Broken(format!("no nonce: {why}")))?,
        );
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, file.port));
        let connection = TcpStream::connect_timeout(&address, CONNECT_MOST)
            .map_err(|error| api::not_connected(&error))?;
        let broken = |error: io::Error| Asked::Broken(error.to_string());
        connection
            .set_read_timeout(Some(Duration::from_millis(SILENT_MOST_MS)))
            .map_err(broken)?;
        connection
            .set_write_timeout(Some(api::WAIT))
            .map_err(broken)?;
        (&connection)
            .write_all(&live::request::<G>(
                file.port,
                target,
                &file.token,
                &nonce,
                last,
            ))
            .map_err(broken)?;
        let stream = Self {
            connection: Arc::new(connection),
            ended: Arc::new(AtomicBool::new(false)),
        };
        Ok((stream, Reader::new(nonce, file.proof)))
    }

    /// Reads the connection, numbered `number`, on a thread of its own, and posts the frames of
    /// each read, then how it ended, each with the number.
    pub fn follow<G: Given + 'static>(
        &self,
        mut reader: Reader<G>,
        number: Connection,
        post: impl Sink<G>,
    ) -> JoinHandle<()> {
        let connection = Arc::clone(&self.connection);
        let ended = Arc::clone(&self.ended);
        std::thread::spawn(move || {
            let mut buffer = vec![0; READ_MOST];
            let how = loop {
                let read = match (&*connection).read(&mut buffer) {
                    Ok(0) => break Ended::Closed,
                    Ok(read) => read,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(error)
                        if matches!(
                            error.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                        ) =>
                    {
                        break Ended::Silent;
                    }
                    Err(error) => break Ended::Refused(Asked::Broken(error.to_string())),
                };
                let frames = match reader.feed(&buffer[..read]) {
                    Ok(frames) => frames,
                    Err(broken) => break Ended::Broken(broken),
                };
                if post.frames(number, frames).is_err() {
                    return;
                }
            };
            let _ = connection.shutdown(Shutdown::Both);
            if !ended.load(Ordering::SeqCst) {
                let _ = post.ended(number, how);
            }
        })
    }

    /// Ends the connection, so the thread that reads it ends without saying how it ended. A frame
    /// that it read just before carries the number of the connection, and the cockpit passes it
    /// over.
    pub fn shut(&self) {
        self.ended.store(true, Ordering::SeqCst);
        let _ = self.connection.shutdown(Shutdown::Both);
    }
}
