//! Exercise the real stdin pipe and HTTP sockets without collecting as root.

use std::{
    fs::File,
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpStream},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;

const TIMEOUT: Duration = Duration::from_secs(8);
const FULL: &str = include_str!("fixtures/full.jsonl");
const LEGACY: &str = include_str!("fixtures/legacy.jsonl");

struct Dashboard {
    child: Child,
    address: SocketAddr,
    diagnostics: Receiver<String>,
}

impl Dashboard {
    fn start(stale_after: u64) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_pumas-web"))
            .args(["--listen", "127.0.0.1:0", "--stale-after"])
            .arg(stale_after.to_string())
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stderr = child.stderr.take().unwrap();
        let (tx, diagnostics) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut dashboard = Self {
            child,
            address: ([127, 0, 0, 1], 0).into(),
            diagnostics,
        };
        dashboard.address = dashboard
            .diagnostic()
            .strip_prefix("Listening on http://")
            .unwrap()
            .parse()
            .unwrap();
        assert_ne!(dashboard.address.port(), 0);
        dashboard
    }

    fn diagnostic(&self) -> String {
        self.diagnostics
            .recv_timeout(TIMEOUT)
            .expect("dashboard diagnostic")
    }

    fn send(&mut self, data: impl AsRef<[u8]>) {
        self.child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(data.as_ref())
            .unwrap();
    }

    fn connect(&self, method: &str, path: &str, host: &str, headers: &str) -> BufReader<TcpStream> {
        let mut tcp = TcpStream::connect_timeout(&self.address, TIMEOUT).unwrap();
        tcp.set_read_timeout(Some(TIMEOUT)).unwrap();
        tcp.set_write_timeout(Some(TIMEOUT)).unwrap();
        // HTTP/1.0 makes the streamed body readable without chunk decoding.
        write!(
            tcp,
            "{method} {path} HTTP/1.0\r\nHost: {host}\r\n{headers}\r\n"
        )
        .unwrap();
        BufReader::new(tcp)
    }

    fn request(&self, method: &str, path: &str, host: &str) -> String {
        let mut response = String::new();
        self.connect(method, path, host, "")
            .read_to_string(&mut response)
            .unwrap();
        response
    }

    fn subscribe(&self, headers: &str) -> BufReader<TcpStream> {
        let mut socket = self.connect("GET", "/api/v1/samples", &self.address.to_string(), headers);
        let mut response = String::new();
        loop {
            let mut line = String::new();
            assert_ne!(socket.read_line(&mut line).unwrap(), 0, "{response}");
            if line == "\r\n" {
                break;
            }
            response.push_str(&line);
        }
        assert!(response.starts_with("HTTP/1.0 200"), "{response}");
        assert!(
            response.contains("content-type: text/event-stream\r\n"),
            "{response}"
        );
        assert!(
            response.contains("cache-control: no-store\r\n"),
            "{response}"
        );
        socket
    }

    fn finish(mut self) {
        drop(self.child.stdin.take());
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                assert!(status.success(), "EOF: {status}");
                return;
            }
            assert!(
                Instant::now() < deadline,
                "dashboard did not exit after EOF"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Dashboard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Event {
    kind: String,
    id: String,
    data: Value,
}

fn next_event(socket: &mut impl BufRead) -> Event {
    let mut event = Event {
        kind: String::new(),
        id: String::new(),
        data: Value::Null,
    };
    let deadline = Instant::now() + TIMEOUT;
    loop {
        assert!(Instant::now() < deadline, "no SSE event before deadline");
        let mut line = String::new();
        assert_ne!(
            socket.read_line(&mut line).unwrap(),
            0,
            "event stream closed"
        );
        let line = line.trim_end_matches(['\r', '\n']);
        if let Some(kind) = line.strip_prefix("event: ") {
            event.kind = kind.into();
        } else if let Some(id) = line.strip_prefix("id: ") {
            event.id = id.into();
        } else if let Some(data) = line.strip_prefix("data: ") {
            event.data = serde_json::from_str(data).unwrap();
        } else if line.is_empty() && !event.kind.is_empty() {
            return event;
        }
    }
}

#[test]
fn serves_embedded_assets_under_the_local_address() {
    let dashboard = Dashboard::start(5);
    let host = format!("localhost:{}", dashboard.address.port());
    for (path, mime, content) in [
        ("/", "text/html", "Live monitor"),
        ("/app.js", "text/javascript", "new EventSource"),
        ("/style.css", "text/css", "light-dark("),
        ("/icon.svg", "image/svg+xml", "<svg"),
    ] {
        let response = dashboard.request("GET", path, &host);
        assert!(response.starts_with("HTTP/1.0 200"), "{response}");
        assert!(response.contains(&format!("content-type: {mime}")));
        assert!(response.contains("content-security-policy: default-src 'none'"));
        assert!(response.contains(content));
    }
    assert!(
        dashboard
            .request("POST", "/api/v1/samples", &host)
            .starts_with("HTTP/1.0 405")
    );
    assert!(
        dashboard
            .request("GET", "/missing", &host)
            .starts_with("HTTP/1.0 404")
    );
    assert!(
        dashboard
            .request("GET", "/api/v1/samples", "unrelated.example")
            .starts_with("HTTP/1.0 403")
    );
    dashboard.finish();
}

#[test]
fn sends_full_and_legacy_samples_and_replays_the_latest_id() {
    let mut dashboard = Dashboard::start(30);
    let mut browser = dashboard.subscribe("");
    assert_eq!(next_event(&mut browser).kind, "waiting");
    dashboard.send(FULL);
    let full = next_event(&mut browser);
    assert_eq!(full.kind, "sample");
    assert!(!full.id.is_empty());
    assert!(full.data["received_at_ms"].as_u64().unwrap() > 0);
    assert_eq!(
        full.data["sample"],
        serde_json::from_str::<Value>(FULL).unwrap()
    );

    dashboard.send(LEGACY);
    let legacy = next_event(&mut browser);
    assert_eq!(legacy.kind, "sample");
    assert_ne!(legacy.id, full.id);
    let sample = &legacy.data["sample"];
    assert!(sample.get("vm_stat").is_none());
    assert_eq!(sample["soc"]["cpu_brand_name"], "Apple M2 Max");
    assert_eq!(sample["metrics"]["p_clusters"].as_array().unwrap().len(), 2);
    let package_watts = sample["metrics"]["consumption"]["package_w"]
        .as_f64()
        .unwrap();
    assert!((package_watts - 0.040_656).abs() < 1e-6);
    let mut resumed = dashboard.subscribe(&format!("Last-Event-ID: {}\r\n", legacy.id));
    let replay = next_event(&mut resumed);
    assert_eq!(replay.id, legacy.id);
    assert_eq!(replay.data, legacy.data);
    // EOF must stop the process even with two live SSE responses.
    dashboard.finish();
}

#[test]
fn marks_stale_without_refreshing_on_bad_input_and_recovers() {
    let mut dashboard = Dashboard::start(1);
    let mut browser = dashboard.subscribe("");
    assert_eq!(next_event(&mut browser).kind, "waiting");
    dashboard.send(vec![b'x'; 1024 * 1024 + 128]);
    dashboard.send(b"\n");
    assert!(
        dashboard
            .diagnostic()
            .contains("oversized JSONL record on line 1")
    );
    dashboard.send(FULL);
    let full = next_event(&mut browser);
    assert_eq!(full.kind, "sample");
    dashboard.send(b"\xff\n");
    assert!(
        dashboard
            .diagnostic()
            .contains("invalid Pumas JSONL record on line 3")
    );
    assert_eq!(next_event(&mut browser).kind, "stale");
    dashboard.send(LEGACY);
    let recovered = next_event(&mut browser);
    assert_eq!(recovered.kind, "sample");
    assert_ne!(recovered.id, full.id);
    dashboard.finish();
}

#[test]
fn limits_open_feeds_without_blocking_stdin_or_assets() {
    let mut dashboard = Dashboard::start(30);
    let mut readers: Vec<_> = (0..16).map(|_| dashboard.subscribe("")).collect();
    let address = dashboard.address.to_string();
    assert!(
        dashboard
            .request("GET", "/api/v1/samples", &address)
            .starts_with("HTTP/1.0 503")
    );
    assert!(
        dashboard
            .request("GET", "/", &address)
            .starts_with("HTTP/1.0 200")
    );
    // Leave most clients unread while pushing many records through the pipe.
    let mut sample = serde_json::from_str::<Value>(FULL).unwrap();
    sample["soc"]["cpu_brand_name"] = Value::String("x".repeat(32 * 1024));
    let large = format!("{sample}\n");
    for _ in 0..64 {
        dashboard.send(&large);
    }
    dashboard.send(LEGACY);
    let active = readers.last_mut().unwrap();
    assert_eq!(next_event(active).kind, "waiting");
    loop {
        let event = next_event(active);
        assert_eq!(event.kind, "sample");
        if event.data["sample"].get("vm_stat").is_none() {
            assert!(event.id.ends_with(":65"));
            break;
        }
    }
    dashboard.finish();
}

#[test]
fn reports_stdin_io_failure() {
    let directory = File::open(".").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_pumas-web"))
        .args(["--listen", "127.0.0.1:0"])
        .stdin(Stdio::from(directory))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("could not read JSONL from stdin"));
}
