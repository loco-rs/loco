use axum_test::{TestServer, TestServerConfig};
use tokio::net::TcpSocket;

use crate::app::{AppContext, Hooks};

/// Configuration for making requests in the test server.
pub struct RequestConfig {
    /// Determines whether cookies should be saved for future requests.
    pub save_cookies: bool,
    /// The default content type for all requests.
    pub default_content_type: Option<String>,
    /// The default scheme to use for requests (e.g., "http" or "https").
    pub default_scheme: String,
}

impl Default for RequestConfig {
    fn default() -> Self {
        RequestConfigBuilder::new().build()
    }
}

/// Builder pattern for constructing [`RequestConfig`] instances.
pub struct RequestConfigBuilder {
    save_cookies: bool,
    default_content_type: Option<String>,
    default_scheme: String,
}

impl RequestConfigBuilder {
    /// Creates a new [`RequestConfigBuilder`] with default values.
    #[must_use]
    pub fn new() -> Self {
        Self {
            save_cookies: false,
            default_content_type: Some("application/json".to_string()),
            default_scheme: "http".to_string(),
        }
    }

    /// Sets whether cookies should be saved for future requests.
    #[must_use]
    pub const fn save_cookies(mut self, save: bool) -> Self {
        self.save_cookies = save;
        self
    }

    /// Sets the default content type for requests.
    #[must_use]
    pub fn default_content_type<S: Into<String>>(mut self, content_type: S) -> Self {
        self.default_content_type = Some(content_type.into());
        self
    }

    /// Sets the default scheme to use for requests.
    #[must_use]
    pub fn default_scheme<S: Into<String>>(mut self, scheme: S) -> Self {
        self.default_scheme = scheme.into();
        self
    }

    /// Builds and returns a `RequestConfig` instance.
    #[must_use]
    pub fn build(self) -> RequestConfig {
        RequestConfig {
            save_cookies: self.save_cookies,
            default_content_type: self.default_content_type,
            default_scheme: self.default_scheme,
        }
    }
}

impl Default for RequestConfigBuilder {
    fn default() -> Self {
        Self::new()
    }
}

// Implement the From trait for automatic conversion
impl From<RequestConfig> for TestServerConfig {
    fn from(request_config: RequestConfig) -> Self {
        Self {
            default_content_type: request_config.default_content_type,
            save_cookies: request_config.save_cookies,
            default_scheme: Some(request_config.default_scheme),
            ..Default::default()
        }
    }
}

/// The port on which the test server will run.
pub const TEST_PORT_SERVER: i32 = 5555;

/// The hostname to which the test server binds.
pub const TEST_BINDING_SERVER: &str = "localhost";

/// Constructs and returns the base URL used for the test server.
#[must_use]
pub fn get_base_url_port(port: i32) -> String {
    format!("http://{TEST_BINDING_SERVER}:{port}/")
}

/// Returns a port number that no other call and no other process gets while this process runs.
///
/// On Linux each call opens a socket that never listens and keeps the port until the process ends. A server
/// can listen on the port beside it if it sets `SO_REUSEADDR`, as the listeners of tokio and of the standard
/// library do; one that does not is told that the address is in use. On other systems the port is only
/// free at the time of the call.
///
/// # Panics
///
/// Will panic if binding to test server address fails or if getting the local address fails
pub async fn get_available_port() -> i32 {
    static HELD: std::sync::Mutex<Vec<TcpSocket>> = std::sync::Mutex::new(Vec::new());

    let addr = tokio::net::lookup_host((TEST_BINDING_SERVER, 0))
        .await
        .ok()
        .and_then(|mut addrs| addrs.next())
        .expect("Failed to resolve the test server address");
    let socket = if addr.is_ipv4() {
        TcpSocket::new_v4()
    } else {
        TcpSocket::new_v6()
    }
    .expect("Failed to open a socket");
    // Without it a server could not use the port beside this socket.
    socket
        .set_reuseaddr(true)
        .expect("Failed to share the address");
    socket.bind(addr).expect("Failed to bind to address");
    let port = socket
        .local_addr()
        .expect("Failed to get local address")
        .port();
    if cfg!(target_os = "linux") {
        HELD.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(socket);
    }
    i32::from(port)
}

/// Boots the app with [`boot_test`](super::app::boot_test) and calls `callback`
/// with the test server and the application context. The test's database
/// changes are rolled back when it ends.
///
/// # Panics
/// When the app does not boot.
#[deprecated(
    since = "2.0.0",
    note = "use `boot_test::<App>()` and its `request`; removed in 3.0"
)]
#[allow(clippy::future_not_send)]
pub async fn request<H: Hooks, F, Fut>(callback: F)
where
    F: FnOnce(TestServer, AppContext) -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    let app = super::app::boot_test::<H>().await.unwrap();
    app.serve(callback).await;
}

/// `request` with a custom [`RequestConfig`].
///
/// # Panics
/// When the app does not boot.
#[deprecated(
    since = "2.0.0",
    note = "use `boot_test::<App>().request_config(config)`; removed in 3.0"
)]
#[allow(clippy::future_not_send)]
pub async fn request_with_config<H: Hooks, F, Fut>(config: RequestConfig, callback: F)
where
    F: FnOnce(TestServer, AppContext) -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    let app = super::app::boot_test::<H>()
        .request_config(config)
        .await
        .unwrap();
    app.serve(callback).await;
}
