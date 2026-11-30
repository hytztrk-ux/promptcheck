//! Shared helpers for integration tests: a tiny HTTP server on 127.0.0.1
//! that imitates the OpenAI-compatible, Anthropic and Gemini API shapes,
//! and helpers to run the real binary. No test needs the internet.

#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    pub path: String,
    /// Header names in lower case.
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or(Value::Null)
    }

    pub fn shape(&self) -> Shape {
        if self.path.ends_with("/chat/completions") {
            Shape::OpenAi
        } else if self.path.ends_with("/v1/messages") {
            Shape::Anthropic
        } else if self.path.contains(":generateContent") {
            Shape::Gemini
        } else {
            Shape::Unknown
        }
    }

    /// The model the request asks for.
    pub fn model(&self) -> String {
        match self.shape() {
            Shape::Gemini => self
                .path
                .rsplit('/')
                .next()
                .unwrap_or("")
                .trim_end_matches(":generateContent")
                .to_owned(),
            _ => self.json()["model"].as_str().unwrap_or("").to_owned(),
        }
    }

    /// Text of the last user message, whatever the shape.
    pub fn last_user_text(&self) -> String {
        let body = self.json();
        let list = match self.shape() {
            Shape::Gemini => body["contents"].as_array().cloned().unwrap_or_default(),
            _ => body["messages"].as_array().cloned().unwrap_or_default(),
        };
        list.iter()
            .rev()
            .find(|m| m["role"] == "user")
            .map(|m| match self.shape() {
                Shape::Gemini => m["parts"][0]["text"].as_str().unwrap_or("").to_owned(),
                _ => m["content"].as_str().unwrap_or("").to_owned(),
            })
            .unwrap_or_default()
    }

    /// The system prompt, whatever the shape.
    pub fn system_text(&self) -> String {
        let body = self.json();
        match self.shape() {
            Shape::OpenAi => body["messages"]
                .as_array()
                .and_then(|l| l.iter().find(|m| m["role"] == "system"))
                .and_then(|m| m["content"].as_str())
                .unwrap_or("")
                .to_owned(),
            Shape::Anthropic => body["system"].as_str().unwrap_or("").to_owned(),
            Shape::Gemini => body["systemInstruction"]["parts"][0]["text"]
                .as_str()
                .unwrap_or("")
                .to_owned(),
            Shape::Unknown => String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    OpenAi,
    Anthropic,
    Gemini,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub delay: Duration,
}

impl Reply {
    pub fn json(status: u16, body: Value) -> Reply {
        Reply {
            status,
            headers: Vec::new(),
            body: body.to_string(),
            delay: Duration::ZERO,
        }
    }

    pub fn raw(status: u16, body: &str) -> Reply {
        Reply {
            status,
            headers: Vec::new(),
            body: body.to_owned(),
            delay: Duration::ZERO,
        }
    }

    pub fn header(mut self, k: &str, v: &str) -> Reply {
        self.headers.push((k.to_owned(), v.to_owned()));
        self
    }

    pub fn delay(mut self, d: Duration) -> Reply {
        self.delay = d;
        self
    }

    /// A successful answer in the shape the request used, with usage.
    pub fn answer(req: &Request, text: &str) -> Reply {
        Self::answer_with_usage(req, text, Some((12, 5)))
    }

    pub fn answer_with_usage(req: &Request, text: &str, usage: Option<(u64, u64)>) -> Reply {
        let body = match req.shape() {
            Shape::Anthropic => {
                let mut b = json!({
                    "id": "msg_mock", "type": "message", "role": "assistant",
                    "content": [{"type": "text", "text": text}],
                    "stop_reason": "end_turn"
                });
                if let Some((i, o)) = usage {
                    b["usage"] = json!({"input_tokens": i, "output_tokens": o});
                }
                b
            }
            Shape::Gemini => {
                let mut b = json!({
                    "candidates": [{"content": {"role": "model", "parts": [{"text": text}]},
                                    "finishReason": "STOP"}]
                });
                if let Some((i, o)) = usage {
                    b["usageMetadata"] = json!({"promptTokenCount": i, "candidatesTokenCount": o,
                                                "totalTokenCount": i + o});
                }
                b
            }
            _ => {
                let mut b = json!({
                    "id": "chatcmpl-mock", "object": "chat.completion",
                    "choices": [{"index": 0, "message": {"role": "assistant", "content": text},
                                 "finish_reason": "stop"}]
                });
                if let Some((i, o)) = usage {
                    b["usage"] = json!({"prompt_tokens": i, "completion_tokens": o,
                                        "total_tokens": i + o});
                }
                b
            }
        };
        Reply::json(200, body)
    }

    /// An API error in the shape the request used.
    pub fn api_error(req: &Request, status: u16, message: &str) -> Reply {
        let body = match req.shape() {
            Shape::Anthropic => {
                json!({"type": "error", "error": {"type": "error", "message": message}})
            }
            Shape::Gemini => {
                json!({"error": {"code": status, "message": message, "status": "ERROR"}})
            }
            _ => json!({"error": {"message": message, "type": "error", "code": status}}),
        };
        Reply::json(status, body)
    }
}

type Handler = dyn Fn(&Request) -> Reply + Send + Sync + 'static;

pub struct MockServer {
    pub addr: SocketAddr,
    requests: Arc<Mutex<Vec<Request>>>,
    in_flight: Arc<AtomicUsize>,
    max_in_flight: Arc<AtomicUsize>,
}

impl MockServer {
    pub fn start(handler: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> MockServer {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handler: Arc<Handler> = Arc::new(handler);
        let requests = Arc::new(Mutex::new(Vec::new()));
        let in_flight = Arc::new(AtomicUsize::new(0));
        let max_in_flight = Arc::new(AtomicUsize::new(0));
        let (reqs, inf, maxf) = (requests.clone(), in_flight.clone(), max_in_flight.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let (handler, reqs, inf, maxf) =
                    (handler.clone(), reqs.clone(), inf.clone(), maxf.clone());
                std::thread::spawn(move || {
                    serve(stream, &*handler, &reqs, &inf, &maxf);
                });
            }
        });
        MockServer {
            addr,
            requests,
            in_flight,
            max_in_flight,
        }
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.addr)
    }

    pub fn requests(&self) -> Vec<Request> {
        self.requests.lock().unwrap().clone()
    }

    pub fn count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }

    pub fn max_in_flight(&self) -> usize {
        self.max_in_flight.load(Ordering::SeqCst)
    }
}

fn serve(
    stream: TcpStream,
    handler: &Handler,
    reqs: &Mutex<Vec<Request>>,
    in_flight: &AtomicUsize,
    max_in_flight: &AtomicUsize,
) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() || line.is_empty() {
        return;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_owned();
    let path = parts.next().unwrap_or("").to_owned();
    let mut headers = Vec::new();
    let mut length = 0usize;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).is_err() {
            return;
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            let k = k.trim().to_ascii_lowercase();
            let v = v.trim().to_owned();
            if k == "content-length" {
                length = v.parse().unwrap_or(0);
            }
            headers.push((k, v));
        }
    }
    let mut body = vec![0u8; length];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    let req = Request {
        method,
        path,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    };
    reqs.lock().unwrap().push(req.clone());
    let now = in_flight.fetch_add(1, Ordering::SeqCst) + 1;
    max_in_flight.fetch_max(now, Ordering::SeqCst);
    let reply = handler(&req);
    if !reply.delay.is_zero() {
        std::thread::sleep(reply.delay);
    }
    in_flight.fetch_sub(1, Ordering::SeqCst);
    let mut out = stream;
    let mut head = format!(
        "HTTP/1.1 {} Mock\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        reply.status,
        reply.body.len()
    );
    for (k, v) in &reply.headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    let _ = out.write_all(head.as_bytes());
    let _ = out.write_all(reply.body.as_bytes());
    let _ = out.flush();
}

/// A mock that answers from a function of the last user message, in the
/// right shape for whichever API the request used.
pub fn echo_server(f: impl Fn(&str) -> String + Send + Sync + 'static) -> MockServer {
    MockServer::start(move |req| {
        let text = f(&req.last_user_text());
        Reply::answer(req, &text)
    })
}

pub fn promptcheck() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_promptcheck"));
    for v in [
        "PROMPTCHECK_CONFIG",
        "PROMPTCHECK_LANG",
        "LC_ALL",
        "LC_MESSAGES",
        "LANG",
    ] {
        c.env_remove(v);
    }
    c.env("NO_COLOR", "1");
    c
}

/// A temporary directory with a `promptcheck.toml`.
pub struct Project {
    pub dir: tempfile::TempDir,
}

impl Project {
    pub fn new(config: &str) -> Project {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("promptcheck.toml"), config).unwrap();
        Project { dir }
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    pub fn file(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    pub fn run(&self, args: &[&str]) -> Out {
        self.run_env(args, &[])
    }

    pub fn run_env(&self, args: &[&str], env: &[(&str, &str)]) -> Out {
        let mut c = promptcheck();
        c.args(args).current_dir(self.dir.path());
        for (k, v) in env {
            c.env(k, v);
        }
        Out(c.output().unwrap())
    }
}

pub struct Out(pub Output);

impl Out {
    pub fn code(&self) -> i32 {
        self.0.status.code().unwrap_or(-1)
    }
    pub fn stdout(&self) -> String {
        String::from_utf8_lossy(&self.0.stdout).into_owned()
    }
    pub fn stderr(&self) -> String {
        String::from_utf8_lossy(&self.0.stderr).into_owned()
    }
    pub fn all(&self) -> String {
        format!("{}{}", self.stdout(), self.stderr())
    }
}

impl std::fmt::Debug for Out {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "exit {}\n--- stdout\n{}\n--- stderr\n{}",
            self.code(),
            self.stdout(),
            self.stderr()
        )
    }
}

/// Provider + model block for one API shape pointing at a mock server.
pub fn provider_block(name: &str, kind: &str, base_url: &str, key: Option<&str>) -> String {
    let key = key
        .map(|k| format!("api_key = \"{k}\"\n"))
        .unwrap_or_default();
    format!(
        "[[provider]]\nname = \"{name}\"\ntype = \"{kind}\"\nbase_url = \"{base_url}\"\n{key}\n\
         [[model]]\nname = \"{name}\"\nprovider = \"{name}\"\nmodel = \"mock-{name}\"\n\n"
    )
}

/// Fast retry settings for tests.
pub const FAST_DEFAULTS: &str =
    "[defaults]\nretries = 2\nretry_delay = \"10ms\"\ntimeout = \"5s\"\n\n";
