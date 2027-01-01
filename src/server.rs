//! The web server: accepts connections, serves the router on each, and holds
//! the time limits `axum::serve` has no setting for.
//!
//! A connection waits on its client in four ways, and each has a limit in
//! [`Timeouts`]: for a request to start, for its headers to be complete, for
//! more of its body, and for the client to take more of the response. A
//! request the app is working on, a stream that is quiet for a while and a
//! websocket have none.
//!
//! One timer per connection covers everything but the body, and it is only
//! re-armed when it fires, so a request costs a few atomic writes.

use std::{
    future::Future,
    net::SocketAddr,
    pin::{pin, Pin},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed},
        Arc,
    },
    task::{ready, Context, Poll},
    time::Duration,
};

use axum::{
    body::{Body, Bytes, HttpBody},
    extract::ConnectInfo,
    http::{header, Method, Request, Response, Uri, Version},
    BoxError, Router,
};
use futures_util::TryFutureExt;
use http_body::{Frame, SizeHint};
use hyper::{body::Incoming, service::service_fn};
use hyper_util::{
    rt::{TokioExecutor, TokioIo},
    server::conn::auto::Builder,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::{TcpListener, TcpSocket, TcpStream},
    sync::{watch, OwnedSemaphorePermit, Semaphore},
    time::{sleep_until, Instant, Sleep},
};
use tower::Service;

use crate::config::Timeouts;

/// How many connections may wait to be accepted. The system lowers it to its
/// own limit, `net.core.somaxconn` on Linux. A connection that finds the queue
/// full is tried again by its client after a second.
const BACKLOG: u32 = 65_535;

/// `TcpListener::bind`, which has a queue of 1024, with one of [`BACKLOG`].
pub(crate) async fn listen(address: &str) -> std::io::Result<TcpListener> {
    let mut failed = None;
    for address in tokio::net::lookup_host(address).await? {
        let bound = if address.is_ipv4() {
            TcpSocket::new_v4()
        } else {
            TcpSocket::new_v6()
        }
        .and_then(|socket| {
            #[cfg(unix)]
            socket.set_reuseaddr(true)?;
            socket.bind(address)?;
            socket.listen(BACKLOG)
        });
        match bound {
            Ok(listener) => return Ok(listener),
            Err(err) => failed = Some(err),
        }
    }
    Err(failed.unwrap_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "could not resolve to any address",
        )
    }))
}

/// How long a request may wait for more of its body once the server is
/// stopping. An upload that still makes progress has until the shutdown limit.
const STALLED_AT_SHUTDOWN: Duration = Duration::from_secs(5);

/// How long the rest of a body nobody wants may take to arrive, and how long
/// it may pause: nginx' `lingering_time` and `lingering_timeout`.
const DRAIN: Duration = Duration::from_secs(30);
const DRAIN_STALLED: Duration = Duration::from_secs(5);

/// How long an HTTP/2 client gets to leave after it was told to.
const GOAWAY_GRACE: Duration = Duration::from_secs(5);

/// How long connections get to go away once they are cut off. More is only
/// needed by a handler that blocks its thread.
const CUT_GRACE: Duration = Duration::from_millis(500);

/// What a server allows its clients.
#[derive(Debug, Clone)]
pub struct Limits {
    pub timeouts: Timeouts,
    pub max_connections: Option<usize>,
    pub shutdown: Duration,
}

/// Where the server is in its life; every connection follows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Serving,
    /// Finish the requests in progress, then close.
    Stopping,
    /// The shutdown limit has passed: close now.
    CutOff,
}

/// Serves `app` on `listener` until `signal` resolves, then stops within
/// `limits.shutdown`: new connections are refused, connections without a
/// request are closed, and requests in progress finish while `on_shutdown`
/// runs. What is left at the limit is cut off and logged. A second signal
/// (`force`) cuts it off at once.
pub async fn serve(
    listener: TcpListener,
    app: Router,
    limits: Limits,
    signal: impl Future<Output = ()>,
    on_shutdown: impl Future<Output = ()>,
    force: impl Future<Output = ()>,
) {
    let (phase, _) = watch::channel(Phase::Serving);
    let server = Arc::new(Server {
        app: app.with_state(()),
        timeouts: limits.timeouts,
        epoch: Instant::now(),
        cutting: AtomicBool::new(false),
    });

    tokio::select! {
        () = accept(&listener, &server, &phase, limits.max_connections) => {}
        () = signal => {}
    }
    // Closing the listener is what refuses new connections.
    drop(listener);
    tracing::info!("shutting down...");
    let deadline = sleep_until(Instant::now() + limits.shutdown);
    phase.send_replace(Phase::Stopping);

    let drained = async {
        // The hook is what ends the app's own open streams, so it runs while
        // the connections drain, not before or after.
        tokio::join!(on_shutdown, phase.closed());
    };
    tokio::select! {
        () = drained => return,
        () = deadline => tracing::warn!(
            limit_ms = limits.shutdown.as_millis(),
            connections = phase.receiver_count(),
            "the shutdown limit has passed; closing what is still open"
        ),
        () = force => tracing::warn!(
            connections = phase.receiver_count(),
            "second shutdown signal; closing what is still open"
        ),
    }
    server.cutting.store(true, Relaxed);
    phase.send_replace(Phase::CutOff);
    let _ = tokio::time::timeout(CUT_GRACE, phase.closed()).await;
}

/// Accepts connections for ever.
async fn accept(
    listener: &TcpListener,
    server: &Arc<Server>,
    phase: &watch::Sender<Phase>,
    max_connections: Option<usize>,
) {
    let slots =
        max_connections.map(|max| Arc::new(Semaphore::new(max.min(Semaphore::MAX_PERMITS))));
    loop {
        // At the limit a new connection waits in the listen queue of the
        // operating system, as it does when every Puma thread is busy.
        let slot = match &slots {
            Some(slots) => slots.clone().acquire_owned().await.ok(),
            None => None,
        };
        let (stream, peer) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(err) => {
                accept_failed(&err).await;
                continue;
            }
        };
        // As Puma does. Without it, a body sent after its headers waits for the
        // client to acknowledge them. A connection that refuses is already gone.
        let _ = stream.set_nodelay(true);
        tokio::spawn(serve_connection(
            server.clone(),
            stream,
            peer,
            slot,
            phase.subscribe(),
        ));
    }
}

/// A client that gave up while it waited is its own business. Anything else
/// (no file descriptors left) needs time to clear up.
async fn accept_failed(err: &std::io::Error) {
    use std::io::ErrorKind::{ConnectionAborted, ConnectionRefused, ConnectionReset};
    if matches!(
        err.kind(),
        ConnectionRefused | ConnectionAborted | ConnectionReset
    ) {
        return;
    }
    tracing::error!(%err, "could not accept a connection");
    tokio::time::sleep(Duration::from_secs(1)).await;
}

/// What the connections of one server share.
struct Server {
    app: Router,
    timeouts: Timeouts,
    /// Times are kept as milliseconds since this one, to fit an atomic.
    epoch: Instant,
    /// Set when the shutdown limit has passed: a request dropped from then on
    /// was cut off, not finished.
    cutting: AtomicBool,
}

impl Server {
    /// Now, never zero: zero stands for "not waiting".
    fn now(&self) -> u64 {
        u64::try_from(self.epoch.elapsed().as_millis())
            .unwrap_or(u64::MAX)
            .saturating_add(1)
    }

    fn instant(&self, at: u64) -> Instant {
        self.epoch + Duration::from_millis(at.saturating_sub(1))
    }

    /// The longest a connection may sleep before it looks at its limits
    /// again. A wait that starts while it sleeps cannot end before then.
    fn tick(&self, stopping: bool) -> Option<Duration> {
        if stopping {
            return Some(Duration::from_secs(1));
        }
        let timeouts = &self.timeouts;
        [timeouts.headers(), timeouts.idle(), timeouts.write()]
            .into_iter()
            .flatten()
            .min()
    }
}

/// What one connection is waiting for.
struct Connection {
    server: Arc<Server>,
    /// Requests whose response is not finished yet; more than one is HTTP/2.
    requests: AtomicUsize,
    /// When the wait for the next request, or for the rest of its headers,
    /// started.
    since: AtomicU64,
    /// Whether some of the next request's headers have arrived.
    in_headers: AtomicBool,
    /// How many requests wait for more of their body; more than one is HTTP/2.
    bodies: AtomicUsize,
    /// When the last of these waits started.
    body_since: AtomicU64,
    /// Since when the client takes no data; zero when it does.
    write_since: AtomicU64,
    http2: AtomicBool,
}

impl Connection {
    /// One request less in progress; returns when.
    fn request_done(&self) -> u64 {
        let now = self.server.now();
        self.since.store(now, Relaxed);
        self.in_headers.store(false, Relaxed);
        self.requests.fetch_sub(1, Relaxed);
        now
    }

    /// The wait that ends first and when, or `None` when only the app is
    /// being waited for.
    fn waiting(&self, stopping: bool) -> Option<(&'static str, Instant)> {
        let timeouts = &self.server.timeouts;
        let until = |what, since: u64, limit: Option<Duration>| {
            limit.map(|limit| (what, self.server.instant(since) + limit))
        };
        let write_since = self.write_since.load(Relaxed);
        if write_since != 0 {
            return until("the client takes no data", write_since, timeouts.write());
        }
        let requests = self.requests.load(Relaxed);
        if requests > 0 {
            // While the server runs, the body has its own timer, which gives
            // the handler an error to answer with. A stream that does more
            // than wait for its body keeps the whole connection.
            if stopping && self.bodies.load(Relaxed) >= requests {
                return until(
                    "the request body stopped arriving",
                    self.body_since.load(Relaxed),
                    Some(STALLED_AT_SHUTDOWN),
                );
            }
            return None;
        }
        let since = self.since.load(Relaxed);
        if stopping {
            return until("the server is stopping", since, Some(Duration::ZERO));
        }
        if self.in_headers.load(Relaxed) {
            until("incomplete request headers", since, timeouts.headers())
        } else {
            until("idle", since, timeouts.idle())
        }
    }
}

#[allow(
    clippy::significant_drop_tightening,
    reason = "the connection is held until it closes"
)]
async fn serve_connection(
    server: Arc<Server>,
    stream: TcpStream,
    peer: SocketAddr,
    slot: Option<OwnedSemaphorePermit>,
    mut phase: watch::Receiver<Phase>,
) {
    let connection = Arc::new(Connection {
        requests: AtomicUsize::new(0),
        since: AtomicU64::new(server.now()),
        // A new connection gets the time for headers, not the idle time: it
        // was opened to send a request.
        in_headers: AtomicBool::new(true),
        bodies: AtomicUsize::new(0),
        body_since: AtomicU64::new(0),
        write_since: AtomicU64::new(0),
        http2: AtomicBool::new(false),
        server,
    });
    let io = TokioIo::new(ClientIo {
        stream,
        connection: connection.clone(),
        _slot: slot,
    });
    let service = service_fn(|request| handle(connection.clone(), peer, request));

    // The builder isn't kept while the connection is open.
    let mut http = pin!({
        #[allow(unused_mut)]
        let mut builder = Builder::new(TokioExecutor::new());
        // Websockets over HTTP/2.
        #[cfg(feature = "http2")]
        builder.http2().enable_connect_protocol();
        builder
            .serve_connection_with_upgrades(io, service)
            .into_owned()
    });

    let mut stopping = false;
    let first = connection.server.tick(false);
    let mut timer = pin!(sleep_until(
        Instant::now() + first.unwrap_or(Duration::from_secs(30))
    ));
    let mut limited = first.is_some();
    loop {
        tokio::select! {
            biased;
            result = http.as_mut() => {
                if let Err(err) = result {
                    tracing::trace!(%peer, %err, "connection ended with an error");
                }
                return;
            }
            changed = phase.changed() => {
                if changed.is_err() || *phase.borrow_and_update() == Phase::CutOff {
                    return;
                }
                stopping = true;
                http.as_mut().graceful_shutdown();
            }
            () = timer.as_mut(), if limited => {}
        }

        let now = Instant::now();
        let waiting = connection.waiting(stopping);
        if let Some((reason, until)) = waiting
            && until <= now
        {
            tracing::debug!(%peer, reason, "closing a connection at its time limit");
            if connection.http2.load(Relaxed)
                && connection.write_since.load(Relaxed) == 0
                && connection.requests.load(Relaxed) == 0
            {
                http.as_mut().graceful_shutdown();
                timer.as_mut().reset(now + GOAWAY_GRACE);
                let open = tokio::select! {
                    biased;
                    _ = http.as_mut() => false,
                    () = timer.as_mut() => true,
                };
                // It may have sent a request before it heard.
                if open && connection.requests.load(Relaxed) > 0 {
                    continue;
                }
            }
            return;
        }
        let next = [
            waiting.map(|(_, until)| until),
            connection.server.tick(stopping).map(|tick| now + tick),
        ]
        .into_iter()
        .flatten()
        .min();
        limited = next.is_some();
        if let Some(next) = next {
            timer.as_mut().reset(next);
        }
    }
}

/// Runs one request through the router.
///
/// Not an `async fn`: every open connection keeps the memory of this future,
/// and an `async fn` would hold the request again beside the router's future.
fn handle(
    connection: Arc<Connection>,
    peer: SocketAddr,
    mut request: Request<Incoming>,
) -> impl Future<Output = Result<Response<ResponseBody>, std::convert::Infallible>> {
    let in_progress = InProgress::start(connection, &request);
    let connection = &in_progress.connection;
    request.extensions_mut().insert(ConnectInfo(peer));
    let limit = connection.server.timeouts.body();
    let version = request.version();
    let asks_first = request.headers().contains_key(header::EXPECT);
    let mut app = connection.server.app.clone();
    let request = request.map(|inner| {
        // Most requests have no body: nothing to time.
        if inner.is_end_stream() {
            return Body::empty();
        }
        // A client that waits for `100 Continue` has not sent the body, and
        // over HTTP/2 a refused one does not end the connection.
        let drain = version != Version::HTTP_2 && !asks_first;
        let body = RequestBody {
            inner,
            limit,
            timer: None,
            waiting: false,
            ended: false,
            connection: connection.clone(),
        };
        if drain {
            Body::new(Drained(Some(body)))
        } else {
            Body::new(body)
        }
    });
    app.call(request).map_ok(|response| {
        response.map(|inner| ResponseBody {
            inner,
            _in_progress: in_progress,
        })
    })
}

/// A request from its headers to the end of its response.
struct InProgress {
    connection: Arc<Connection>,
    method: Method,
    uri: Uri,
    started: u64,
}

impl InProgress {
    fn start<B>(connection: Arc<Connection>, request: &Request<B>) -> Self {
        connection.requests.fetch_add(1, Relaxed);
        if request.version() == Version::HTTP_2 {
            connection.http2.store(true, Relaxed);
        }
        Self {
            method: request.method().clone(),
            uri: request.uri().clone(),
            started: connection.server.now(),
            connection,
        }
    }
}

impl Drop for InProgress {
    fn drop(&mut self) {
        let connection = &self.connection;
        let now = connection.request_done();
        if connection.server.cutting.load(Relaxed) {
            // Without the query: it can hold a secret.
            tracing::warn!(
                method = %self.method,
                path = self.uri.path(),
                running_ms = now.saturating_sub(self.started),
                "request cut off by the shutdown"
            );
        }
    }
}

/// A request body that fails when the client sends nothing for too long.
struct RequestBody {
    inner: Incoming,
    limit: Option<Duration>,
    /// Made the first time the body has to be waited for.
    timer: Option<Pin<Box<Sleep>>>,
    waiting: bool,
    /// Whether there is nothing more to read: the last frame or an error came.
    ended: bool,
    connection: Arc<Connection>,
}

impl RequestBody {
    fn stop_waiting(&mut self) {
        if std::mem::take(&mut self.waiting) {
            self.connection.bodies.fetch_sub(1, Relaxed);
        }
    }
}

impl Drop for RequestBody {
    fn drop(&mut self) {
        self.stop_waiting();
    }
}

impl HttpBody for RequestBody {
    type Data = Bytes;
    type Error = BoxError;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, BoxError>>> {
        let this = self.get_mut();
        if let Poll::Ready(frame) = Pin::new(&mut this.inner).poll_frame(cx) {
            this.stop_waiting();
            this.ended = !matches!(frame, Some(Ok(_)));
            return Poll::Ready(frame.map(|frame| frame.map_err(Into::into)));
        }
        let started = !this.waiting;
        if started {
            this.waiting = true;
            this.connection
                .body_since
                .store(this.connection.server.now(), Relaxed);
            this.connection.bodies.fetch_add(1, Relaxed);
        }
        let Some(limit) = this.limit else {
            return Poll::Pending;
        };
        let timer = this
            .timer
            .get_or_insert_with(|| Box::pin(tokio::time::sleep(limit)));
        if started {
            timer.as_mut().reset(Instant::now() + limit);
        }
        ready!(timer.as_mut().poll(cx));
        this.ended = true;
        this.stop_waiting();
        let message = format!("the client sent no data for {} ms", limit.as_millis());
        Poll::Ready(Some(Err(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            message,
        )
        .into())))
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}

/// A request body whose rest is read and thrown away when the app is done with
/// it early, because it is too large or the request is refused. Closing the
/// connection on data that still arrives resets it, and a client that sends
/// all of its body before it reads would never see the answer.
struct Drained(Option<RequestBody>);

impl HttpBody for Drained {
    type Data = Bytes;
    type Error = BoxError;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, BoxError>>> {
        self.get_mut()
            .0
            .as_mut()
            .map_or(Poll::Ready(None), |body| Pin::new(body).poll_frame(cx))
    }

    fn is_end_stream(&self) -> bool {
        self.0.as_ref().is_none_or(HttpBody::is_end_stream)
    }

    fn size_hint(&self) -> SizeHint {
        self.0
            .as_ref()
            .map_or_else(|| SizeHint::with_exact(0), HttpBody::size_hint)
    }
}

impl Drop for Drained {
    fn drop(&mut self) {
        let Some(mut body) = self.0.take() else {
            return;
        };
        if body.ended || body.is_end_stream() {
            return;
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        body.limit = Some(body.limit.map_or(DRAIN_STALLED, |l| l.min(DRAIN_STALLED)));
        body.timer = None;
        body.stop_waiting();
        let draining = Draining::start(&body.connection);
        runtime.spawn(async move {
            let _draining = draining;
            let rest = async {
                while let Some(Ok(_)) =
                    std::future::poll_fn(|cx| Pin::new(&mut body).poll_frame(cx)).await
                {
                }
            };
            let _ = tokio::time::timeout(DRAIN, rest).await;
        });
    }
}

/// Keeps the connection from counting as idle, or as in the headers of its
/// next request, while the rest of a body arrives.
struct Draining(Arc<Connection>);

impl Draining {
    fn start(connection: &Arc<Connection>) -> Self {
        connection.requests.fetch_add(1, Relaxed);
        Self(connection.clone())
    }
}

impl Drop for Draining {
    fn drop(&mut self) {
        self.0.request_done();
    }
}

/// A response body; the request is in progress until it has been sent.
struct ResponseBody {
    inner: Body,
    _in_progress: InProgress,
}

impl HttpBody for ResponseBody {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, axum::Error>>> {
        Pin::new(&mut self.inner).poll_frame(cx)
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}

/// The socket, noting when a request starts to arrive and when the client
/// stops taking data.
struct ClientIo {
    stream: TcpStream,
    connection: Arc<Connection>,
    /// Kept by the socket, not by the task that serves HTTP on it: a
    /// websocket outlives that task and still counts as a connection.
    _slot: Option<OwnedSemaphorePermit>,
}

impl ClientIo {
    fn wrote<T>(&self, result: Poll<T>) -> Poll<T> {
        let since = &self.connection.write_since;
        let blocked = since.load(Relaxed) != 0;
        if blocked != result.is_pending() {
            let since_now = if blocked {
                0
            } else {
                self.connection.server.now()
            };
            since.store(since_now, Relaxed);
        }
        result
    }
}

impl AsyncRead for ClientIo {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        let read = Pin::new(&mut self.stream).poll_read(cx, buf);
        let connection = &self.connection;
        // An idle HTTP/2 client may ping; that is not the start of a request.
        if buf.filled().len() > before
            && !connection.in_headers.load(Relaxed)
            && connection.requests.load(Relaxed) == 0
            && !connection.http2.load(Relaxed)
        {
            connection.since.store(connection.server.now(), Relaxed);
            connection.in_headers.store(true, Relaxed);
        }
        read
    }
}

impl AsyncWrite for ClientIo {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        let result = Pin::new(&mut self.stream).poll_write(cx, buf);
        self.wrote(result)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[std::io::IoSlice<'_>],
    ) -> Poll<std::io::Result<usize>> {
        let result = Pin::new(&mut self.stream).poll_write_vectored(cx, bufs);
        self.wrote(result)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use axum::routing::{get, post};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        sync::oneshot,
        task::JoinHandle,
        time::{sleep, timeout},
    };

    use super::*;

    const LIMIT: u64 = 300;
    /// Well past [`LIMIT`], and still "soon" for a connection that is closed
    /// at it.
    const PAST_LIMIT: Duration = Duration::from_millis(3 * LIMIT);
    /// Longer than any test here should take.
    const NEVER: u64 = 60_000;

    fn patient() -> Limits {
        Limits {
            timeouts: Timeouts {
                headers: NEVER,
                body: NEVER,
                idle: NEVER,
                write: NEVER,
            },
            max_connections: None,
            shutdown: Duration::from_millis(NEVER),
        }
    }

    fn strict() -> Limits {
        Limits {
            timeouts: Timeouts {
                headers: LIMIT,
                body: LIMIT,
                idle: LIMIT,
                write: LIMIT,
            },
            ..patient()
        }
    }

    struct TestServer {
        address: SocketAddr,
        signal: oneshot::Sender<()>,
        running: JoinHandle<()>,
    }

    impl TestServer {
        async fn start(limits: Limits) -> Self {
            let listener = listen("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let (signal, signalled) = oneshot::channel::<()>();
            let running = tokio::spawn(serve(
                listener,
                app(),
                limits,
                async {
                    let _ = signalled.await;
                },
                async {},
                std::future::pending(),
            ));
            Self {
                address,
                signal,
                running,
            }
        }

        async fn connect(&self) -> TcpStream {
            TcpStream::connect(self.address).await.unwrap()
        }

        async fn send(&self, bytes: &str) -> TcpStream {
            let mut client = self.connect().await;
            client.write_all(bytes.as_bytes()).await.unwrap();
            client
        }
    }

    fn app() -> Router {
        Router::new()
            .route("/", get(|| async { "hello" }))
            .route(
                "/slow",
                get(|| async {
                    sleep(PAST_LIMIT).await;
                    "slow"
                }),
            )
            .route("/hang", get(std::future::pending::<()>))
            .route(
                "/after_the_headers",
                get(|| async {
                    Body::from_stream(futures_util::stream::once(async {
                        sleep(Duration::from_millis(1)).await;
                        Ok::<_, std::io::Error>("hello")
                    }))
                }),
            )
            .route(
                "/upload",
                post(|body: Body| async move {
                    match axum::body::to_bytes(body, usize::MAX).await {
                        Ok(bytes) => format!("{} bytes", bytes.len()),
                        Err(err) => format!("failed: {err}"),
                    }
                }),
            )
            .route(
                "/stream",
                get(|| async {
                    Body::from_stream(futures_util::stream::unfold(0, |sent| async move {
                        if sent == 2 {
                            return None;
                        }
                        sleep(PAST_LIMIT).await;
                        Some((Ok::<_, std::io::Error>(format!("event {sent}")), sent + 1))
                    }))
                }),
            )
            .route(
                "/endless",
                get(|| async {
                    Body::from_stream(futures_util::stream::repeat_with(|| {
                        Ok::<_, std::io::Error>(Bytes::from_static(&[0; 64 * 1024]))
                    }))
                }),
            )
            .route("/echo", get(echo))
            .route(
                "/limited",
                post(|_: Bytes| async {}).layer(axum::extract::DefaultBodyLimit::max(1000)),
            )
            .route(
                "/refused",
                post(|| async { axum::http::StatusCode::UNAUTHORIZED }),
            )
    }

    /// What a websocket is to the server: a connection the app took over.
    async fn echo(mut request: axum::extract::Request) -> Response<Body> {
        let upgrade = hyper::upgrade::on(&mut request);
        tokio::spawn(async move {
            let mut io = TokioIo::new(upgrade.await.unwrap());
            let mut byte = [0];
            while io.read_exact(&mut byte).await.is_ok() {
                io.write_all(&byte).await.unwrap();
            }
        });
        Response::builder()
            .status(101)
            .header("connection", "upgrade")
            .header("upgrade", "echo")
            .body(Body::empty())
            .unwrap()
    }

    /// Everything the server sends until it closes the connection, which has
    /// to happen soon.
    async fn until_closed(client: &mut TcpStream) -> String {
        let mut received = Vec::new();
        let mut chunk = [0; 4096];
        loop {
            match timeout(Duration::from_secs(5), client.read(&mut chunk)).await {
                Ok(Ok(0) | Err(_)) => return String::from_utf8_lossy(&received).into_owned(),
                Ok(Ok(n)) => received.extend_from_slice(&chunk[..n]),
                Err(_) => panic!("the server did not close the connection"),
            }
            assert!(received.len() < 64 << 20, "the server keeps sending");
        }
    }

    /// Reads until `text` has arrived.
    async fn until_received(client: &mut TcpStream, text: &str) {
        let mut received = String::new();
        let mut chunk = [0; 4096];
        while !received.contains(text) {
            let n = timeout(Duration::from_secs(5), client.read(&mut chunk))
                .await
                .expect("a response")
                .unwrap();
            assert!(n > 0, "closed after {received:?}");
            received.push_str(&String::from_utf8_lossy(&chunk[..n]));
        }
    }

    const GET: &str = "GET / HTTP/1.1\r\nhost: a\r\n\r\n";

    fn future_size<A, B, C, F>(_: impl Fn(A, B, C) -> F) -> usize {
        size_of::<F>()
    }

    fn task_size<A, B, C, D, E, F>(_: impl Fn(A, B, C, D, E) -> F) -> usize {
        size_of::<F>()
    }

    /// Both stay in memory for as long as a client keeps its connection.
    #[test]
    fn an_open_connection_holds_little_beside_its_buffers() {
        let router = size_of::<axum::routing::future::RouteFuture<std::convert::Infallible>>();
        let held = future_size(handle);
        assert!(
            held <= router + size_of::<InProgress>() + 16,
            "a request takes {held} bytes, of which {router} are the router's"
        );
        let task = task_size(serve_connection);
        // Without HTTP/2, which the tests always have, it is 1.2 KB.
        assert!(task <= 2048, "a connection's task takes {task} bytes");
    }

    #[tokio::test]
    async fn headers_have_a_limit_however_often_a_piece_arrives() {
        let server = TestServer::start(Limits {
            timeouts: Timeouts {
                headers: LIMIT,
                ..patient().timeouts
            },
            ..patient()
        })
        .await;
        let mut client = server.send("GET / HTTP/1.1\r\nhost: a\r\n").await;
        let started = Instant::now();
        while started.elapsed() < 2 * PAST_LIMIT {
            if client.write_all(b"x-a: b\r\n").await.is_err() {
                break;
            }
            sleep(Duration::from_millis(LIMIT / 6)).await;
        }
        assert!(started.elapsed() >= Duration::from_millis(LIMIT));
        assert!(started.elapsed() < 2 * PAST_LIMIT);

        // The same for a connection that never sends anything.
        assert_eq!(until_closed(&mut server.connect().await).await, "");
    }

    /// Without `TCP_NODELAY` a body written after the headers waits until the client
    /// has acknowledged them, which it puts off for 40 ms on Linux. Files are sent
    /// this way.
    #[tokio::test]
    async fn a_body_does_not_wait_for_the_headers_to_be_acknowledged() {
        let server = TestServer::start(patient()).await;
        let mut client = server.connect().await;
        let mut slow = 0;
        // The first ones are acknowledged at once.
        for _ in 0..40 {
            let start = Instant::now();
            client
                .write_all(b"GET /after_the_headers HTTP/1.1\r\nHost: localhost\r\n\r\n")
                .await
                .unwrap();
            until_received(&mut client, "0\r\n\r\n").await;
            slow += u32::from(start.elapsed() > Duration::from_millis(30));
        }
        assert!(slow < 5, "{slow} of 40 answers waited");
    }

    #[tokio::test]
    async fn an_idle_connection_is_closed_and_a_used_one_is_not() {
        let server = TestServer::start(Limits {
            timeouts: Timeouts {
                idle: LIMIT,
                ..patient().timeouts
            },
            ..patient()
        })
        .await;
        let mut client = server.connect().await;
        for _ in 0..6 {
            client.write_all(GET.as_bytes()).await.unwrap();
            until_received(&mut client, "hello").await;
            sleep(Duration::from_millis(LIMIT / 3)).await;
        }
        assert_eq!(until_closed(&mut client).await, "");
    }

    #[tokio::test]
    async fn a_body_that_stops_fails_and_a_slow_one_does_not() {
        let server = TestServer::start(strict()).await;
        let head = "POST /upload HTTP/1.1\r\nhost: a\r\ncontent-length: 12\r\n\r\n";

        let mut stalled = server.send(&format!("{head}abc")).await;
        until_received(&mut stalled, "failed: the client sent no data for 300 ms").await;

        let mut slow = server.send(head).await;
        for _ in 0..12 {
            sleep(Duration::from_millis(LIMIT / 4)).await;
            slow.write_all(b"a").await.unwrap();
        }
        until_received(&mut slow, "12 bytes").await;
    }

    /// A client that sends all of its body before it reads has to get to read
    /// the answer, whoever refused the body and however much of it is left.
    #[tokio::test]
    async fn a_body_nobody_reads_does_not_cut_off_the_answer() {
        const SIZE: usize = 20_000_000;
        let server = TestServer::start(patient()).await;
        for (path, status) in [("/limited", "413"), ("/refused", "401")] {
            let mut client = server
                .send(&format!(
                    "POST {path} HTTP/1.1\r\nhost: a\r\ncontent-length: {SIZE}\r\n\r\n"
                ))
                .await;
            client.write_all(&vec![b'x'; SIZE]).await.expect(path);
            until_received(&mut client, status).await;
            // The connection is as good as after any other request.
            client.write_all(GET.as_bytes()).await.unwrap();
            until_received(&mut client, "hello").await;

            let mut client = server
                .send(&format!(
                    "POST {path} HTTP/1.1\r\nhost: a\r\nconnection: close\r\ncontent-length: \
                     {SIZE}\r\n\r\n"
                ))
                .await;
            client.write_all(&vec![b'x'; SIZE]).await.expect(path);
            assert!(until_closed(&mut client).await.contains(status), "{path}");
        }
    }

    /// The answer does not wait for the body, and a client that asked first
    /// is not told to send it.
    #[tokio::test]
    async fn an_unread_body_does_not_delay_the_answer() {
        let server = TestServer::start(patient()).await;
        let mut client = server
            .send("POST /refused HTTP/1.1\r\nhost: a\r\ncontent-length: 5000\r\n\r\nxx")
            .await;
        until_received(&mut client, "401").await;

        let mut client = server
            .send(
                "POST /refused HTTP/1.1\r\nhost: a\r\nexpect: 100-continue\r\ncontent-length: \
                 5000\r\n\r\n",
            )
            .await;
        assert!(until_closed(&mut client).await.starts_with("HTTP/1.1 401"));
    }

    #[tokio::test]
    async fn the_app_may_take_longer_than_any_limit_on_the_client() {
        let server = TestServer::start(strict()).await;
        let mut slow = server.send("GET /slow HTTP/1.1\r\nhost: a\r\n\r\n").await;
        let mut stream = server.send("GET /stream HTTP/1.1\r\nhost: a\r\n\r\n").await;
        let mut socket = server
            .send("GET /echo HTTP/1.1\r\nhost: a\r\nconnection: upgrade\r\nupgrade: echo\r\n\r\n")
            .await;
        until_received(&mut socket, "101 Switching").await;

        until_received(&mut slow, "slow").await;
        until_received(&mut stream, "event 1").await;
        socket.write_all(b"!").await.unwrap();
        until_received(&mut socket, "!").await;
    }

    #[tokio::test]
    async fn a_client_that_takes_no_data_is_closed() {
        let server = TestServer::start(Limits {
            timeouts: Timeouts {
                write: LIMIT,
                ..patient().timeouts
            },
            ..patient()
        })
        .await;
        let mut client = server
            .send("GET /endless HTTP/1.1\r\nhost: a\r\n\r\n")
            .await;
        sleep(2 * PAST_LIMIT).await;
        // Only what the sockets had buffered is left.
        until_closed(&mut client).await;
    }

    #[tokio::test]
    async fn one_connection_too_many_waits_for_another_to_close() {
        let server = TestServer::start(Limits {
            max_connections: Some(1),
            ..patient()
        })
        .await;
        let mut socket = server
            .send("GET /echo HTTP/1.1\r\nhost: a\r\nconnection: upgrade\r\nupgrade: echo\r\n\r\n")
            .await;
        until_received(&mut socket, "101 Switching").await;

        let mut waiting = server.send(GET).await;
        let early = timeout(Duration::from_millis(LIMIT), waiting.read(&mut [0; 1])).await;
        assert!(early.is_err(), "answered over the limit");

        drop(socket);
        until_received(&mut waiting, "hello").await;
    }

    #[tokio::test]
    async fn shutdown_waits_for_requests_and_not_for_connections() {
        let server = TestServer::start(patient()).await;
        let mut half_sent = server.send("GET / HTTP/1.1\r\nhost: a\r\n").await;
        let mut silent = server.connect().await;
        let mut idle = server.send(GET).await;
        until_received(&mut idle, "hello").await;
        let mut slow = server.send("GET /slow HTTP/1.1\r\nhost: a\r\n\r\n").await;
        sleep(Duration::from_millis(100)).await;

        server.signal.send(()).unwrap();
        for client in [&mut half_sent, &mut silent, &mut idle] {
            assert_eq!(until_closed(client).await, "");
        }
        assert!(TcpStream::connect(server.address).await.is_err());
        assert!(!server.running.is_finished(), "a request is in progress");
        assert!(until_closed(&mut slow).await.ends_with("slow"));
        timeout(PAST_LIMIT, server.running).await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn shutdown_cuts_off_and_logs_what_is_left_at_the_limit() {
        let (log, _logging) = Log::collect();
        let server = TestServer::start(Limits {
            shutdown: Duration::from_millis(LIMIT),
            ..patient()
        })
        .await;
        let mut hanging = server
            .send("GET /hang?token=secret HTTP/1.1\r\nhost: a\r\n\r\n")
            .await;
        sleep(Duration::from_millis(100)).await;

        let started = Instant::now();
        server.signal.send(()).unwrap();
        timeout(PAST_LIMIT, server.running).await.unwrap().unwrap();
        assert!(started.elapsed() >= Duration::from_millis(LIMIT));
        assert_eq!(until_closed(&mut hanging).await, "");

        let log = log.text();
        assert!(log.contains("the shutdown limit has passed"), "{log}");
        assert!(log.contains("connections=1"), "{log}");
        assert!(
            log.contains("request cut off by the shutdown method=GET path=\"/hang\""),
            "{log}"
        );
        assert!(!log.contains("secret"), "{log}");
    }

    #[cfg(feature = "http2")]
    #[tokio::test]
    async fn http2_streams_outlive_the_limits_and_stop_at_shutdown() {
        let server = TestServer::start(strict()).await;
        let connect = || async {
            let io = TokioIo::new(server.connect().await);
            let (sender, connection) =
                hyper::client::conn::http2::handshake(TokioExecutor::new(), io)
                    .await
                    .unwrap();
            (sender, tokio::spawn(connection))
        };
        let get = |path: &str| {
            Request::get(format!("http://a{path}"))
                .body(Body::empty())
                .unwrap()
        };

        let (mut sender, idle) = connect().await;
        let (slow, quick) = tokio::join!(
            sender.clone().send_request(get("/slow")),
            sender.send_request(get("/"))
        );
        assert_eq!(
            (slow.unwrap().status(), quick.unwrap().status()),
            (axum::http::StatusCode::OK, axum::http::StatusCode::OK)
        );
        timeout(Duration::from_secs(5), idle)
            .await
            .expect("an idle connection is closed")
            .unwrap()
            .unwrap();

        let (mut sender, _connection) = connect().await;
        let slow = tokio::spawn(sender.send_request(get("/slow")));
        sleep(Duration::from_millis(100)).await;
        server.signal.send(()).unwrap();
        assert_eq!(slow.await.unwrap().unwrap().status(), 200);
        timeout(Duration::from_secs(5), server.running)
            .await
            .unwrap()
            .unwrap();
    }

    /// As over HTTP/1, but only when nothing else is in progress there.
    #[cfg(feature = "http2")]
    #[tokio::test]
    async fn http2_uploads_that_stopped_do_not_hold_up_shutdown() {
        let server = TestServer::start(patient()).await;
        let io = TokioIo::new(server.connect().await);
        let (sender, connection) = hyper::client::conn::http2::handshake(TokioExecutor::new(), io)
            .await
            .unwrap();
        tokio::spawn(connection);
        let send = |request: Request<Body>| tokio::spawn(sender.clone().send_request(request));
        let stalled = [(); 3].map(|()| {
            let first = futures_util::stream::once(async { Ok::<_, std::io::Error>("abc") });
            let rest = futures_util::stream::pending();
            let body = Body::from_stream(futures_util::StreamExt::chain(first, rest));
            send(Request::post("http://a/upload").body(body).unwrap())
        });
        let slow = send(Request::get("http://a/slow").body(Body::empty()).unwrap());
        sleep(Duration::from_millis(100)).await;

        server.signal.send(()).unwrap();
        assert_eq!(slow.await.unwrap().unwrap().status(), 200);
        timeout(STALLED_AT_SHUTDOWN * 2, server.running)
            .await
            .expect("the uploads held up the shutdown")
            .unwrap();
        for upload in stalled {
            assert!(upload.await.unwrap().is_err());
        }
    }

    #[derive(Clone, Default)]
    pub(crate) struct Log(Arc<std::sync::Mutex<Vec<u8>>>);

    impl Log {
        /// Collects what this thread logs until the guard is dropped.
        pub(crate) fn collect() -> (Self, tracing::subscriber::DefaultGuard) {
            let log = Self::default();
            let subscriber = tracing_subscriber::fmt()
                .with_ansi(false)
                .with_writer(log.clone())
                .finish();
            (log, tracing::subscriber::set_default(subscriber))
        }

        pub(crate) fn text(&self) -> String {
            String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
        }
    }

    impl std::io::Write for Log {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Log {
        type Writer = Self;

        fn make_writer(&'a self) -> Self {
            self.clone()
        }
    }
}
