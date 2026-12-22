//! A blocking WebSocket client for `GET /v1/socket` that keeps every server frame it
//! reads, so the envelope scenario can check them against the schema.

use serde_json::{Value, json};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use tungstenite::client::IntoClientRequest;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

pub struct Socket {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    /// Every frame read, in order.
    pub seen: Vec<Value>,
}

impl Socket {
    pub fn connect(url: &str, token: &str) -> Result<Socket, String> {
        let mut req = url
            .into_client_request()
            .map_err(|e| format!("socket URL {url}: {e}"))?;
        req.headers_mut().insert(
            "Authorization",
            format!("Bearer {token}")
                .parse()
                .map_err(|e| format!("bad token header: {e}"))?,
        );
        let (ws, _) = tungstenite::connect(req).map_err(|e| format!("socket {url}: {e}"))?;
        Ok(Socket {
            ws,
            seen: Vec::new(),
        })
    }

    fn set_timeout(&mut self, t: Duration) {
        let t = Some(t.max(Duration::from_millis(10)));
        let _ = match self.ws.get_mut() {
            MaybeTlsStream::Plain(s) => s.set_read_timeout(t),
            MaybeTlsStream::Rustls(s) => s.sock.set_read_timeout(t),
            _ => Ok(()),
        };
    }

    pub fn send(&mut self, frame: &Value) -> Result<(), String> {
        self.ws
            .send(Message::text(frame.to_string()))
            .map_err(|e| format!("socket send: {e}"))
    }

    /// Send a raw text frame, which need not be JSON.
    pub fn send_raw(&mut self, text: &str) -> Result<(), String> {
        self.ws
            .send(Message::text(text.to_owned()))
            .map_err(|e| format!("socket send: {e}"))
    }

    /// The next JSON frame, or `None` once `timeout` passes with nothing.
    pub fn recv(&mut self, timeout: Duration) -> Result<Option<Value>, String> {
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            self.set_timeout(left);
            match self.ws.read() {
                Ok(Message::Text(text)) => {
                    let value: Value = serde_json::from_str(text.as_str())
                        .map_err(|e| format!("a server frame is not JSON ({e}): {text}"))?;
                    self.seen.push(value.clone());
                    return Ok(Some(value));
                }
                Ok(Message::Binary(_)) => {
                    return Err("the server sent a binary frame".into());
                }
                Ok(Message::Close(frame)) => {
                    return Err(format!("the server closed the socket: {frame:?}"));
                }
                Ok(_) => continue,
                Err(tungstenite::Error::Io(e))
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    return Ok(None);
                }
                Err(e) => return Err(format!("socket read: {e}")),
            }
        }
    }

    /// Read until `pred` matches a frame, or `timeout` passes. Frames before it are kept
    /// in `seen` and returned.
    pub fn until(
        &mut self,
        timeout: Duration,
        pred: impl Fn(&Value) -> bool,
    ) -> Result<(Vec<Value>, Option<Value>), String> {
        let deadline = Instant::now() + timeout;
        let mut before = Vec::new();
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.recv(left)? {
                None => return Ok((before, None)),
                Some(f) if pred(&f) => return Ok((before, Some(f))),
                Some(f) => before.push(f),
            }
        }
    }

    /// `subscribe`, then every frame up to `subscribed` for that room.
    pub fn subscribe(
        &mut self,
        room: &str,
        after: Option<i64>,
        timeout: Duration,
    ) -> Result<(Vec<Value>, Option<Value>), String> {
        let mut frame = json!({ "op": "subscribe", "room": room });
        if let Some(after) = after {
            frame["after"] = json!(after);
        }
        self.send(&frame)?;
        self.until(timeout, |f| {
            f["op"] == "error" || (f["op"] == "subscribed" && f["room"] == room)
        })
    }

    pub fn close(mut self) -> Vec<Value> {
        let _ = self.ws.close(None);
        let _ = self.ws.flush();
        std::mem::take(&mut self.seen)
    }
}

/// The `seq`s of the `event` frames for `room`, in order.
pub fn event_seqs(frames: &[Value], room: &str) -> Vec<i64> {
    frames
        .iter()
        .filter(|f| f["op"] == "event" && f["message"]["room"] == room)
        .filter_map(|f| f["message"]["seq"].as_i64())
        .collect()
}
