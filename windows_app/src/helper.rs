//! Supervised Python helper process (`scripts/hue-lights.py`) for Maprisma Lights on Windows.

use std::io::{BufRead, BufReader, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::model::Snapshot;
use crate::runtime::RuntimePaths;

enum HelperMsg {
    Send(Value),
    Shutdown,
}

pub struct HelperHandle {
    tx: Sender<HelperMsg>,
    worker: Option<thread::JoinHandle<()>>,
}

impl HelperHandle {
    pub fn send(&self, cmd: Value) {
        let _ = self.tx.send(HelperMsg::Send(cmd));
    }

    pub fn background_sender(&self) -> Box<dyn Fn(Value) + Send + Sync> {
        let tx = self.tx.clone();
        Box::new(move |cmd| {
            let _ = tx.send(HelperMsg::Send(cmd));
        })
    }

    pub fn shutdown(mut self) {
        let _ = self.tx.send(HelperMsg::Shutdown);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

impl Drop for HelperHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(HelperMsg::Shutdown);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

pub fn spawn_helper(
    shared: Arc<Mutex<Snapshot>>,
    runtime_error: Arc<Mutex<Option<String>>>,
    on_update: Box<dyn Fn() + Send + Sync + 'static>,
    initial_open: bool,
) -> HelperHandle {
    let (tx, rx) = mpsc::channel::<HelperMsg>();
    let cb = Arc::new(on_update);

    let worker = thread::Builder::new()
        .name("hue-helper-supervisor".to_string())
        .spawn(move || supervisor_loop(rx, shared, runtime_error, cb, initial_open))
        .expect("failed to spawn helper supervisor");

    HelperHandle {
        tx,
        worker: Some(worker),
    }
}

fn supervisor_loop(
    rx: Receiver<HelperMsg>,
    shared: Arc<Mutex<Snapshot>>,
    runtime_error: Arc<Mutex<Option<String>>>,
    on_update: Arc<Box<dyn Fn() + Send + Sync + 'static>>,
    initial_open: bool,
) {
    let mut panel_open = initial_open;
    let mut backoff_ms = 500u64;

    loop {
        let paths = match RuntimePaths::discover() {
            Ok(p) => {
                if let Ok(mut e) = runtime_error.lock() {
                    *e = None;
                }
                p
            }
            Err(err) => {
                if let Ok(mut e) = runtime_error.lock() {
                    *e = Some(err);
                }
                on_update();
                if wait_for_shutdown_or_delay(&rx, Duration::from_millis(2500)) {
                    return;
                }
                continue;
            }
        };

        let (mut child, job) = match paths.spawn_helper() {
            Ok(pair) => pair,
            Err(err) => {
                if let Ok(mut e) = runtime_error.lock() {
                    *e = Some(err);
                }
                on_update();
                if wait_for_shutdown_or_delay(&rx, Duration::from_millis(backoff_ms)) {
                    return;
                }
                backoff_ms = (backoff_ms * 2).min(8000);
                continue;
            }
        };

        backoff_ms = 500;
        let Some(mut stdin) = child.stdin.take() else {
            let _ = child.kill();
            let _ = child.wait();
            drop(job);
            continue;
        };
        let Some(stdout) = child.stdout.take() else {
            drop(stdin);
            let _ = child.kill();
            let _ = child.wait();
            drop(job);
            continue;
        };

        // Drain stale non-open/closed commands queued while no helper was alive.
        while let Ok(msg) = rx.try_recv() {
            match msg {
                HelperMsg::Shutdown => {
                    drop(stdin);
                    let _ = child.kill();
                    let _ = child.wait();
                    drop(job);
                    return;
                }
                HelperMsg::Send(v) => {
                    if v.get("cmd").and_then(Value::as_str) == Some("open") {
                        panel_open = true;
                    } else if v.get("cmd").and_then(Value::as_str) == Some("closed") {
                        panel_open = false;
                    }
                }
            }
        }

        if panel_open {
            let _ = write_json_line(&mut stdin, &json!({"cmd": "open"}));
        }

        let (eof_tx, eof_rx) = mpsc::channel::<()>();
        let shared_r = Arc::clone(&shared);
        let runtime_err_r = Arc::clone(&runtime_error);
        let cb_r = Arc::clone(&on_update);

        let reader_thread = thread::Builder::new()
            .name("hue-helper-stdout".to_string())
            .spawn(move || {
                let mut reader = BufReader::with_capacity(65536, stdout);
                let mut buf = Vec::with_capacity(65536);
                loop {
                    buf.clear();
                    // Read bounded line (up to 8 MiB per snapshot).
                    let Ok(n) = read_bounded_line(&mut reader, &mut buf, 8 * 1024 * 1024) else {
                        break;
                    };
                    if n == 0 {
                        break;
                    }
                    let Ok(text) = std::str::from_utf8(&buf) else {
                        continue;
                    };
                    let trimmed = text.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if let Ok(snap) = serde_json::from_str::<Snapshot>(trimmed) {
                        if let Ok(mut g) = shared_r.lock() {
                            *g = snap;
                        }
                        if let Ok(mut re) = runtime_err_r.lock() {
                            *re = None;
                        }
                        cb_r();
                    }
                }
                let _ = eof_tx.send(());
            })
            .ok();

        let mut shutdown = false;
        loop {
            if eof_rx.try_recv().is_ok() {
                break;
            }
            match rx.recv_timeout(Duration::from_millis(80)) {
                Ok(HelperMsg::Shutdown) => {
                    shutdown = true;
                    break;
                }
                Ok(HelperMsg::Send(cmd)) => {
                    if cmd.get("cmd").and_then(Value::as_str) == Some("open") {
                        panel_open = true;
                    } else if cmd.get("cmd").and_then(Value::as_str) == Some("closed") {
                        panel_open = false;
                    }
                    if write_json_line(&mut stdin, &cmd).is_err() {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    shutdown = true;
                    break;
                }
            }
        }

        // Orderly EOF shutdown, bounded wait, then forced kill + Job drop.
        drop(stdin);
        let wait_deadline = Instant::now() + Duration::from_millis(if shutdown { 1200 } else { 250 });
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < wait_deadline => thread::sleep(Duration::from_millis(25)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
            }
        }
        if let Some(h) = reader_thread {
            let _ = h.join();
        }
        drop(job);

        if shutdown {
            return;
        }
        if wait_for_shutdown_or_delay(&rx, Duration::from_millis(backoff_ms)) {
            return;
        }
        backoff_ms = (backoff_ms * 2).min(5000);
    }
}

fn wait_for_shutdown_or_delay(rx: &Receiver<HelperMsg>, delay: Duration) -> bool {
    let deadline = Instant::now() + delay;
    loop {
        let now = Instant::now();
        if now >= deadline {
            return false;
        }
        match rx.recv_timeout(deadline - now) {
            Ok(HelperMsg::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => return true,
            Ok(HelperMsg::Send(_)) | Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
}

fn write_json_line(stdin: &mut impl Write, val: &Value) -> std::io::Result<()> {
    let line = serde_json::to_string(val).map_err(std::io::Error::other)?;
    stdin.write_all(line.as_bytes())?;
    stdin.write_all(b"\n")?;
    stdin.flush()
}

fn read_bounded_line(
    reader: &mut BufReader<std::process::ChildStdout>,
    buf: &mut Vec<u8>,
    limit: usize,
) -> std::io::Result<usize> {
    let mut total = 0usize;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok(total);
        }
        if let Some(nl) = available.iter().position(|&b| b == b'\n') {
            let take = nl + 1;
            if buf.len() + take <= limit {
                buf.extend_from_slice(&available[..take]);
                total += take;
            } else {
                buf.clear();
            }
            reader.consume(take);
            return Ok(total.max(1));
        }
        let len = available.len();
        if buf.len() + len <= limit {
            buf.extend_from_slice(available);
            total += len;
        } else {
            // Line exceeds limit: drain remainder until newline and discard.
            buf.clear();
        }
        reader.consume(len);
    }
}
