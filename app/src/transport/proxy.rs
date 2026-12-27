use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::{
    env,
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs},
    time::{Duration, Instant},
};

fn default_address() -> SocketAddr {
    (Ipv4Addr::LOCALHOST, 8787).into()
}

pub fn configured_endpoint() -> (SocketAddr, String) {
    if let Ok(raw) = env::var("RCODEX_PROXY_URL")
        && let Ok(parsed) = url::Url::parse(raw.trim())
        && parsed.scheme() == "http"
        && let Some(host) = parsed.host_str()
    {
        let port = parsed.port().unwrap_or(8787);
        if let Ok(mut addrs) = (host, port).to_socket_addrs()
            && let Some(addr) = addrs.next()
        {
            let prefix = parsed.path().trim_end_matches('/').to_owned();
            return (addr, prefix);
        }
    }
    if let Ok(raw_port) = env::var("RCODEX_PROXY_PORT")
        && let Ok(port) = raw_port.trim().parse::<u16>()
        && port > 0
    {
        return ((Ipv4Addr::LOCALHOST, port).into(), String::new());
    }
    (default_address(), String::new())
}

pub fn proxy_json(path: &str, timeout: Duration) -> Result<Value> {
    let (addr, prefix) = configured_endpoint();
    let full = if prefix.is_empty() {
        path.to_owned()
    } else {
        format!("{prefix}{path}")
    };
    read_json(addr, &full, timeout)
}

pub(super) fn live_base_url(path: &str) -> Option<String> {
    let (addr, prefix) = configured_endpoint();
    let health_path = if prefix.is_empty() {
        "/health".to_owned()
    } else {
        format!("{prefix}/health")
    };
    let health = read_json(addr, &health_path, Duration::from_millis(180)).ok()?;
    (health["ok"] == true).then(|| format!("http://{addr}{path}"))
}

fn read_json(addr: SocketAddr, path: &str, timeout: Duration) -> Result<Value> {
    let suffix = path.rsplit('/').next().unwrap_or(path);
    if !matches!(suffix, "health" | "stats") {
        bail!("Unknown local proxy endpoint");
    }
    let start = Instant::now();
    let remaining = || {
        timeout
            .checked_sub(start.elapsed())
            .filter(|time| !time.is_zero())
            .context("Local proxy deadline elapsed")
    };
    let mut socket = TcpStream::connect_timeout(&addr, remaining()?)?;
    let request = format!("GET {path} HTTP/1.0\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    let mut pending = request.as_bytes();
    while !pending.is_empty() {
        socket.set_write_timeout(Some(remaining()?))?;
        let count = socket.write(pending)?;
        if count == 0 {
            bail!("Local proxy connection closed");
        }
        pending = &pending[count..];
    }
    let mut bytes = Vec::new();
    let mut buffer = [0; 4096];
    loop {
        socket.set_read_timeout(Some(remaining()?))?;
        let count = socket.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        if bytes.len() + count > 64 * 1024 {
            bail!("Local proxy response too large");
        }
        bytes.extend_from_slice(&buffer[..count]);
    }
    let header_end = bytes
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .context("Invalid local proxy response")?;
    let headers = str::from_utf8(&bytes[..header_end])?;
    if headers
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        != Some("200")
    {
        bail!("Local proxy returned an error");
    }
    Ok(serde_json::from_slice(&bytes[header_end + 4..])?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
        thread,
    };

    #[test]
    fn loopback_json_reads_200_and_respects_deadline() {
        let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let addr = server.local_addr().unwrap();
        let worker = thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let mut lines = BufReader::new(&mut stream);
            assert_eq!(
                lines.by_ref().lines().next().unwrap().unwrap(),
                "GET /health HTTP/1.0"
            );
            stream
                .write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 11\r\n\r\n{\"ok\":true}")
                .unwrap();
        });
        let body = read_json(addr, "/health", Duration::from_millis(200)).unwrap();
        assert_eq!(body["ok"], true);
        worker.join().unwrap();

        let held = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let start = Instant::now();
        assert!(
            read_json(
                held.local_addr().unwrap(),
                "/stats",
                Duration::from_millis(30)
            )
            .is_err()
        );
        assert!(start.elapsed() < Duration::from_millis(200));
    }

    #[test]
    fn configured_endpoint_defaults_to_loopback_8787() {
        let (addr, prefix) = configured_endpoint();
        assert_eq!(addr.port(), 8787);
        assert!(prefix.is_empty());
    }
}
