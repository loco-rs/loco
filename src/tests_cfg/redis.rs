use redis::Client;
use std::time::Duration;
use testcontainers::{
    core::{ContainerPort, WaitFor},
    runners::AsyncRunner,
    ContainerAsync, GenericImage,
};

/// Keeps a test Redis server alive; stops it when dropped.
///
/// Holds either the container that serves Redis, or — with
/// `LOCO_TEST_REDIS_SERVER` set — a private `redis-server` child process,
/// which is killed on drop. Each call gets its own server, so tests that
/// `FLUSHALL` cannot disturb each other.
pub struct TestRedis {
    _container: Option<ContainerAsync<GenericImage>>,
    process: Option<std::process::Child>,
    /// Keeps the port of the process; see [`held_port`].
    _port: Option<tokio::net::TcpSocket>,
}

impl Drop for TestRedis {
    fn drop(&mut self) {
        if let Some(child) = self.process.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Sets up an empty Redis server for one test.
///
/// With `LOCO_TEST_REDIS_SERVER` set, this starts a private `redis-server`
/// on a free local port with persistence off and needs no Docker. The value
/// is the binary to run; `1` (or an empty value) means `redis-server` from
/// `PATH`. Otherwise it starts a `redis:7-alpine` container.
///
/// # Returns
///
/// The Redis URL, and a [`TestRedis`] guard. Keep the guard alive for as long
/// as the test uses Redis; dropping it stops the server.
///
/// # Panics
///
/// This function will panic if it fails to start, or connect to, the server.
pub async fn setup_redis_container() -> (String, TestRedis) {
    let (redis_url, guard) = match std::env::var("LOCO_TEST_REDIS_SERVER") {
        Ok(bin) => start_process(&bin),
        Err(_) => start_container().await,
    };

    // Try to ping Redis up to 50 times with 200ms interval
    let client = Client::open(redis_url.clone()).expect("Failed to create Redis client");
    let mut connected = false;
    for _ in 0..50 {
        if let Ok(mut conn) = client.get_multiplexed_async_connection().await
            && redis::cmd("PING")
                .query_async::<()>(&mut conn)
                .await
                .is_ok()
        {
            connected = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(connected, "Failed to connect to Redis at {redis_url}");

    (redis_url, guard)
}

/// A free port, and on Linux the socket that keeps it: it never listens, the server started on
/// the port can, and the kernel gives it to nobody else.
fn held_port() -> (u16, Option<tokio::net::TcpSocket>) {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.set_reuseaddr(true).unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let port = socket.local_addr().unwrap().port();
    // Elsewhere a second socket cannot use the port.
    (port, cfg!(target_os = "linux").then_some(socket))
}

fn start_process(bin: &str) -> (String, TestRedis) {
    let bin = if bin.is_empty() || bin == "1" {
        "redis-server"
    } else {
        bin
    };
    let (port, held) = held_port();
    let child = std::process::Command::new(bin)
        .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
        .args(["--save", "", "--appendonly", "no"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("Failed to start redis-server (LOCO_TEST_REDIS_SERVER)");
    (
        format!("redis://127.0.0.1:{port}"),
        TestRedis {
            _container: None,
            process: Some(child),
            _port: held,
        },
    )
}

async fn start_container() -> (String, TestRedis) {
    let container = GenericImage::new("redis", "7-alpine")
        .with_exposed_port(ContainerPort::Tcp(6379))
        .with_wait_for(WaitFor::message_on_stdout("Ready to accept connections"))
        .start()
        .await
        .expect("Failed to start Redis container");
    let host_port = container
        .get_host_port_ipv4(6379)
        .await
        .expect("Failed to get host port");
    (
        format!("redis://127.0.0.1:{host_port}"),
        TestRedis {
            _container: Some(container),
            process: None,
            _port: None,
        },
    )
}
