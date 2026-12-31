//! A scripted TCP proxy between a `Db` and PostgreSQL. It sits in the
//! test crate on tokio only. Modes: pass, delay, cut after N client bytes, cut when the client
//! sends a given byte pattern (with or without forwarding it first), blackhole (keep the
//! sockets open, move nothing), close every connection, stop and restart the listener.
// Each test binary uses a part of it, and a failed step should fail the test.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

#[derive(Clone, Debug)]
pub enum Mode {
    Pass,
    /// Every chunk, both ways, waits this long.
    Delay(Duration),
    /// Forward this many more client bytes, then cut every connection.
    CutAfter(usize),
    /// When a client chunk contains `pattern`: cut; `forward` says whether the chunk
    /// reaches the server first (the server applies it, the client never hears).
    CutOn {
        pattern: &'static [u8],
        forward: bool,
    },
    /// Where a client chunk contains `pattern`, the server reads `with`, of the same length.
    Garble {
        pattern: &'static [u8],
        with: &'static [u8],
    },
    /// Keep every socket open and move nothing.
    Blackhole,
}

struct Ctl {
    mode: Mutex<Mode>,
    /// Bumped by `close_all`; a pump ends when it sees a newer generation than its own.
    generation: AtomicU64,
    budget: AtomicUsize,
    accepted: AtomicUsize,
    /// Server replies are dropped (set when a forwarded cut triggers; cleared by `mode`).
    mute: std::sync::atomic::AtomicBool,
}

pub struct Proxy {
    pub port: u16,
    upstream: String,
    ctl: Arc<Ctl>,
    listener: Mutex<Option<JoinHandle<()>>>,
    /// Keeps the port when nobody listens.
    _held: Option<tokio::net::TcpSocket>,
}

/// `postgres://u:p@host:port/db` -> (`host:port`, a URL through `127.0.0.1:{port}`).
/// A free port, and on Linux the socket that keeps it: it never listens, so a connection is refused while
/// nobody else does, a listener of ours can use the port, and the kernel gives it to no other test.
fn held_port() -> (u16, Option<tokio::net::TcpSocket>) {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.set_reuseaddr(true).unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let port = socket.local_addr().unwrap().port();
    // Elsewhere a second socket cannot use the port.
    (port, cfg!(target_os = "linux").then_some(socket))
}

fn split(url: &str) -> (String, String) {
    let (scheme, rest) = url.split_once("://").unwrap();
    let (auth, tail) = rest.rsplit_once('@').map_or(("", rest), |(a, t)| (a, t));
    let (hostport, path) = tail.split_once('/').unwrap_or((tail, ""));
    let upstream = if hostport.contains(':') {
        hostport.to_owned()
    } else {
        format!("{hostport}:5432")
    };
    let prefix = if auth.is_empty() {
        format!("{scheme}://")
    } else {
        format!("{scheme}://{auth}@")
    };
    (upstream, format!("{prefix}127.0.0.1:{{port}}/{path}"))
}

impl Proxy {
    /// Start in front of `url`; `url()` is what the `Db` connects to.
    #[allow(
        clippy::literal_string_with_formatting_args,
        reason = "the `%{..}` and `{port}` placeholders are literal templates, not format arguments"
    )]
    pub async fn start(url: &str) -> (Self, String) {
        let (upstream, template) = split(url);
        let (port, held) = held_port();
        let listener = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
        let ctl = Arc::new(Ctl {
            mode: Mutex::new(Mode::Pass),
            generation: AtomicU64::new(0),
            budget: AtomicUsize::new(0),
            accepted: AtomicUsize::new(0),
            mute: std::sync::atomic::AtomicBool::new(false),
        });
        let proxy = Self {
            port,
            upstream,
            ctl,
            listener: Mutex::new(None),
            _held: held,
        };
        proxy.serve(listener);
        (proxy, template.replace("{port}", &port.to_string()))
    }

    fn serve(&self, listener: TcpListener) {
        let (ctl, upstream) = (self.ctl.clone(), self.upstream.clone());
        let handle = tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                ctl.accepted.fetch_add(1, Ordering::SeqCst);
                let (ctl, upstream) = (ctl.clone(), upstream.clone());
                tokio::spawn(async move {
                    if let Ok(server) = TcpStream::connect(&upstream).await {
                        connection(client, server, ctl).await;
                    }
                });
            }
        });
        *self.listener.lock().unwrap() = Some(handle);
    }

    pub fn mode(&self, mode: Mode) {
        self.ctl.mute.store(false, Ordering::SeqCst);
        if let Mode::CutAfter(n) = mode {
            self.ctl.budget.store(n, Ordering::SeqCst);
        }
        *self.ctl.mode.lock().unwrap() = mode;
    }

    pub fn pass(&self) {
        self.mode(Mode::Pass);
    }

    /// Connections accepted so far.
    pub fn accepted(&self) -> usize {
        self.ctl.accepted.load(Ordering::SeqCst)
    }

    /// End every open connection (a reset to both sides); new ones are still accepted.
    pub fn close_all(&self) {
        self.ctl.generation.fetch_add(1, Ordering::SeqCst);
    }

    /// Stop accepting and end every connection: the server is down.
    #[allow(
        clippy::significant_drop_in_scrutinee,
        reason = "the guard is held for the whole match on purpose"
    )]
    pub fn stop(&self) {
        if let Some(h) = self.listener.lock().unwrap().take() {
            h.abort();
        }
        self.close_all();
    }

    /// Listen again on the same port: the server is back.
    pub async fn restart(&self) {
        let mut last = None;
        for _ in 0..50 {
            match TcpListener::bind(("127.0.0.1", self.port)).await {
                Ok(l) => {
                    self.serve(l);
                    return;
                }
                Err(e) => {
                    last = Some(e);
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            }
        }
        panic!("could not rebind {}: {last:?}", self.port);
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn connection(client: TcpStream, server: TcpStream, ctl: Arc<Ctl>) {
    let born = ctl.generation.load(Ordering::SeqCst);
    let (cr, cw) = client.into_split();
    let (sr, sw) = server.into_split();
    let up = pump(cr, sw, ctl.clone(), born, true);
    let down = pump(sr, cw, ctl.clone(), born, false);
    // Either direction ending ends the connection.
    tokio::select! { () = up => {}, () = down => {} }
}

#[allow(
    clippy::match_same_arms,
    reason = "the arms stay separate so each case reads on its own"
)]
async fn pump(
    mut from: tokio::net::tcp::OwnedReadHalf,
    mut to: tokio::net::tcp::OwnedWriteHalf,
    ctl: Arc<Ctl>,
    born: u64,
    client_side: bool,
) {
    let mut buf = vec![0u8; 16 * 1024];
    loop {
        let n = tokio::select! {
            n = from.read(&mut buf) => match n { Ok(0) | Err(_) => return, Ok(n) => n },
            () = stale(&ctl, born) => return,
        };
        if !client_side && ctl.mute.load(Ordering::SeqCst) {
            continue;
        }
        let mode = ctl.mode.lock().unwrap().clone();
        if let Mode::Garble { pattern, with } = mode
            && client_side
            && let Some(at) = buf[..n].windows(pattern.len()).position(|w| w == pattern)
        {
            buf[at..at + pattern.len()].copy_from_slice(with);
        }
        let mut chunk = &buf[..n];
        match mode {
            Mode::Pass | Mode::Garble { .. } => {}
            Mode::Delay(d) => tokio::time::sleep(d).await,
            Mode::Blackhole => continue,
            Mode::CutAfter(_) if client_side => {
                let left = ctl.budget.load(Ordering::SeqCst);
                if n >= left {
                    chunk = &chunk[..left];
                    let _ = to.write_all(chunk).await;
                    return;
                }
                ctl.budget.fetch_sub(n, Ordering::SeqCst);
            }
            Mode::CutAfter(_) => {}
            Mode::CutOn { pattern, forward } if client_side => {
                if chunk.windows(pattern.len()).any(|w| w == pattern) {
                    if forward {
                        ctl.mute.store(true, Ordering::SeqCst);
                        let _ = to.write_all(chunk).await;
                        let _ = to.flush().await;
                        // Let the server take it before the client's side goes away.
                        tokio::time::sleep(Duration::from_millis(200)).await;
                    }
                    return;
                }
            }
            Mode::CutOn { .. } => {}
        }
        if to.write_all(chunk).await.is_err() {
            return;
        }
    }
}

async fn stale(ctl: &Ctl, born: u64) {
    while ctl.generation.load(Ordering::SeqCst) == born {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
