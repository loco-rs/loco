//! A Redis server for one test: a private `redis-server` child process when
//! `LOCO_TEST_REDIS_SERVER` is set (no Docker), a container otherwise. Mirrors
//! `loco_rs::tests_cfg::redis`, which only exists in the crate's own unit tests.
use std::time::Duration;

use testcontainers::{
    core::{ContainerPort, WaitFor},
    runners::AsyncRunner,
    ContainerAsync, GenericImage,
};

/// Keeps the server alive; stops it when dropped.
pub struct TestRedis {
    _container: Option<ContainerAsync<GenericImage>>,
    process: Option<std::process::Child>,
}

impl Drop for TestRedis {
    fn drop(&mut self) {
        if let Some(child) = self.process.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Starts an empty Redis server and returns its URL with the guard that owns it.
pub async fn start() -> (String, TestRedis) {
    let (url, guard) = if let Ok(bin) = std::env::var("LOCO_TEST_REDIS_SERVER") {
        let bin = if bin.is_empty() || bin == "1" {
            "redis-server".to_string()
        } else {
            bin
        };
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .expect("free port")
            .port();
        let child = std::process::Command::new(bin)
            .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
            .args(["--save", "", "--appendonly", "no"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("start redis-server");
        (
            format!("redis://127.0.0.1:{port}"),
            TestRedis {
                _container: None,
                process: Some(child),
            },
        )
    } else {
        let container = GenericImage::new("redis", "7-alpine")
            .with_exposed_port(ContainerPort::Tcp(6379))
            .with_wait_for(WaitFor::message_on_stdout("Ready to accept connections"))
            .start()
            .await
            .expect("start redis");
        let port = container
            .get_host_port_ipv4(6379)
            .await
            .expect("redis port");
        (
            format!("redis://127.0.0.1:{port}"),
            TestRedis {
                _container: Some(container),
                process: None,
            },
        )
    };
    let client = bb8_redis::redis::Client::open(url.as_str()).expect("redis client");
    for _ in 0..50 {
        if let Ok(mut conn) = client.get_multiplexed_async_connection().await
            && bb8_redis::redis::cmd("PING")
                .query_async::<()>(&mut conn)
                .await
                .is_ok()
        {
            return (url, guard);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    panic!("redis at {url} did not answer PING");
}
