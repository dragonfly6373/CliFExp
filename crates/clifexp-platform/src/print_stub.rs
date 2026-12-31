use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
#[cfg(unix)]
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::*;

pub(crate) const OP_PRINT_JOB_CODE: u16 = 0x0002;

pub(crate) enum Reply {
    Ipp(Vec<u8>),
    Http(u16, &'static str),
    Drop,
    Hang,
}

#[derive(Clone)]
pub(crate) struct Recorded {
    pub path: String,
    pub msg: IppMessage,
}

type Handler = dyn Fn(&IppMessage) -> Reply + Send + Sync;

pub(crate) struct Stub {
    port: u16,
    requests: Arc<Mutex<Vec<Recorded>>>,
    stop: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
}

pub(crate) fn ipp_response(status: u16, request_id: u32, groups: impl FnOnce(&mut IppEncoder)) -> Vec<u8> {
    let mut enc = IppEncoder::new(status, request_id);
    enc.group(TAG_OPERATION_ATTRIBUTES);
    enc.attr_str(TAG_CHARSET, "attributes-charset", "utf-8");
    enc.attr_str(TAG_NATURAL_LANGUAGE, "attributes-natural-language", "en");
    groups(&mut enc);
    enc.finish(&[])
}

fn read_request<S: Read>(stream: &mut S) -> Option<(String, Vec<u8>)> {
    let mut reader = BufReader::new(stream);
    let mut req_line = String::new();
    reader.read_line(&mut req_line).ok()?;
    let path = req_line.split_whitespace().nth(1).unwrap_or("/").to_owned();
    let mut content_len = 0usize;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        if line == "\r\n" || line == "\n" || line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-length")
        {
            content_len = v.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0u8; content_len];
    reader.read_exact(&mut body).ok()?;
    Some((path, body))
}

fn serve<S: Read + Write>(
    mut stream: S,
    handler: &Handler,
    requests: &Mutex<Vec<Recorded>>,
    stop: &AtomicBool,
) {
    let Some((path, body)) = read_request(&mut stream) else {
        return;
    };
    let Ok(msg) = parse_ipp_message(&body) else {
        return;
    };
    let reply = handler(&msg);
    requests.lock().expect("lock").push(Recorded { path, msg });
    match reply {
        Reply::Ipp(raw) => {
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                raw.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&raw);
            let _ = stream.flush();
        }
        Reply::Http(code, text) => {
            let head = format!("HTTP/1.1 {code} {text}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.flush();
        }
        Reply::Drop => {}
        Reply::Hang => {
            while !stop.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

impl Stub {
    pub(crate) fn tcp(handler: impl Fn(&IppMessage) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind stub");
        let port = listener.local_addr().expect("addr").port();
        listener.set_nonblocking(true).expect("nonblocking");
        let requests: Arc<Mutex<Vec<Recorded>>> = Arc::default();
        let stop: Arc<AtomicBool> = Arc::default();
        let handler: Arc<Handler> = Arc::new(handler);
        let accept = {
            let (requests, stop) = (Arc::clone(&requests), Arc::clone(&stop));
            thread::spawn(move || {
                let mut workers = Vec::new();
                while !stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            let (handler, requests, stop) =
                                (Arc::clone(&handler), Arc::clone(&requests), Arc::clone(&stop));
                            workers.push(thread::spawn(move || serve(stream, &*handler, &requests, &stop)));
                        }
                        Err(_) => thread::sleep(Duration::from_millis(5)),
                    }
                }
                for worker in workers {
                    let _ = worker.join();
                }
            })
        };
        Self {
            port,
            requests,
            stop,
            accept: Some(accept),
        }
    }

    #[cfg(unix)]
    pub(crate) fn unix(path: &Path, handler: impl Fn(&IppMessage) -> Reply + Send + Sync + 'static) -> Self {
        let listener = UnixListener::bind(path).expect("bind unix stub");
        listener.set_nonblocking(true).expect("nonblocking");
        let requests: Arc<Mutex<Vec<Recorded>>> = Arc::default();
        let stop: Arc<AtomicBool> = Arc::default();
        let handler: Arc<Handler> = Arc::new(handler);
        let accept = {
            let (requests, stop) = (Arc::clone(&requests), Arc::clone(&stop));
            thread::spawn(move || {
                let mut workers = Vec::new();
                while !stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            let (handler, requests, stop) =
                                (Arc::clone(&handler), Arc::clone(&requests), Arc::clone(&stop));
                            workers.push(thread::spawn(move || serve(stream, &*handler, &requests, &stop)));
                        }
                        Err(_) => thread::sleep(Duration::from_millis(5)),
                    }
                }
                for worker in workers {
                    let _ = worker.join();
                }
            })
        };
        Self {
            port: 0,
            requests,
            stop,
            accept: Some(accept),
        }
    }

    pub(crate) const fn port(&self) -> u16 {
        self.port
    }

    pub(crate) fn endpoint(&self) -> CupsEndpoint {
        CupsEndpoint::Tcp {
            host: "127.0.0.1".to_owned(),
            port: self.port,
        }
    }

    pub(crate) fn requests(&self) -> Vec<Recorded> {
        self.requests.lock().expect("lock").clone()
    }

    pub(crate) fn count(&self, op: u16) -> usize {
        self.requests().iter().filter(|r| r.msg.code == op).count()
    }

    pub(crate) fn documents(&self) -> usize {
        self.requests()
            .iter()
            .filter(|r| matches!(r.msg.code, OP_PRINT_JOB_CODE | 0x0006) && !r.msg.payload.is_empty())
            .count()
    }
}

impl Drop for Stub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.accept.take() {
            let _ = handle.join();
        }
    }
}
