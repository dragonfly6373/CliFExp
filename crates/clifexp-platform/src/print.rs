use std::fmt::Write as _;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const NO_PRINT_SERVICE: &str = "no print service (portal or CUPS)";
pub const MAX_COPIES: u32 = 999;

const DEFAULT_CUPS_PORT: u16 = 631;
const ENCRYPTED_PORT: u16 = 443;

pub const ENCRYPTION_UNSUPPORTED: &str =
    "Encrypted CUPS connections are not supported. Add the printer to local CUPS instead.";
pub const INVALID_CUPS_ENCRYPTION: &str = "CUPS_ENCRYPTION is not valid text";
pub const INVALID_CUPS_SERVER: &str = "CUPS_SERVER is not a valid CUPS address";

const IPP_VERSION_MAJOR: u8 = 1;
const IPP_VERSION_MINOR: u8 = 1;

const OP_CREATE_JOB: u16 = 0x0005;
const OP_SEND_DOCUMENT: u16 = 0x0006;
const OP_CANCEL_JOB: u16 = 0x0008;
const OP_GET_JOB_ATTRIBUTES: u16 = 0x0009;
const OP_CUPS_GET_DEFAULT: u16 = 0x4001;
const OP_CUPS_GET_PRINTERS: u16 = 0x4002;

const STATUS_OK_MAX: u16 = 0x00FF;
const STATUS_NOT_FOUND: u16 = 0x0406;

const JOB_PENDING: i32 = 3;
const JOB_HELD: i32 = 4;
const JOB_PROCESSING: i32 = 5;
const JOB_STOPPED: i32 = 6;
const JOB_CANCELED: i32 = 7;
const JOB_ABORTED: i32 = 8;
const JOB_COMPLETED: i32 = 9;

const TAG_OPERATION_ATTRIBUTES: u8 = 0x01;
const TAG_JOB_ATTRIBUTES: u8 = 0x02;
const TAG_END_OF_ATTRIBUTES: u8 = 0x03;
const TAG_PRINTER_ATTRIBUTES: u8 = 0x04;

const TAG_INTEGER: u8 = 0x21;
const TAG_BOOLEAN: u8 = 0x22;
const TAG_ENUM: u8 = 0x23;
const TAG_RANGE_OF_INTEGER: u8 = 0x33;
#[cfg(test)]
const TAG_TEXT_WITHOUT_LANGUAGE: u8 = 0x41;
const TAG_NAME_WITHOUT_LANGUAGE: u8 = 0x42;
const TAG_KEYWORD: u8 = 0x44;
const TAG_URI: u8 = 0x45;
const TAG_CHARSET: u8 = 0x47;
const TAG_NATURAL_LANGUAGE: u8 = 0x48;
const TAG_MIME_MEDIA_TYPE: u8 = 0x49;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrintBackendKind {
    Portal,
    Cups,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PrinterState {
    Idle,
    Processing,
    Stopped,
    #[default]
    Unknown,
}

impl PrinterState {
    #[must_use]
    pub const fn from_ipp(value: i32) -> Self {
        match value {
            3 => Self::Idle,
            4 => Self::Processing,
            5 => Self::Stopped,
            _ => Self::Unknown,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Processing => "busy",
            Self::Stopped => "stopped",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrinterInfo {
    pub name: String,
    pub info: String,
    pub is_default: bool,
    pub accepting_jobs: bool,
    pub state: PrinterState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrinterList {
    pub printers: Vec<PrinterInfo>,
    pub host: String,
    pub endpoint: Option<CupsEndpoint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRange {
    pub start: u32,
    pub end: u32,
}

pub fn parse_page_ranges(spec: &str) -> Result<Vec<PageRange>, String> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let mut ranges = Vec::new();
    for part in trimmed.split(',') {
        let item = part.trim();
        if item.is_empty() {
            return Err("invalid page range: empty item".to_owned());
        }
        if let Some((left, right)) = item.split_once('-') {
            let start = parse_page_num(left.trim(), item)?;
            let end = parse_page_num(right.trim(), item)?;
            if end < start {
                return Err(format!("invalid page range '{item}': start exceeds end"));
            }
            ranges.push(PageRange { start, end });
        } else {
            let page = parse_page_num(item, item)?;
            ranges.push(PageRange {
                start: page,
                end: page,
            });
        }
    }
    Ok(ranges)
}

fn parse_page_num(text: &str, context: &str) -> Result<u32, String> {
    let value = text
        .parse::<u32>()
        .map_err(|_| format!("invalid page range '{context}'"))?;
    if value == 0 {
        return Err(format!("invalid page range '{context}': pages start at 1"));
    }
    if i32::try_from(value).is_err() {
        return Err(format!("invalid page range '{context}': page number too large"));
    }
    Ok(value)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintJobOptions {
    pub printer: String,
    pub copies: u32,
    pub page_ranges: Vec<PageRange>,
    pub endpoint: Option<CupsEndpoint>,
}

impl PrintJobOptions {
    #[must_use]
    pub fn single_copy(printer: impl Into<String>) -> Self {
        Self {
            printer: printer.into(),
            copies: 1,
            page_ranges: Vec::new(),
            endpoint: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrintOutcome {
    Submitted {
        printer: Option<String>,
        job_id: Option<u32>,
        host: Option<String>,
    },
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrintError {
    Unavailable(String),
    PortalUnavailable(String),
    Failed(String),
    Uncertain { job_id: u32, message: String },
}

impl PrintError {
    #[must_use]
    pub fn uncertain(job_id: u32) -> Self {
        Self::Uncertain {
            job_id,
            message: format!("Job {job_id} may have printed. Check the queue before retrying"),
        }
    }

    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            Self::Unavailable(msg)
            | Self::PortalUnavailable(msg)
            | Self::Failed(msg)
            | Self::Uncertain { message: msg, .. } => msg,
        }
    }
}

pub trait PrintService: Send + Sync + 'static {
    fn availability(&self) -> Result<PrintBackendKind, String>;
    fn list_printers(&self) -> Result<PrinterList, PrintError>;
    fn print_via_portal(&self, path: &Path, title: &str) -> Result<PrintOutcome, PrintError>;
    fn print_via_cups(
        &self,
        path: &Path,
        title: &str,
        options: &PrintJobOptions,
    ) -> Result<PrintOutcome, PrintError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CupsEndpoint {
    Unix(PathBuf),
    Tcp { host: String, port: u16 },
}

impl CupsEndpoint {
    #[must_use]
    pub fn is_remote_tcp(&self) -> bool {
        matches!(self, Self::Tcp { host, .. } if !is_loopback_host(host))
    }

    #[must_use]
    pub fn host_header(&self) -> String {
        match self {
            Self::Unix(_) => "localhost".to_owned(),
            Self::Tcp { host, port } => {
                if *port == DEFAULT_CUPS_PORT {
                    host.clone()
                } else if host.contains(':') {
                    format!("[{host}]:{port}")
                } else {
                    format!("{host}:{port}")
                }
            }
        }
    }

    #[must_use]
    pub fn printer_uri(&self, printer: &str) -> String {
        let encoded = encode_uri_segment(printer);
        match self {
            Self::Unix(_) => format!("ipp://localhost:{DEFAULT_CUPS_PORT}/printers/{encoded}"),
            Self::Tcp { host, port } => {
                if host.contains(':') {
                    format!("ipp://[{host}]:{port}/printers/{encoded}")
                } else {
                    format!("ipp://{host}:{port}/printers/{encoded}")
                }
            }
        }
    }

    #[must_use]
    pub fn display_host(&self) -> String {
        match self {
            Self::Unix(_) => local_hostname(),
            Self::Tcp { host, port } => {
                if is_loopback_host(host) {
                    local_hostname()
                } else if *port == DEFAULT_CUPS_PORT {
                    format!("{host}, not encrypted")
                } else {
                    format!("{host}:{port}, not encrypted")
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CupsServer {
    pub endpoints: Vec<CupsEndpoint>,
    pub user: Option<String>,
}

impl CupsServer {
    pub fn from_env() -> Result<Self, String> {
        Self::resolve_os(
            std::env::var_os("CUPS_SERVER").as_deref(),
            std::env::var_os("CUPS_ENCRYPTION").as_deref(),
        )
    }

    pub fn resolve_os(
        cups_server: Option<&std::ffi::OsStr>,
        cups_encryption: Option<&std::ffi::OsStr>,
    ) -> Result<Self, String> {
        let server_text = match cups_server {
            Some(value) => Some(value.to_str().ok_or_else(|| INVALID_CUPS_SERVER.to_owned())?),
            None => None,
        };
        match cups_encryption.map(std::ffi::OsStr::to_str) {
            Some(None) => {
                let server = Self::resolve(server_text, None)?;
                if server.endpoints.iter().any(CupsEndpoint::is_remote_tcp) {
                    return Err(INVALID_CUPS_ENCRYPTION.to_owned());
                }
                Ok(server)
            }
            Some(Some(value)) => Self::resolve(server_text, Some(value)),
            None => Self::resolve(server_text, None),
        }
    }

    pub fn resolve(cups_server: Option<&str>, cups_encryption: Option<&str>) -> Result<Self, String> {
        let server = match cups_server.map(str::trim).filter(|value| !value.is_empty()) {
            Some(spec) => Self::parse(spec)?,
            None => Self::default_local(),
        };
        let encryption_demanded = cups_encryption.is_some_and(|value| {
            let value = value.trim();
            value.eq_ignore_ascii_case("required") || value.eq_ignore_ascii_case("always")
        });
        if encryption_demanded && server.endpoints.iter().any(CupsEndpoint::is_remote_tcp) {
            return Err(ENCRYPTION_UNSUPPORTED.to_owned());
        }
        Ok(server)
    }

    #[must_use]
    pub fn default_local() -> Self {
        let mut endpoints = default_unix_sockets();
        endpoints.push(CupsEndpoint::Tcp {
            host: "localhost".to_owned(),
            port: DEFAULT_CUPS_PORT,
        });
        Self {
            endpoints,
            user: current_user(),
        }
    }

    #[must_use]
    pub fn from_tcp(host: impl Into<String>, port: u16) -> Self {
        Self {
            endpoints: vec![CupsEndpoint::Tcp {
                host: host.into(),
                port,
            }],
            user: current_user(),
        }
    }

    pub fn parse(spec: &str) -> Result<Self, String> {
        let invalid = || INVALID_CUPS_SERVER.to_owned();
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return Err(invalid());
        }
        if trimmed.starts_with('/') {
            return Ok(Self {
                endpoints: vec![CupsEndpoint::Unix(PathBuf::from(trimmed))],
                user: current_user(),
            });
        }
        let rest = match trimmed.split_once("://") {
            Some((scheme, rest)) => {
                if scheme.eq_ignore_ascii_case("ipps") || scheme.eq_ignore_ascii_case("https") {
                    return Err(ENCRYPTION_UNSUPPORTED.to_owned());
                }
                if !scheme.eq_ignore_ascii_case("ipp") && !scheme.eq_ignore_ascii_case("http") {
                    return Err(invalid());
                }
                rest
            }
            None => trimmed,
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        let (user, host_port) = match authority.rsplit_once('@') {
            Some((credentials, hp)) => {
                let name = credentials.split(':').next().unwrap_or("");
                (
                    if name.is_empty() {
                        current_user()
                    } else {
                        Some(name.to_owned())
                    },
                    hp,
                )
            }
            None => (current_user(), authority),
        };
        let (host, port) = parse_host_port(host_port).ok_or_else(invalid)?;
        if port == ENCRYPTED_PORT {
            return Err(ENCRYPTION_UNSUPPORTED.to_owned());
        }
        Ok(Self {
            endpoints: vec![CupsEndpoint::Tcp { host, port }],
            user,
        })
    }
}

#[cfg(unix)]
fn default_unix_sockets() -> Vec<CupsEndpoint> {
    distinct_unix_sockets(&[
        PathBuf::from("/run/cups/cups.sock"),
        PathBuf::from("/var/run/cups/cups.sock"),
    ])
}

#[cfg(not(unix))]
fn default_unix_sockets() -> Vec<CupsEndpoint> {
    Vec::new()
}

#[cfg(unix)]
fn distinct_unix_sockets(candidates: &[PathBuf]) -> Vec<CupsEndpoint> {
    let mut seen: Vec<PathBuf> = Vec::new();
    let mut endpoints = Vec::new();
    for candidate in candidates {
        if !candidate.exists() {
            continue;
        }
        let canonical = fs::canonicalize(candidate).unwrap_or_else(|_| candidate.clone());
        if seen.contains(&canonical) {
            continue;
        }
        seen.push(canonical);
        endpoints.push(CupsEndpoint::Unix(candidate.clone()));
    }
    endpoints
}

fn valid_host_name(host: &str) -> bool {
    !host.is_empty()
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_'))
}

fn parse_host_port(input: &str) -> Option<(String, u16)> {
    if let Some(rest) = input.strip_prefix('[') {
        let (host, tail) = rest.split_once(']')?;
        host.split('%').next()?.parse::<std::net::Ipv6Addr>().ok()?;
        let port = if tail.is_empty() {
            DEFAULT_CUPS_PORT
        } else {
            tail.strip_prefix(':')?
                .parse::<u16>()
                .ok()
                .filter(|port| *port != 0)?
        };
        return Some((host.to_owned(), port));
    }
    if input.parse::<std::net::Ipv6Addr>().is_ok() {
        return Some((input.to_owned(), DEFAULT_CUPS_PORT));
    }
    let (host, port) = match input.rsplit_once(':') {
        Some((host, port_str)) => (host, port_str.parse::<u16>().ok().filter(|port| *port != 0)?),
        None => (input, DEFAULT_CUPS_PORT),
    };
    valid_host_name(host).then(|| (host.to_owned(), port))
}

fn is_loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .split('%')
            .next()
            .and_then(|addr| addr.parse::<std::net::IpAddr>().ok())
            .is_some_and(|addr| addr.is_loopback())
}

fn current_user() -> Option<String> {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .ok()
        .filter(|s| !s.trim().is_empty())
}

#[must_use]
pub fn local_hostname() -> String {
    for path in ["/proc/sys/kernel/hostname", "/etc/hostname"] {
        if let Ok(raw) = fs::read_to_string(path) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        }
    }
    for key in ["HOSTNAME", "COMPUTERNAME"] {
        if let Ok(val) = std::env::var(key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        }
    }
    "localhost".to_owned()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrintTimeouts {
    pub probe: Duration,
    pub request: Duration,
    pub reconcile: Duration,
}

const DEFAULT_TIMEOUTS: PrintTimeouts = PrintTimeouts {
    probe: Duration::from_secs(2),
    request: Duration::from_secs(15),
    reconcile: Duration::from_secs(6),
};

impl Default for PrintTimeouts {
    fn default() -> Self {
        DEFAULT_TIMEOUTS
    }
}

#[derive(Debug, Clone)]
enum ServerSource {
    Environment,
    Fixed(Result<CupsServer, String>),
}

#[derive(Debug, Clone)]
pub struct CupsPrintClient {
    source: ServerSource,
    timeouts: PrintTimeouts,
}

impl Default for CupsPrintClient {
    fn default() -> Self {
        Self::from_env()
    }
}

struct SendFailure {
    text: String,
    explicit_ipp: bool,
}

struct JobSnapshot {
    state: i32,
    reasons: Vec<String>,
    documents: Option<i32>,
}

enum JobVerdict {
    Accepted,
    Empty,
    Dead(&'static str),
    Unknown,
}

fn classify_job(snapshot: &JobSnapshot) -> JobVerdict {
    match snapshot.state {
        JOB_PENDING | JOB_PROCESSING | JOB_STOPPED | JOB_COMPLETED => JobVerdict::Accepted,
        JOB_HELD => {
            let incoming = snapshot.reasons.iter().any(|reason| reason == "job-incoming");
            match snapshot.documents {
                Some(0) => JobVerdict::Empty,
                _ if incoming => JobVerdict::Empty,
                Some(count) if count > 0 => JobVerdict::Accepted,
                _ => JobVerdict::Unknown,
            }
        }
        JOB_CANCELED => JobVerdict::Dead("canceled"),
        JOB_ABORTED => JobVerdict::Dead("aborted"),
        _ => JobVerdict::Unknown,
    }
}

struct JobContext<'a> {
    endpoint: &'a CupsEndpoint,
    resource: String,
    printer_uri: String,
    user: Option<&'a str>,
    job_id: u32,
}

impl CupsPrintClient {
    #[must_use]
    pub const fn from_env() -> Self {
        Self {
            source: ServerSource::Environment,
            timeouts: DEFAULT_TIMEOUTS,
        }
    }

    #[must_use]
    pub const fn with_server(server: CupsServer) -> Self {
        Self {
            source: ServerSource::Fixed(Ok(server)),
            timeouts: DEFAULT_TIMEOUTS,
        }
    }

    #[must_use]
    pub fn from_values(cups_server: Option<&str>, cups_encryption: Option<&str>) -> Self {
        Self {
            source: ServerSource::Fixed(CupsServer::resolve(cups_server, cups_encryption)),
            timeouts: PrintTimeouts::default(),
        }
    }

    #[must_use]
    pub const fn with_timeouts(mut self, timeouts: PrintTimeouts) -> Self {
        self.timeouts = timeouts;
        self
    }

    fn resolve_server(&self) -> Result<CupsServer, String> {
        match &self.source {
            ServerSource::Environment => CupsServer::from_env(),
            ServerSource::Fixed(server) => server.clone(),
        }
    }

    fn probe(&self, server: &CupsServer) -> Result<(IppMessage, CupsEndpoint), PrintError> {
        let request = build_get_printers_request(1);
        let mut failure: Option<String> = None;
        for endpoint in &server.endpoints {
            match call_ipp(endpoint, "/", &request, self.timeouts.probe) {
                Ok(msg) if msg.code <= STATUS_OK_MAX || msg.code == STATUS_NOT_FOUND => {
                    return Ok((msg, endpoint.clone()));
                }
                Ok(msg) => {
                    failure.get_or_insert_with(|| {
                        format!(
                            "CUPS Get-Printers failed (0x{:04x}): {}",
                            msg.code,
                            ipp_status_message(&msg)
                        )
                    });
                }
                Err(CallError::Http(text)) => {
                    failure.get_or_insert(text);
                }
                Err(_) => {}
            }
        }
        Err(failure.map_or_else(
            || PrintError::Unavailable(NO_PRINT_SERVICE.to_owned()),
            PrintError::Failed,
        ))
    }

    fn fetch_job(&self, ctx: &JobContext<'_>, deadline: Instant) -> Option<JobSnapshot> {
        let timeout = remaining(deadline)?;
        let request = build_job_request(OP_GET_JOB_ATTRIBUTES, 3, ctx, true);
        let msg = call_ipp(ctx.endpoint, &ctx.resource, &request, timeout).ok()?;
        if msg.code > STATUS_OK_MAX {
            return None;
        }
        let group = msg.groups.iter().find(|g| g.tag == TAG_JOB_ATTRIBUTES)?;
        Some(JobSnapshot {
            state: group.first_i32("job-state")?,
            reasons: group.all_strs("job-state-reasons"),
            documents: group.first_i32("number-of-documents"),
        })
    }

    fn cancel_job(&self, ctx: &JobContext<'_>, deadline: Instant) -> bool {
        let Some(timeout) = remaining(deadline) else {
            return false;
        };
        let request = build_job_request(OP_CANCEL_JOB, 4, ctx, false);
        call_ipp(ctx.endpoint, &ctx.resource, &request, timeout).is_ok_and(|msg| msg.code <= STATUS_OK_MAX)
    }

    fn reconcile(
        &self,
        ctx: &JobContext<'_>,
        printer: &str,
        failure: &SendFailure,
    ) -> Result<PrintOutcome, PrintError> {
        let deadline = Instant::now() + self.timeouts.reconcile;
        let uncertain = || PrintError::uncertain(ctx.job_id);
        let not_printed = || PrintError::Failed(format!("Not printed: {}", failure.text));
        let Some(snapshot) = self.fetch_job(ctx, deadline) else {
            return Err(uncertain());
        };
        match classify_job(&snapshot) {
            JobVerdict::Accepted if !failure.explicit_ipp => Ok(PrintOutcome::Submitted {
                printer: Some(printer.to_owned()),
                job_id: Some(ctx.job_id),
                host: Some(ctx.endpoint.display_host()),
            }),
            JobVerdict::Accepted | JobVerdict::Empty => {
                if !self.cancel_job(ctx, deadline) {
                    return Err(uncertain());
                }
                match self.fetch_job(ctx, deadline) {
                    Some(after) if proves_not_printed(&after) => Err(not_printed()),
                    _ => Err(uncertain()),
                }
            }
            JobVerdict::Dead(_) if !proves_not_printed(&snapshot) => Err(uncertain()),
            JobVerdict::Dead(word) => {
                let reasons = if snapshot.reasons.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", snapshot.reasons.join(", "))
                };
                Err(PrintError::Failed(format!(
                    "Not printed: job {} was {word}{reasons}. {}",
                    ctx.job_id, failure.text
                )))
            }
            JobVerdict::Unknown => Err(uncertain()),
        }
    }
}

fn proves_not_printed(snapshot: &JobSnapshot) -> bool {
    match snapshot.documents {
        Some(count) => count <= 0,
        None => {
            matches!(snapshot.state, JOB_CANCELED | JOB_ABORTED)
                && snapshot.reasons.iter().any(|reason| reason == "job-incoming")
        }
    }
}

fn reply_job_state_word(msg: &IppMessage) -> Option<&'static str> {
    let state = msg
        .groups
        .iter()
        .filter(|g| g.tag == TAG_JOB_ATTRIBUTES)
        .find_map(|g| g.first_i32("job-state"))?;
    match state {
        JOB_CANCELED => Some("canceled"),
        JOB_ABORTED => Some("aborted"),
        _ => None,
    }
}

fn remaining(deadline: Instant) -> Option<Duration> {
    let left = deadline.saturating_duration_since(Instant::now());
    (!left.is_zero()).then_some(left)
}

impl PrintService for CupsPrintClient {
    fn availability(&self) -> Result<PrintBackendKind, String> {
        let server = self.resolve_server()?;
        match self.probe(&server) {
            Ok(_) => Ok(PrintBackendKind::Cups),
            Err(err) => Err(err.message().to_owned()),
        }
    }

    fn list_printers(&self) -> Result<PrinterList, PrintError> {
        let server = self.resolve_server().map_err(PrintError::Unavailable)?;
        let (printers_msg, endpoint) = self.probe(&server)?;
        if printers_msg.code == STATUS_NOT_FOUND {
            return Ok(PrinterList {
                printers: Vec::new(),
                host: endpoint.display_host(),
                endpoint: Some(endpoint),
            });
        }

        let default_name = query_default_printer(&endpoint, self.timeouts.probe);
        let mut printers = extract_printers(&printers_msg, default_name.as_deref());
        printers.sort_by(|a, b| {
            b.is_default
                .cmp(&a.is_default)
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(PrinterList {
            printers,
            host: endpoint.display_host(),
            endpoint: Some(endpoint),
        })
    }

    fn print_via_portal(&self, _path: &Path, _title: &str) -> Result<PrintOutcome, PrintError> {
        Err(PrintError::PortalUnavailable(NO_PRINT_SERVICE.to_owned()))
    }

    fn print_via_cups(
        &self,
        path: &Path,
        title: &str,
        options: &PrintJobOptions,
    ) -> Result<PrintOutcome, PrintError> {
        let printer = options.printer.trim();
        if printer.is_empty() {
            return Err(PrintError::Failed("no printer selected".to_owned()));
        }
        if options.copies == 0 || options.copies > MAX_COPIES {
            return Err(PrintError::Failed(format!(
                "copies must be between 1 and {MAX_COPIES}"
            )));
        }
        let server = self.resolve_server().map_err(PrintError::Unavailable)?;
        let pdf_bytes = fs::read(path).map_err(|err| PrintError::Failed(format!("read PDF: {err}")))?;
        let endpoint = match &options.endpoint {
            Some(endpoint) => endpoint.clone(),
            None => self.probe(&server)?.1,
        };
        let user = server.user.as_deref();
        let printer_uri = endpoint.printer_uri(printer);
        let resource = format!("/printers/{}", encode_uri_segment(printer));

        let create = build_create_job_request(2, &printer_uri, user, title, options);
        let created = call_ipp(&endpoint, &resource, &create, self.timeouts.request)
            .map_err(|err| PrintError::Failed(err.text()))?;
        if created.code > STATUS_OK_MAX {
            return Err(PrintError::Failed(format!(
                "CUPS Create-Job failed (0x{:04x}): {}",
                created.code,
                ipp_status_message(&created)
            )));
        }
        let job_id = created
            .groups
            .iter()
            .filter(|g| g.tag == TAG_JOB_ATTRIBUTES)
            .find_map(|g| g.first_i32("job-id"))
            .and_then(|v| u32::try_from(v).ok())
            .ok_or_else(|| PrintError::Failed("CUPS did not return a job number".to_owned()))?;

        let ctx = JobContext {
            endpoint: &endpoint,
            resource,
            printer_uri,
            user,
            job_id,
        };
        let send = build_send_document_request(3, &ctx, &pdf_bytes);
        let failure = match call_ipp(&endpoint, &ctx.resource, &send, self.timeouts.request) {
            Ok(msg) if msg.code <= STATUS_OK_MAX => match reply_job_state_word(&msg) {
                None => {
                    return Ok(PrintOutcome::Submitted {
                        printer: Some(printer.to_owned()),
                        job_id: Some(job_id),
                        host: Some(endpoint.display_host()),
                    });
                }
                Some(word) => SendFailure {
                    text: format!("CUPS answered Send-Document for a job that is {word}"),
                    explicit_ipp: false,
                },
            },
            Ok(msg) => SendFailure {
                text: format!(
                    "CUPS Send-Document failed (0x{:04x}): {}",
                    msg.code,
                    ipp_status_message(&msg)
                ),
                explicit_ipp: true,
            },
            Err(err) => SendFailure {
                text: err.text(),
                explicit_ipp: false,
            },
        };
        self.reconcile(&ctx, printer, &failure)
    }
}

fn query_default_printer(endpoint: &CupsEndpoint, timeout: Duration) -> Option<String> {
    let req = build_get_default_request(2);
    let msg = call_ipp(endpoint, "/", &req, timeout).ok()?;
    if msg.code > STATUS_OK_MAX {
        return None;
    }
    msg.groups
        .iter()
        .filter(|g| g.tag == TAG_PRINTER_ATTRIBUTES)
        .find_map(|g| g.first_str("printer-name").map(str::to_owned))
}

fn extract_printers(msg: &IppMessage, default_name: Option<&str>) -> Vec<PrinterInfo> {
    let mut out = Vec::new();
    for group in &msg.groups {
        if group.tag != TAG_PRINTER_ATTRIBUTES {
            continue;
        }
        let Some(name) = group.first_str("printer-name") else {
            continue;
        };
        let info = group.first_str("printer-info").unwrap_or("").to_owned();
        let state = group
            .first_i32("printer-state")
            .map_or(PrinterState::Unknown, PrinterState::from_ipp);
        let accepting_jobs = group.first_bool("printer-is-accepting-jobs").unwrap_or(true);
        let is_default = default_name.is_some_and(|def| def == name);
        out.push(PrinterInfo {
            name: name.to_owned(),
            info,
            is_default,
            accepting_jobs,
            state,
        });
    }
    out
}

fn ipp_status_message(msg: &IppMessage) -> String {
    msg.groups
        .iter()
        .filter(|g| g.tag == TAG_OPERATION_ATTRIBUTES)
        .find_map(|g| g.first_str("status-message").map(str::to_owned))
        .unwrap_or_else(|| "request rejected".to_owned())
}

fn encode_uri_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

struct IppEncoder {
    buf: Vec<u8>,
}

impl IppEncoder {
    fn new(operation_id: u16, request_id: u32) -> Self {
        let mut buf = Vec::with_capacity(256);
        buf.push(IPP_VERSION_MAJOR);
        buf.push(IPP_VERSION_MINOR);
        buf.extend_from_slice(&operation_id.to_be_bytes());
        buf.extend_from_slice(&request_id.to_be_bytes());
        Self { buf }
    }

    fn group(&mut self, tag: u8) {
        self.buf.push(tag);
    }

    fn attr_bytes(&mut self, value_tag: u8, name: &str, value: &[u8]) {
        self.buf.push(value_tag);
        let name_len = u16::try_from(name.len()).unwrap_or(u16::MAX);
        self.buf.extend_from_slice(&name_len.to_be_bytes());
        self.buf
            .extend_from_slice(&name.as_bytes()[..usize::from(name_len)]);
        let value_len = u16::try_from(value.len()).unwrap_or(u16::MAX);
        self.buf.extend_from_slice(&value_len.to_be_bytes());
        self.buf.extend_from_slice(&value[..usize::from(value_len)]);
    }

    fn attr_str(&mut self, value_tag: u8, name: &str, value: &str) {
        self.attr_bytes(value_tag, name, value.as_bytes());
    }

    fn attr_i32(&mut self, value_tag: u8, name: &str, value: i32) {
        self.attr_bytes(value_tag, name, &value.to_be_bytes());
    }

    fn attr_range(&mut self, name: &str, start: u32, end: u32) {
        let lower = i32::try_from(start).unwrap_or(i32::MAX);
        let upper = i32::try_from(end).unwrap_or(i32::MAX);
        let mut raw = [0u8; 8];
        raw[..4].copy_from_slice(&lower.to_be_bytes());
        raw[4..].copy_from_slice(&upper.to_be_bytes());
        self.attr_bytes(TAG_RANGE_OF_INTEGER, name, &raw);
    }

    fn finish(mut self, payload: &[u8]) -> Vec<u8> {
        self.buf.push(TAG_END_OF_ATTRIBUTES);
        self.buf.extend_from_slice(payload);
        self.buf
    }
}

fn build_get_printers_request(request_id: u32) -> Vec<u8> {
    let mut enc = IppEncoder::new(OP_CUPS_GET_PRINTERS, request_id);
    enc.group(TAG_OPERATION_ATTRIBUTES);
    enc.attr_str(TAG_CHARSET, "attributes-charset", "utf-8");
    enc.attr_str(TAG_NATURAL_LANGUAGE, "attributes-natural-language", "en");
    enc.attr_str(TAG_KEYWORD, "requested-attributes", "printer-name");
    enc.attr_str(TAG_KEYWORD, "", "printer-info");
    enc.attr_str(TAG_KEYWORD, "", "printer-state");
    enc.attr_str(TAG_KEYWORD, "", "printer-is-accepting-jobs");
    enc.finish(&[])
}

fn build_get_default_request(request_id: u32) -> Vec<u8> {
    let mut enc = IppEncoder::new(OP_CUPS_GET_DEFAULT, request_id);
    enc.group(TAG_OPERATION_ATTRIBUTES);
    enc.attr_str(TAG_CHARSET, "attributes-charset", "utf-8");
    enc.attr_str(TAG_NATURAL_LANGUAGE, "attributes-natural-language", "en");
    enc.attr_str(TAG_KEYWORD, "requested-attributes", "printer-name");
    enc.finish(&[])
}

fn operation_header(enc: &mut IppEncoder, printer_uri: &str, user: Option<&str>) {
    enc.group(TAG_OPERATION_ATTRIBUTES);
    enc.attr_str(TAG_CHARSET, "attributes-charset", "utf-8");
    enc.attr_str(TAG_NATURAL_LANGUAGE, "attributes-natural-language", "en");
    enc.attr_str(TAG_URI, "printer-uri", printer_uri);
    if let Some(user) = user
        && !user.is_empty()
    {
        enc.attr_str(TAG_NAME_WITHOUT_LANGUAGE, "requesting-user-name", user);
    }
}

fn build_create_job_request(
    request_id: u32,
    printer_uri: &str,
    user: Option<&str>,
    job_name: &str,
    options: &PrintJobOptions,
) -> Vec<u8> {
    let mut enc = IppEncoder::new(OP_CREATE_JOB, request_id);
    operation_header(&mut enc, printer_uri, user);
    if !job_name.is_empty() {
        enc.attr_str(TAG_NAME_WITHOUT_LANGUAGE, "job-name", job_name);
    }

    if options.copies > 1 || !options.page_ranges.is_empty() {
        enc.group(TAG_JOB_ATTRIBUTES);
        if options.copies > 1 {
            let copies = i32::try_from(options.copies).unwrap_or(i32::MAX);
            enc.attr_i32(TAG_INTEGER, "copies", copies);
        }
        for (idx, range) in options.page_ranges.iter().enumerate() {
            let name = if idx == 0 { "page-ranges" } else { "" };
            enc.attr_range(name, range.start, range.end);
        }
    }
    enc.finish(&[])
}

fn job_id_value(job_id: u32) -> i32 {
    i32::try_from(job_id).unwrap_or(i32::MAX)
}

fn build_send_document_request(request_id: u32, ctx: &JobContext<'_>, pdf_bytes: &[u8]) -> Vec<u8> {
    let mut enc = IppEncoder::new(OP_SEND_DOCUMENT, request_id);
    operation_header(&mut enc, &ctx.printer_uri, ctx.user);
    enc.attr_i32(TAG_INTEGER, "job-id", job_id_value(ctx.job_id));
    enc.attr_str(TAG_MIME_MEDIA_TYPE, "document-format", "application/pdf");
    enc.attr_bytes(TAG_BOOLEAN, "last-document", &[1]);
    enc.finish(pdf_bytes)
}

fn build_job_request(
    operation: u16,
    request_id: u32,
    ctx: &JobContext<'_>,
    with_attributes: bool,
) -> Vec<u8> {
    let mut enc = IppEncoder::new(operation, request_id);
    operation_header(&mut enc, &ctx.printer_uri, ctx.user);
    enc.attr_i32(TAG_INTEGER, "job-id", job_id_value(ctx.job_id));
    if with_attributes {
        enc.attr_str(TAG_KEYWORD, "requested-attributes", "job-state");
        enc.attr_str(TAG_KEYWORD, "", "job-state-reasons");
        enc.attr_str(TAG_KEYWORD, "", "number-of-documents");
    }
    enc.finish(&[])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IppAttribute {
    pub tag: u8,
    pub name: String,
    pub values: Vec<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IppGroup {
    pub tag: u8,
    pub attributes: Vec<IppAttribute>,
}

impl IppGroup {
    #[must_use]
    pub fn first_str(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|attr| attr.name == name)
            .and_then(|attr| attr.values.first())
            .and_then(|raw| std::str::from_utf8(raw).ok())
    }

    #[must_use]
    pub fn all_strs(&self, name: &str) -> Vec<String> {
        self.attributes
            .iter()
            .find(|attr| attr.name == name)
            .map_or_default(|attr| {
                attr.values
                    .iter()
                    .filter_map(|raw| std::str::from_utf8(raw).ok().map(str::to_owned))
                    .collect()
            })
    }

    #[must_use]
    pub fn first_i32(&self, name: &str) -> Option<i32> {
        let raw = self
            .attributes
            .iter()
            .find(|attr| attr.name == name && matches!(attr.tag, TAG_INTEGER | TAG_ENUM))
            .and_then(|attr| attr.values.first())?;
        let bytes: [u8; 4] = raw.as_slice().try_into().ok()?;
        Some(i32::from_be_bytes(bytes))
    }

    #[must_use]
    pub fn first_bool(&self, name: &str) -> Option<bool> {
        let raw = self
            .attributes
            .iter()
            .find(|attr| attr.name == name && attr.tag == TAG_BOOLEAN)
            .and_then(|attr| attr.values.first())?;
        raw.first().map(|&b| b != 0)
    }

    #[must_use]
    pub fn all_ranges(&self, name: &str) -> Vec<PageRange> {
        let Some(attr) = self
            .attributes
            .iter()
            .find(|attr| attr.name == name && attr.tag == TAG_RANGE_OF_INTEGER)
        else {
            return Vec::new();
        };
        attr.values
            .iter()
            .filter_map(|raw| {
                let bytes: [u8; 8] = raw.as_slice().try_into().ok()?;
                let lower = i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                let upper = i32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
                Some(PageRange {
                    start: u32::try_from(lower).ok()?,
                    end: u32::try_from(upper).ok()?,
                })
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IppMessage {
    pub version: (u8, u8),
    pub code: u16,
    pub request_id: u32,
    pub groups: Vec<IppGroup>,
    pub payload: Vec<u8>,
}

pub fn parse_ipp_message(data: &[u8]) -> Result<IppMessage, String> {
    if data.len() < 8 {
        return Err("truncated IPP header".to_owned());
    }
    let version = (data[0], data[1]);
    let code = u16::from_be_bytes([data[2], data[3]]);
    let request_id = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
    let mut pos = 8;
    let mut groups: Vec<IppGroup> = Vec::new();
    while pos < data.len() {
        let tag = data[pos];
        pos += 1;
        if tag == TAG_END_OF_ATTRIBUTES {
            let payload = data[pos..].to_vec();
            return Ok(IppMessage {
                version,
                code,
                request_id,
                groups,
                payload,
            });
        }
        if tag <= 0x0F {
            groups.push(IppGroup {
                tag,
                attributes: Vec::new(),
            });
            continue;
        }
        if pos + 2 > data.len() {
            return Err("truncated IPP attribute name length".to_owned());
        }
        let name_len = usize::from(u16::from_be_bytes([data[pos], data[pos + 1]]));
        pos += 2;
        if pos + name_len + 2 > data.len() {
            return Err("truncated IPP attribute name".to_owned());
        }
        let name = String::from_utf8_lossy(&data[pos..pos + name_len]).into_owned();
        pos += name_len;
        let value_len = usize::from(u16::from_be_bytes([data[pos], data[pos + 1]]));
        pos += 2;
        if pos + value_len > data.len() {
            return Err("truncated IPP attribute value".to_owned());
        }
        let value = data[pos..pos + value_len].to_vec();
        pos += value_len;

        let Some(group) = groups.last_mut() else {
            return Err("IPP attribute outside group".to_owned());
        };
        if name.is_empty() {
            if let Some(prev) = group.attributes.last_mut() {
                prev.values.push(value);
            }
        } else {
            group.attributes.push(IppAttribute {
                tag,
                name,
                values: vec![value],
            });
        }
    }
    Err("missing IPP end-of-attributes tag".to_owned())
}

#[derive(Debug)]
enum CallError {
    Connect(String),
    Io(String),
    Http(String),
    Unreadable(String),
}

impl CallError {
    fn text(&self) -> String {
        match self {
            Self::Connect(text) => format!("could not reach CUPS: {text}"),
            Self::Io(text) | Self::Http(text) | Self::Unreadable(text) => text.clone(),
        }
    }
}

fn io_text(err: &io::Error) -> String {
    match err.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => "timed out".to_owned(),
        _ => err.to_string(),
    }
}

fn call_ipp(
    endpoint: &CupsEndpoint,
    resource: &str,
    ipp_body: &[u8],
    timeout: Duration,
) -> Result<IppMessage, CallError> {
    let raw = exchange_http_ipp(endpoint, resource, ipp_body, timeout)?;
    parse_ipp_message(&raw).map_err(|err| CallError::Unreadable(format!("unreadable CUPS reply: {err}")))
}

fn exchange_http_ipp(
    endpoint: &CupsEndpoint,
    resource: &str,
    ipp_body: &[u8],
    timeout: Duration,
) -> Result<Vec<u8>, CallError> {
    let host_header = endpoint.host_header();
    let timeout = timeout.max(Duration::from_millis(1));
    match endpoint {
        #[cfg(unix)]
        CupsEndpoint::Unix(path) => {
            let mut stream = UnixStream::connect(path)
                .map_err(|err| CallError::Connect(format!("{}: {}", path.display(), io_text(&err))))?;
            let _ = stream.set_read_timeout(Some(timeout));
            let _ = stream.set_write_timeout(Some(timeout));
            send_http_ipp(&mut stream, &host_header, resource, ipp_body)
        }
        #[cfg(not(unix))]
        CupsEndpoint::Unix(_) => Err(CallError::Connect(
            "Unix domain sockets are not supported on this OS".to_owned(),
        )),
        CupsEndpoint::Tcp { host, port } => {
            let addrs: Vec<SocketAddr> = (host.as_str(), *port)
                .to_socket_addrs()
                .map_err(|err| CallError::Connect(format!("{host}:{port}: {}", io_text(&err))))?
                .collect();
            let mut last_err = io::Error::new(io::ErrorKind::NotFound, "no addresses resolved");
            for addr in addrs {
                match TcpStream::connect_timeout(&addr, timeout) {
                    Ok(mut stream) => {
                        let _ = stream.set_read_timeout(Some(timeout));
                        let _ = stream.set_write_timeout(Some(timeout));
                        return send_http_ipp(&mut stream, &host_header, resource, ipp_body);
                    }
                    Err(err) => last_err = err,
                }
            }
            Err(CallError::Connect(format!(
                "{host}:{port}: {}",
                io_text(&last_err)
            )))
        }
    }
}

fn send_http_ipp<S: Read + Write>(
    stream: &mut S,
    host_header: &str,
    resource: &str,
    ipp_body: &[u8],
) -> Result<Vec<u8>, CallError> {
    let header = format!(
        "POST {resource} HTTP/1.1\r\nHost: {host_header}\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        ipp_body.len()
    );
    stream
        .write_all(header.as_bytes())
        .and_then(|()| stream.write_all(ipp_body))
        .and_then(|()| stream.flush())
        .map_err(|err| CallError::Io(format!("IPP write failed: {}", io_text(&err))))?;

    let mut reader = BufReader::new(stream);
    let (status, reason, content_length, chunked) = read_http_headers(&mut reader).map_err(CallError::Io)?;
    if status != 200 {
        return Err(CallError::Http(if reason.is_empty() {
            format!("CUPS answered HTTP {status}")
        } else {
            format!("CUPS answered HTTP {status} {reason}")
        }));
    }
    if chunked {
        read_chunked_body(&mut reader).map_err(CallError::Io)
    } else if let Some(len) = content_length {
        let mut body = vec![0u8; len];
        reader
            .read_exact(&mut body)
            .map_err(|err| CallError::Io(format!("IPP read body failed: {}", io_text(&err))))?;
        Ok(body)
    } else {
        let mut body = Vec::new();
        reader
            .read_to_end(&mut body)
            .map_err(|err| CallError::Io(format!("IPP read body failed: {}", io_text(&err))))?;
        Ok(body)
    }
}

fn read_http_headers<R: BufRead>(reader: &mut R) -> Result<(u16, String, Option<usize>, bool), String> {
    loop {
        let mut status_line = String::new();
        let n = reader
            .read_line(&mut status_line)
            .map_err(|err| format!("IPP read status failed: {}", io_text(&err)))?;
        if n == 0 {
            return Err("empty HTTP response from CUPS".to_owned());
        }
        let status = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|code| code.parse::<u16>().ok())
            .ok_or_else(|| format!("malformed HTTP status line: {}", status_line.trim()))?;
        let reason = status_line
            .trim()
            .splitn(3, ' ')
            .nth(2)
            .unwrap_or("")
            .trim()
            .to_owned();
        let mut content_length = None;
        let mut chunked = false;
        loop {
            let mut line = String::new();
            let read = reader
                .read_line(&mut line)
                .map_err(|err| format!("IPP read header failed: {}", io_text(&err)))?;
            if read == 0 || line == "\r\n" || line == "\n" {
                break;
            }
            if let Some((name, val)) = line.split_once(':') {
                let name_lower = name.trim().to_ascii_lowercase();
                let val_trimmed = val.trim();
                if name_lower == "content-length" {
                    content_length = val_trimmed.parse::<usize>().ok();
                } else if name_lower == "transfer-encoding"
                    && val_trimmed.to_ascii_lowercase().contains("chunked")
                {
                    chunked = true;
                }
            }
        }
        if status == 100 {
            continue;
        }
        return Ok((status, reason, content_length, chunked));
    }
}

fn read_chunked_body<R: BufRead>(reader: &mut R) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let mut size_line = String::new();
        let n = reader
            .read_line(&mut size_line)
            .map_err(|err| format!("IPP chunk size read failed: {err}"))?;
        if n == 0 {
            break;
        }
        let hex_part = size_line.split(';').next().unwrap_or("").trim();
        if hex_part.is_empty() {
            continue;
        }
        let size =
            usize::from_str_radix(hex_part, 16).map_err(|_| format!("invalid chunk size '{hex_part}'"))?;
        if size == 0 {
            break;
        }
        let mut chunk = vec![0u8; size];
        reader
            .read_exact(&mut chunk)
            .map_err(|err| format!("IPP chunk read failed: {err}"))?;
        out.extend_from_slice(&chunk);
        let mut crlf = String::new();
        let _ = reader.read_line(&mut crlf);
    }
    Ok(out)
}

#[derive(Debug)]
pub struct FakePrintService {
    pub availability: Result<PrintBackendKind, String>,
    pub printers: Result<PrinterList, PrintError>,
    pub portal_result: Result<PrintOutcome, PrintError>,
    pub cups_result: Result<PrintOutcome, PrintError>,
    portal_calls: Mutex<Vec<(PathBuf, String)>>,
    cups_calls: Mutex<Vec<(PathBuf, String, PrintJobOptions)>>,
}

impl FakePrintService {
    #[must_use]
    pub fn portal_ok() -> Self {
        Self {
            availability: Ok(PrintBackendKind::Portal),
            printers: Ok(PrinterList {
                printers: Vec::new(),
                host: "test-host".to_owned(),
                endpoint: None,
            }),
            portal_result: Ok(PrintOutcome::Submitted {
                printer: None,
                job_id: None,
                host: None,
            }),
            cups_result: Ok(PrintOutcome::Submitted {
                printer: Some("default-printer".to_owned()),
                job_id: Some(1),
                host: Some("test-host".to_owned()),
            }),
            portal_calls: Mutex::new(Vec::new()),
            cups_calls: Mutex::new(Vec::new()),
        }
    }

    #[must_use]
    pub fn cups_only(printers: Vec<PrinterInfo>, host: impl Into<String>) -> Self {
        let host = host.into();
        let default_printer = printers.first().map(|p| p.name.clone());
        Self {
            availability: Ok(PrintBackendKind::Cups),
            printers: Ok(PrinterList {
                printers,
                host: host.clone(),
                endpoint: None,
            }),
            portal_result: Err(PrintError::PortalUnavailable(NO_PRINT_SERVICE.to_owned())),
            cups_result: Ok(PrintOutcome::Submitted {
                printer: default_printer,
                job_id: Some(42),
                host: Some(host),
            }),
            portal_calls: Mutex::new(Vec::new()),
            cups_calls: Mutex::new(Vec::new()),
        }
    }

    #[must_use]
    pub fn unavailable() -> Self {
        Self {
            availability: Err(NO_PRINT_SERVICE.to_owned()),
            printers: Err(PrintError::Unavailable(NO_PRINT_SERVICE.to_owned())),
            portal_result: Err(PrintError::Unavailable(NO_PRINT_SERVICE.to_owned())),
            cups_result: Err(PrintError::Unavailable(NO_PRINT_SERVICE.to_owned())),
            portal_calls: Mutex::new(Vec::new()),
            cups_calls: Mutex::new(Vec::new()),
        }
    }

    #[must_use]
    pub fn portal_calls(&self) -> Vec<(PathBuf, String)> {
        self.portal_calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    #[must_use]
    pub fn cups_calls(&self) -> Vec<(PathBuf, String, PrintJobOptions)> {
        self.cups_calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl PrintService for FakePrintService {
    fn availability(&self) -> Result<PrintBackendKind, String> {
        self.availability.clone()
    }

    fn list_printers(&self) -> Result<PrinterList, PrintError> {
        self.printers.clone()
    }

    fn print_via_portal(&self, path: &Path, title: &str) -> Result<PrintOutcome, PrintError> {
        self.portal_calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((path.to_path_buf(), title.to_owned()));
        self.portal_result.clone()
    }

    fn print_via_cups(
        &self,
        path: &Path,
        title: &str,
        options: &PrintJobOptions,
    ) -> Result<PrintOutcome, PrintError> {
        self.cups_calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((path.to_path_buf(), title.to_owned(), options.clone()));
        self.cups_result.clone()
    }
}

#[cfg(test)]
#[path = "print_stub.rs"]
mod stub;

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    #[test]
    fn page_ranges_parse_single_ranges_lists_and_reject_invalid() {
        assert_eq!(parse_page_ranges(""), Ok(Vec::new()));
        assert_eq!(parse_page_ranges("   "), Ok(Vec::new()));
        assert_eq!(
            parse_page_ranges("1-3, 5, 7-9"),
            Ok(vec![
                PageRange { start: 1, end: 3 },
                PageRange { start: 5, end: 5 },
                PageRange { start: 7, end: 9 },
            ])
        );
        assert!(parse_page_ranges("0").is_err());
        assert!(parse_page_ranges("5-2").is_err());
        assert!(parse_page_ranges("1,,3").is_err());
        assert!(parse_page_ranges("abc").is_err());
        assert!(parse_page_ranges("1-").is_err());
    }

    #[test]
    fn cups_server_parsing_handles_sockets_hosts_ports_uris_and_users() {
        let sock = CupsServer::parse("/run/cups/cups.sock").expect("socket");
        assert_eq!(
            sock.endpoints,
            vec![CupsEndpoint::Unix(PathBuf::from("/run/cups/cups.sock"))]
        );

        let host_only = CupsServer::parse("print.example").expect("host");
        assert_eq!(
            host_only.endpoints,
            vec![CupsEndpoint::Tcp {
                host: "print.example".to_owned(),
                port: 631,
            }]
        );

        let uri = CupsServer::parse("ipp://alice@127.0.0.1:8631/printers").expect("uri");
        assert_eq!(uri.user.as_deref(), Some("alice"));
        assert_eq!(
            uri.endpoints,
            vec![CupsEndpoint::Tcp {
                host: "127.0.0.1".to_owned(),
                port: 8631,
            }]
        );

        let ipv6 = CupsServer::parse("[::1]:6310").expect("ipv6");
        assert_eq!(
            ipv6.endpoints,
            vec![CupsEndpoint::Tcp {
                host: "::1".to_owned(),
                port: 6310,
            }]
        );
    }

    #[test]
    fn create_job_and_send_document_requests_carry_the_right_attributes() {
        let opts = PrintJobOptions {
            printer: "Office Laser".to_owned(),
            copies: 3,
            page_ranges: vec![PageRange { start: 1, end: 2 }, PageRange { start: 5, end: 5 }],
            endpoint: None,
        };
        let uri = "ipp://localhost:631/printers/Office%20Laser";
        let raw = build_create_job_request(7, uri, Some("alice"), "report.pdf", &opts);
        let parsed = parse_ipp_message(&raw).expect("parse create");
        assert_eq!(parsed.version, (1, 1));
        assert_eq!(parsed.code, OP_CREATE_JOB);
        assert_eq!(parsed.request_id, 7);
        assert!(parsed.payload.is_empty());
        let op = &parsed.groups[0];
        assert_eq!(op.tag, TAG_OPERATION_ATTRIBUTES);
        assert_eq!(op.first_str("printer-uri"), Some(uri));
        assert_eq!(op.first_str("job-name"), Some("report.pdf"));
        assert_eq!(op.first_str("requesting-user-name"), Some("alice"));
        assert_eq!(op.first_str("document-format"), None);
        let job = &parsed.groups[1];
        assert_eq!(job.tag, TAG_JOB_ATTRIBUTES);
        assert_eq!(job.first_i32("copies"), Some(3));
        assert_eq!(
            job.all_ranges("page-ranges"),
            vec![PageRange { start: 1, end: 2 }, PageRange { start: 5, end: 5 }]
        );

        let endpoint = CupsEndpoint::Tcp {
            host: "localhost".to_owned(),
            port: 631,
        };
        let ctx = JobContext {
            endpoint: &endpoint,
            resource: "/printers/Office%20Laser".to_owned(),
            printer_uri: uri.to_owned(),
            user: Some("alice"),
            job_id: 42,
        };
        let pdf = b"%PDF-1.7\n%%EOF\n";
        let send = parse_ipp_message(&build_send_document_request(8, &ctx, pdf)).expect("parse send");
        assert_eq!(send.code, OP_SEND_DOCUMENT);
        assert_eq!(send.payload, pdf);
        let op = &send.groups[0];
        assert_eq!(op.first_i32("job-id"), Some(42));
        assert_eq!(op.first_str("document-format"), Some("application/pdf"));
        assert_eq!(op.first_bool("last-document"), Some(true));
        assert_eq!(op.first_str("requesting-user-name"), Some("alice"));
    }
    fn build_ipp_response(status: u16, request_id: u32, groups: impl FnOnce(&mut IppEncoder)) -> Vec<u8> {
        let mut enc = IppEncoder::new(status, request_id);
        enc.group(TAG_OPERATION_ATTRIBUTES);
        enc.attr_str(TAG_CHARSET, "attributes-charset", "utf-8");
        enc.attr_str(TAG_NATURAL_LANGUAGE, "attributes-natural-language", "en");
        groups(&mut enc);
        enc.finish(&[])
    }

    fn read_http_request(stream: &mut TcpStream) -> (String, Vec<u8>) {
        let mut reader = BufReader::new(stream);
        let mut req_line = String::new();
        let _ = reader.read_line(&mut req_line);
        let path = req_line.split_whitespace().nth(1).unwrap_or("/").to_owned();
        let mut content_len = 0usize;
        loop {
            let mut line = String::new();
            let _ = reader.read_line(&mut line);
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
        let _ = reader.read_exact(&mut body);
        (path, body)
    }

    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::stub::{Reply, Stub, ipp_response};

    const OP_PRINT_JOB_FORBIDDEN: u16 = 0x0002;

    fn fast() -> PrintTimeouts {
        PrintTimeouts {
            probe: Duration::from_millis(400),
            request: Duration::from_millis(400),
            reconcile: Duration::from_millis(800),
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum CreateMode {
        Ok,
        Hang,
        Drop,
        Http403,
        IppError,
        NoJobId,
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum SendMode {
        Ok,
        Hang,
        Drop,
        Http403,
        IppError,
        OkCanceled,
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum JobMode {
        Accepted,
        Incoming,
        Aborted,
        CanceledEmpty,
        NoAnswer,
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum After {
        Canceled,
        DocumentArrived,
        NoAnswer,
    }

    #[derive(Clone, Copy)]
    struct Behavior {
        after: After,
        create: CreateMode,
        send: SendMode,
        job: JobMode,
        cancel_ok: bool,
    }

    impl Behavior {
        const OK: Self = Self {
            create: CreateMode::Ok,
            send: SendMode::Ok,
            job: JobMode::Accepted,
            cancel_ok: true,
            after: After::Canceled,
        };
    }

    fn job_reply(msg: &IppMessage, state: i32, reasons: &[&str], documents: i32) -> Reply {
        Reply::Ipp(ipp_response(0, msg.request_id, |enc| {
            enc.group(TAG_JOB_ATTRIBUTES);
            enc.attr_i32(TAG_ENUM, "job-state", state);
            for (idx, reason) in reasons.iter().enumerate() {
                enc.attr_str(
                    TAG_KEYWORD,
                    if idx == 0 { "job-state-reasons" } else { "" },
                    reason,
                );
            }
            enc.attr_i32(TAG_INTEGER, "number-of-documents", documents);
        }))
    }

    fn status_reply(msg: &IppMessage, status: u16, text: &str) -> Reply {
        Reply::Ipp(ipp_response(status, msg.request_id, |enc| {
            enc.attr_str(TAG_TEXT_WITHOUT_LANGUAGE, "status-message", text);
        }))
    }

    fn printing_stub(behavior: Behavior) -> Stub {
        let canceled = Arc::new(AtomicBool::new(false));
        Stub::tcp(move |msg| match msg.code {
            OP_CUPS_GET_PRINTERS => Reply::Ipp(ipp_response(0, msg.request_id, |enc| {
                enc.group(TAG_PRINTER_ATTRIBUTES);
                enc.attr_str(TAG_NAME_WITHOUT_LANGUAGE, "printer-name", "Alpha_Inkjet");
                enc.attr_str(TAG_TEXT_WITHOUT_LANGUAGE, "printer-info", "Desk Inkjet");
                enc.attr_i32(TAG_ENUM, "printer-state", 3);
                enc.attr_bytes(TAG_BOOLEAN, "printer-is-accepting-jobs", &[1]);
                enc.group(TAG_PRINTER_ATTRIBUTES);
                enc.attr_str(TAG_NAME_WITHOUT_LANGUAGE, "printer-name", "Zeta_Laser");
                enc.attr_str(TAG_TEXT_WITHOUT_LANGUAGE, "printer-info", "Hallway Laser");
                enc.attr_i32(TAG_ENUM, "printer-state", 3);
                enc.attr_bytes(TAG_BOOLEAN, "printer-is-accepting-jobs", &[1]);
            })),
            OP_CUPS_GET_DEFAULT => Reply::Ipp(ipp_response(0, msg.request_id, |enc| {
                enc.group(TAG_PRINTER_ATTRIBUTES);
                enc.attr_str(TAG_NAME_WITHOUT_LANGUAGE, "printer-name", "Zeta_Laser");
            })),
            OP_CREATE_JOB => match behavior.create {
                CreateMode::Ok => Reply::Ipp(ipp_response(0, msg.request_id, |enc| {
                    enc.group(TAG_JOB_ATTRIBUTES);
                    enc.attr_i32(TAG_INTEGER, "job-id", 42);
                })),
                CreateMode::NoJobId => Reply::Ipp(ipp_response(0, msg.request_id, |_| {})),
                CreateMode::Hang => Reply::Hang,
                CreateMode::Drop => Reply::Drop,
                CreateMode::Http403 => Reply::Http(403, "Forbidden"),
                CreateMode::IppError => status_reply(msg, 0x0400, "create refused"),
            },
            OP_SEND_DOCUMENT => match behavior.send {
                SendMode::Ok => Reply::Ipp(ipp_response(0, msg.request_id, |enc| {
                    enc.group(TAG_JOB_ATTRIBUTES);
                    enc.attr_i32(TAG_INTEGER, "job-id", 42);
                })),
                SendMode::Hang => Reply::Hang,
                SendMode::Drop => Reply::Drop,
                SendMode::Http403 => Reply::Http(403, "Forbidden"),
                SendMode::IppError => status_reply(msg, 0x0400, "document rejected"),
                SendMode::OkCanceled => Reply::Ipp(ipp_response(0, msg.request_id, |enc| {
                    enc.group(TAG_JOB_ATTRIBUTES);
                    enc.attr_i32(TAG_INTEGER, "job-id", 42);
                    enc.attr_i32(TAG_ENUM, "job-state", 7);
                })),
            },
            OP_GET_JOB_ATTRIBUTES if canceled.load(Ordering::SeqCst) => match behavior.after {
                After::Canceled => job_reply(msg, 7, &["job-incoming"], 0),
                After::DocumentArrived => job_reply(msg, 7, &["job-canceled-by-user"], 1),
                After::NoAnswer => Reply::Hang,
            },
            OP_GET_JOB_ATTRIBUTES => match behavior.job {
                JobMode::CanceledEmpty => job_reply(msg, 7, &["job-incoming"], 0),
                JobMode::Accepted => job_reply(msg, 5, &["job-printing"], 1),
                JobMode::Incoming => job_reply(msg, 4, &["job-incoming", "job-hold-until-specified"], 0),
                JobMode::Aborted => job_reply(msg, 8, &["job-aborted-by-system"], 1),
                JobMode::NoAnswer => Reply::Hang,
            },
            OP_CANCEL_JOB => {
                if behavior.cancel_ok {
                    canceled.store(true, Ordering::SeqCst);
                    Reply::Ipp(ipp_response(0, msg.request_id, |_| {}))
                } else {
                    status_reply(msg, 0x0404, "not possible")
                }
            }
            _ => Reply::Ipp(ipp_response(0x0501, msg.request_id, |_| {})),
        })
    }

    fn two_endpoint_client(first: &Stub, second: &Stub) -> CupsPrintClient {
        CupsPrintClient::with_server(CupsServer {
            endpoints: vec![first.endpoint(), second.endpoint()],
            user: Some("alice".to_owned()),
        })
        .with_timeouts(fast())
    }

    fn one_endpoint_client(stub: &Stub) -> CupsPrintClient {
        CupsPrintClient::with_server(CupsServer {
            endpoints: vec![stub.endpoint()],
            user: Some("alice".to_owned()),
        })
        .with_timeouts(fast())
    }

    fn sample_pdf(dir: &tempfile::TempDir) -> (PathBuf, &'static [u8]) {
        let bytes: &'static [u8] = b"%PDF-1.4\n1 0 obj <<>> endobj\n%%EOF\n";
        let path = dir.path().join("sample.pdf");
        fs::write(&path, bytes).expect("write pdf");
        (path, bytes)
    }

    fn ops(stub: &Stub) -> Vec<u16> {
        stub.requests().iter().map(|r| r.msg.code).collect()
    }

    fn total_documents(stubs: &[&Stub]) -> usize {
        stubs.iter().map(|stub| stub.documents()).sum()
    }

    fn lab_options(endpoint: Option<CupsEndpoint>) -> PrintJobOptions {
        PrintJobOptions {
            printer: "Zeta_Laser".to_owned(),
            copies: 2,
            page_ranges: vec![PageRange { start: 1, end: 3 }],
            endpoint,
        }
    }

    #[test]
    fn success_creates_the_job_then_sends_the_document_once() {
        let stub = printing_stub(Behavior::OK);
        let client = one_endpoint_client(&stub);

        assert_eq!(client.availability(), Ok(PrintBackendKind::Cups));
        let listed = client.list_printers().expect("list printers");
        assert_eq!(listed.printers[0].name, "Zeta_Laser");
        assert!(listed.printers[0].is_default);
        assert_eq!(listed.printers[1].name, "Alpha_Inkjet");
        assert_eq!(listed.endpoint, Some(stub.endpoint()));

        let dir = tempfile::tempdir().expect("tempdir");
        let (pdf_path, pdf_bytes) = sample_pdf(&dir);
        let outcome = client
            .print_via_cups(&pdf_path, "sample.pdf", &lab_options(listed.endpoint.clone()))
            .expect("print job");
        assert_eq!(
            outcome,
            PrintOutcome::Submitted {
                printer: Some("Zeta_Laser".to_owned()),
                job_id: Some(42),
                host: Some(local_hostname()),
            }
        );

        let requests = stub.requests();
        let job_ops: Vec<u16> = requests
            .iter()
            .map(|r| r.msg.code)
            .filter(|op| matches!(*op, OP_CREATE_JOB | OP_SEND_DOCUMENT | OP_PRINT_JOB_FORBIDDEN))
            .collect();
        assert_eq!(job_ops, vec![OP_CREATE_JOB, OP_SEND_DOCUMENT]);
        assert_eq!(stub.documents(), 1);

        let create = requests
            .iter()
            .find(|r| r.msg.code == OP_CREATE_JOB)
            .expect("create");
        assert_eq!(create.path, "/printers/Zeta_Laser");
        assert!(create.msg.payload.is_empty());
        let op = &create.msg.groups[0];
        assert!(
            op.first_str("printer-uri")
                .is_some_and(|uri| uri.ends_with("/printers/Zeta_Laser"))
        );
        assert_eq!(op.first_str("job-name"), Some("sample.pdf"));
        assert_eq!(op.first_str("requesting-user-name"), Some("alice"));
        assert_eq!(create.msg.groups[1].first_i32("copies"), Some(2));
        assert_eq!(
            create.msg.groups[1].all_ranges("page-ranges"),
            vec![PageRange { start: 1, end: 3 }]
        );

        let send = requests
            .iter()
            .find(|r| r.msg.code == OP_SEND_DOCUMENT)
            .expect("send");
        assert_eq!(send.path, "/printers/Zeta_Laser");
        assert_eq!(send.msg.payload, pdf_bytes);
        let op = &send.msg.groups[0];
        assert_eq!(op.first_i32("job-id"), Some(42));
        assert_eq!(op.first_str("document-format"), Some("application/pdf"));
        assert_eq!(op.first_bool("last-document"), Some(true));
        assert_eq!(op.first_str("requesting-user-name"), Some("alice"));
    }

    #[test]
    fn printing_without_a_carried_endpoint_probes_read_only_first() {
        let stub = printing_stub(Behavior::OK);
        let client = one_endpoint_client(&stub);
        let dir = tempfile::tempdir().expect("tempdir");
        let (pdf_path, _) = sample_pdf(&dir);
        client
            .print_via_cups(&pdf_path, "sample.pdf", &lab_options(None))
            .expect("print job");
        assert_eq!(
            ops(&stub),
            vec![OP_CUPS_GET_PRINTERS, OP_CREATE_JOB, OP_SEND_DOCUMENT]
        );
    }

    #[test]
    fn lost_or_refused_create_job_sends_no_document_and_never_retries() {
        for create in [
            CreateMode::Hang,
            CreateMode::Drop,
            CreateMode::Http403,
            CreateMode::IppError,
            CreateMode::NoJobId,
        ] {
            let first = printing_stub(Behavior {
                create,
                ..Behavior::OK
            });
            let second = printing_stub(Behavior::OK);
            let client = two_endpoint_client(&first, &second);
            let dir = tempfile::tempdir().expect("tempdir");
            let (pdf_path, _) = sample_pdf(&dir);

            let err = client
                .print_via_cups(&pdf_path, "sample.pdf", &lab_options(None))
                .expect_err("create must fail");

            assert!(matches!(err, PrintError::Failed(_)), "{create:?}: {err:?}");
            assert!(!err.message().contains(NO_PRINT_SERVICE), "{create:?}: {err:?}");
            assert_eq!(first.count(OP_CREATE_JOB), 1, "{create:?}");
            assert_eq!(first.count(OP_SEND_DOCUMENT), 0, "{create:?}");
            assert_eq!(total_documents(&[&first, &second]), 0, "{create:?}");
            assert!(second.requests().is_empty(), "{create:?}");
            if create == CreateMode::Http403 {
                assert_eq!(err.message(), "CUPS answered HTTP 403 Forbidden");
            }
        }
    }

    #[test]
    fn failed_send_document_reconciles_and_the_document_is_received_once() {
        let jobs = [
            (JobMode::Accepted, true),
            (JobMode::Incoming, true),
            (JobMode::Incoming, false),
            (JobMode::Aborted, true),
            (JobMode::NoAnswer, true),
        ];
        for send in [SendMode::Hang, SendMode::Drop, SendMode::Http403] {
            for (job, cancel_ok) in jobs {
                let first = printing_stub(Behavior {
                    create: CreateMode::Ok,
                    send,
                    job,
                    cancel_ok,
                    after: After::Canceled,
                });
                let second = printing_stub(Behavior::OK);
                let client = two_endpoint_client(&first, &second);
                let dir = tempfile::tempdir().expect("tempdir");
                let (pdf_path, _) = sample_pdf(&dir);
                let label = format!("{send:?}/{job:?}/cancel_ok={cancel_ok}");

                let result = client.print_via_cups(&pdf_path, "sample.pdf", &lab_options(None));

                match (job, cancel_ok) {
                    (JobMode::Accepted, _) => assert_eq!(
                        result,
                        Ok(PrintOutcome::Submitted {
                            printer: Some("Zeta_Laser".to_owned()),
                            job_id: Some(42),
                            host: Some(local_hostname()),
                        }),
                        "{label}"
                    ),
                    (JobMode::Incoming, true) => {
                        let err = result.expect_err(&label);
                        assert!(
                            matches!(&err, PrintError::Failed(msg) if msg.starts_with("Not printed: ")),
                            "{label}: {err:?}"
                        );
                        if send == SendMode::Http403 {
                            assert!(
                                err.message().contains("CUPS answered HTTP 403 Forbidden"),
                                "{label}"
                            );
                        }
                        assert_eq!(first.count(OP_CANCEL_JOB), 1, "{label}");
                    }
                    (JobMode::Incoming, false)
                    | (JobMode::NoAnswer | JobMode::Aborted | JobMode::CanceledEmpty, _) => {
                        assert_eq!(result, Err(PrintError::uncertain(42)), "{label}");
                        assert_eq!(
                            result.expect_err(&label).message(),
                            "Job 42 may have printed. Check the queue before retrying"
                        );
                    }
                }
                assert_eq!(first.count(OP_CREATE_JOB), 1, "{label}");
                assert_eq!(first.count(OP_SEND_DOCUMENT), 1, "{label}");
                assert_eq!(first.count(OP_PRINT_JOB_FORBIDDEN), 0, "{label}");
                assert_eq!(total_documents(&[&first, &second]), 1, "{label}");
                assert!(second.requests().is_empty(), "{label}");
            }
        }
    }

    fn single_print(behavior: Behavior) -> (Stub, Result<PrintOutcome, PrintError>) {
        let stub = printing_stub(behavior);
        let client = one_endpoint_client(&stub);
        let dir = tempfile::tempdir().expect("tempdir");
        let (pdf_path, _) = sample_pdf(&dir);
        let result = client.print_via_cups(&pdf_path, "sample.pdf", &lab_options(Some(stub.endpoint())));
        (stub, result)
    }

    #[test]
    fn success_reply_for_a_canceled_job_is_not_reported_as_submitted() {
        let (stub, result) = single_print(Behavior {
            send: SendMode::OkCanceled,
            job: JobMode::CanceledEmpty,
            ..Behavior::OK
        });
        let err = result.expect_err("must not be submitted");
        assert_eq!(
            err,
            PrintError::Failed(
                "Not printed: job 42 was canceled (job-incoming). CUPS answered Send-Document for a job that is canceled"
                    .to_owned()
            )
        );
        assert_eq!(stub.documents(), 1);
        assert_eq!(stub.count(OP_CANCEL_JOB), 0);

        let (stub, result) = single_print(Behavior {
            send: SendMode::OkCanceled,
            job: JobMode::Aborted,
            ..Behavior::OK
        });
        assert_eq!(result, Err(PrintError::uncertain(42)));
        assert_eq!(stub.documents(), 1);
    }

    #[test]
    fn aborted_job_with_a_document_received_is_uncertain_not_unprinted() {
        for send in [
            SendMode::Drop,
            SendMode::Hang,
            SendMode::Http403,
            SendMode::IppError,
        ] {
            let (stub, result) = single_print(Behavior {
                send,
                job: JobMode::Aborted,
                ..Behavior::OK
            });
            assert_eq!(result, Err(PrintError::uncertain(42)), "{send:?}");
            assert_eq!(stub.documents(), 1, "{send:?}");
            assert_eq!(stub.count(OP_CANCEL_JOB), 0, "{send:?}");
        }
    }

    #[test]
    fn document_arriving_between_the_query_and_the_cancel_is_uncertain() {
        for (send, job) in [
            (SendMode::Drop, JobMode::Incoming),
            (SendMode::Hang, JobMode::Incoming),
            (SendMode::IppError, JobMode::Accepted),
        ] {
            let (stub, result) = single_print(Behavior {
                send,
                job,
                after: After::DocumentArrived,
                ..Behavior::OK
            });
            assert_eq!(result, Err(PrintError::uncertain(42)), "{send:?}/{job:?}");
            assert_eq!(stub.count(OP_CANCEL_JOB), 1, "{send:?}/{job:?}");
            assert_eq!(stub.count(OP_GET_JOB_ATTRIBUTES), 2, "{send:?}/{job:?}");
            assert_eq!(stub.documents(), 1, "{send:?}/{job:?}");
        }
    }

    #[test]
    fn no_answer_to_the_query_after_the_cancel_is_uncertain() {
        for (send, job) in [
            (SendMode::Drop, JobMode::Incoming),
            (SendMode::IppError, JobMode::Accepted),
        ] {
            let (stub, result) = single_print(Behavior {
                send,
                job,
                after: After::NoAnswer,
                ..Behavior::OK
            });
            assert_eq!(result, Err(PrintError::uncertain(42)), "{send:?}/{job:?}");
            assert_eq!(stub.count(OP_CANCEL_JOB), 1, "{send:?}/{job:?}");
            assert_eq!(stub.documents(), 1, "{send:?}/{job:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_environment_values_are_errors_and_never_unset() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let bad = OsStr::from_bytes(b"print.example\xff");
        assert_eq!(
            CupsServer::resolve_os(Some(bad), None),
            Err(INVALID_CUPS_SERVER.to_owned())
        );
        assert_eq!(
            CupsServer::resolve_os(Some(bad), Some(OsStr::new("Never"))),
            Err(INVALID_CUPS_SERVER.to_owned())
        );

        let bad_encryption = OsStr::from_bytes(b"Requ\xffired");
        assert_eq!(
            CupsServer::resolve_os(Some(OsStr::new("print.example")), Some(bad_encryption)),
            Err(INVALID_CUPS_ENCRYPTION.to_owned())
        );
        assert_eq!(
            CupsServer::resolve_os(Some(OsStr::new("ipp://192.0.2.9")), Some(bad_encryption)),
            Err(INVALID_CUPS_ENCRYPTION.to_owned())
        );
        assert!(
            CupsServer::resolve_os(Some(OsStr::new("/run/cups/cups.sock")), Some(bad_encryption)).is_ok()
        );
        assert!(CupsServer::resolve_os(Some(OsStr::new("127.0.0.1")), Some(bad_encryption)).is_ok());
        assert!(CupsServer::resolve_os(None, Some(bad_encryption)).is_ok());
        assert_eq!(
            CupsServer::resolve_os(Some(OsStr::new("ipps://print.example")), Some(bad_encryption)),
            Err(ENCRYPTION_UNSUPPORTED.to_owned())
        );
        assert_eq!(
            CupsServer::resolve_os(Some(OsStr::new("print.example")), Some(OsStr::new("Required"))),
            Err(ENCRYPTION_UNSUPPORTED.to_owned())
        );
        assert!(CupsServer::resolve_os(Some(OsStr::new("print.example")), None).is_ok());
    }

    #[test]
    fn ipp_error_on_send_document_cancels_the_job_and_shows_the_reason() {
        for job in [JobMode::Accepted, JobMode::Incoming] {
            let stub = printing_stub(Behavior {
                send: SendMode::IppError,
                job,
                ..Behavior::OK
            });
            let client = one_endpoint_client(&stub);
            let dir = tempfile::tempdir().expect("tempdir");
            let (pdf_path, _) = sample_pdf(&dir);

            let err = client
                .print_via_cups(&pdf_path, "sample.pdf", &lab_options(Some(stub.endpoint())))
                .expect_err("must fail");

            assert_eq!(
                err,
                PrintError::Failed(
                    "Not printed: CUPS Send-Document failed (0x0400): document rejected".to_owned()
                ),
                "{job:?}"
            );
            assert_eq!(stub.count(OP_CANCEL_JOB), 1, "{job:?}");
            assert_eq!(stub.documents(), 1, "{job:?}");
        }

        let stub = printing_stub(Behavior {
            send: SendMode::IppError,
            cancel_ok: false,
            ..Behavior::OK
        });
        let client = one_endpoint_client(&stub);
        let dir = tempfile::tempdir().expect("tempdir");
        let (pdf_path, _) = sample_pdf(&dir);
        assert_eq!(
            client.print_via_cups(&pdf_path, "sample.pdf", &lab_options(Some(stub.endpoint()))),
            Err(PrintError::uncertain(42))
        );
    }

    #[test]
    fn job_goes_to_the_endpoint_that_supplied_the_list() {
        let broken = Stub::tcp(|_| Reply::Http(503, "Service Unavailable"));
        let working = printing_stub(Behavior::OK);
        let client = two_endpoint_client(&broken, &working);

        let listed = client.list_printers().expect("list from the second endpoint");
        assert_eq!(listed.endpoint, Some(working.endpoint()));

        let dir = tempfile::tempdir().expect("tempdir");
        let (pdf_path, _) = sample_pdf(&dir);
        client
            .print_via_cups(&pdf_path, "sample.pdf", &lab_options(listed.endpoint))
            .expect("print");

        assert!(ops(&broken).iter().all(|op| *op == OP_CUPS_GET_PRINTERS));
        assert_eq!(working.count(OP_CREATE_JOB), 1);
        assert_eq!(working.count(OP_SEND_DOCUMENT), 1);
        assert_eq!(broken.documents(), 0);
    }

    #[test]
    fn carried_endpoint_gets_no_failover_when_it_is_the_second_choice() {
        let first = printing_stub(Behavior::OK);
        let second = printing_stub(Behavior {
            send: SendMode::Drop,
            job: JobMode::Aborted,
            ..Behavior::OK
        });
        let client = two_endpoint_client(&first, &second);
        let dir = tempfile::tempdir().expect("tempdir");
        let (pdf_path, _) = sample_pdf(&dir);
        let _ = client.print_via_cups(&pdf_path, "sample.pdf", &lab_options(Some(second.endpoint())));
        assert!(first.requests().is_empty());
        assert_eq!(second.documents(), 1);
    }

    #[test]
    fn listing_shows_the_real_http_status_and_connection_failure_means_no_print_service() {
        let denied = Stub::tcp(|_| Reply::Http(403, "Forbidden"));
        let client = one_endpoint_client(&denied);
        assert_eq!(
            client.list_printers(),
            Err(PrintError::Failed("CUPS answered HTTP 403 Forbidden".to_owned()))
        );
        assert_eq!(
            client.availability(),
            Err("CUPS answered HTTP 403 Forbidden".to_owned())
        );

        let port = {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
            listener.local_addr().expect("addr").port()
        };
        let closed =
            CupsPrintClient::with_server(CupsServer::from_tcp("127.0.0.1", port)).with_timeouts(fast());
        assert_eq!(
            closed.list_printers(),
            Err(PrintError::Unavailable(NO_PRINT_SERVICE.to_owned()))
        );
        assert_eq!(closed.availability(), Err(NO_PRINT_SERVICE.to_owned()));
    }

    #[cfg(unix)]
    #[test]
    fn two_paths_to_one_socket_become_one_endpoint_and_a_unix_socket_serves_the_list() {
        let dir = tempfile::tempdir().expect("tempdir");
        let socket = dir.path().join("cups.sock");
        let stub = Stub::unix(&socket, |msg| match msg.code {
            OP_CUPS_GET_PRINTERS => Reply::Ipp(ipp_response(0, msg.request_id, |enc| {
                enc.group(TAG_PRINTER_ATTRIBUTES);
                enc.attr_str(TAG_NAME_WITHOUT_LANGUAGE, "printer-name", "Zeta_Laser");
            })),
            _ => Reply::Ipp(ipp_response(0x0501, msg.request_id, |_| {})),
        });
        let link = dir.path().join("link.sock");
        std::os::unix::fs::symlink(&socket, &link).expect("symlink");
        let missing = dir.path().join("missing.sock");

        assert_eq!(
            distinct_unix_sockets(&[socket.clone(), link.clone(), missing]),
            vec![CupsEndpoint::Unix(socket.clone())]
        );
        assert_eq!(
            distinct_unix_sockets(&[link.clone(), socket.clone()]),
            vec![CupsEndpoint::Unix(link)]
        );

        let client = CupsPrintClient::with_server(CupsServer {
            endpoints: vec![CupsEndpoint::Unix(socket.clone())],
            user: None,
        })
        .with_timeouts(fast());
        let listed = client.list_printers().expect("list over unix socket");
        assert_eq!(listed.printers[0].name, "Zeta_Laser");
        assert_eq!(listed.endpoint, Some(CupsEndpoint::Unix(socket)));
        assert_eq!(stub.count(OP_CUPS_GET_PRINTERS), 1);
    }

    #[test]
    fn refused_address_forms_never_open_a_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        listener.set_nonblocking(true).expect("nonblocking");
        let port = listener.local_addr().expect("addr").port();
        let forms = [
            format!("ipps://127.0.0.1:{port}"),
            format!("IPPS://127.0.0.1:{port}/printers/x"),
            format!("https://127.0.0.1:{port}"),
            format!("HTTPS://alice:secret@127.0.0.1:{port}"),
            format!("ipps://alice@localhost:{port}"),
        ];
        let dir = tempfile::tempdir().expect("tempdir");
        let (pdf_path, _) = sample_pdf(&dir);
        let carried = CupsEndpoint::Tcp {
            host: "127.0.0.1".to_owned(),
            port,
        };
        for form in &forms {
            let client = CupsPrintClient::from_values(Some(form), None).with_timeouts(fast());
            let refused = || Err::<(), _>(PrintError::Unavailable(ENCRYPTION_UNSUPPORTED.to_owned()));
            assert_eq!(
                client.availability(),
                Err(ENCRYPTION_UNSUPPORTED.to_owned()),
                "{form}"
            );
            assert_eq!(client.list_printers().map(|_| ()), refused(), "{form}");
            assert_eq!(
                client
                    .print_via_cups(&pdf_path, "sample.pdf", &lab_options(None))
                    .map(|_| ()),
                refused(),
                "{form}"
            );
            assert_eq!(
                client
                    .print_via_cups(&pdf_path, "sample.pdf", &lab_options(Some(carried.clone())))
                    .map(|_| ()),
                refused(),
                "{form}"
            );
        }
        assert_eq!(
            listener.accept().expect_err("no connection").kind(),
            io::ErrorKind::WouldBlock
        );
    }

    #[test]
    fn address_and_encryption_values_are_refused_or_allowed_by_a_pure_function() {
        let refused = [
            (Some("ipps://print.example"), None),
            (Some("IPPS://print.example:631"), None),
            (Some("https://print.example"), None),
            (Some("HtTpS://127.0.0.1"), None),
            (Some("ipps://[::1]"), None),
            (Some("print.example:443"), None),
            (Some("ipp://print.example:443"), None),
            (Some("http://print.example:443/printers"), None),
            (Some("127.0.0.1:443"), None),
            (Some("localhost:443"), None),
            (Some("[::1]:443"), None),
            (Some("alice@print.example:443"), None),
            (Some("print.example"), Some("Required")),
            (Some("print.example"), Some("ALWAYS")),
            (Some("print.example"), Some(" always ")),
            (Some("ipp://192.0.2.9:631"), Some("required")),
            (Some("[2001:db8::1]"), Some("Required")),
        ];
        for (server, encryption) in refused {
            assert_eq!(
                CupsServer::resolve(server, encryption),
                Err(ENCRYPTION_UNSUPPORTED.to_owned()),
                "{server:?} {encryption:?}"
            );
        }
        let allowed = [
            (None, Some("Required")),
            (Some(""), Some("Always")),
            (Some("   "), Some("Always")),
            (Some("/run/cups/cups.sock"), Some("Required")),
            (Some("/run/cups/cups.sock"), Some("always")),
            (Some("localhost"), Some("Required")),
            (Some("LOCALHOST:631"), Some("Always")),
            (Some("127.0.0.1:8631"), Some("Required")),
            (Some("[::1]"), Some("Always")),
            (Some("print.example"), Some("IfRequested")),
            (Some("print.example"), Some("Never")),
            (Some("print.example"), Some("")),
            (Some("print.example"), None),
            (Some("ipp://print.example:8631"), None),
        ];
        for (server, encryption) in allowed {
            assert!(
                CupsServer::resolve(server, encryption).is_ok(),
                "{server:?} {encryption:?}"
            );
        }
    }

    #[test]
    fn encryption_demand_on_a_non_loopback_tcp_target_opens_no_connection() {
        let probe = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|socket| {
            socket.connect("192.0.2.1:9")?;
            socket.local_addr()
        });
        let Ok(local) = probe else {
            return;
        };
        let ip = local.ip();
        if ip.is_loopback() || ip.is_unspecified() {
            return;
        }
        let Ok(listener) = TcpListener::bind((ip, 0)) else {
            return;
        };
        listener.set_nonblocking(true).expect("nonblocking");
        let port = listener.local_addr().expect("addr").port();
        let target = format!("{ip}:{port}");

        let client = CupsPrintClient::from_values(Some(&target), Some("Required")).with_timeouts(fast());
        assert_eq!(client.availability(), Err(ENCRYPTION_UNSUPPORTED.to_owned()));
        assert_eq!(
            client.list_printers(),
            Err(PrintError::Unavailable(ENCRYPTION_UNSUPPORTED.to_owned()))
        );
        assert_eq!(
            listener.accept().expect_err("no connection").kind(),
            io::ErrorKind::WouldBlock
        );
    }

    #[test]
    fn loopback_with_encryption_demanded_still_connects() {
        let stub = printing_stub(Behavior::OK);
        let target = format!("127.0.0.1:{}", stub.port());
        let client = CupsPrintClient::from_values(Some(&target), Some("Required")).with_timeouts(fast());
        assert_eq!(client.availability(), Ok(PrintBackendKind::Cups));
        assert_eq!(stub.count(OP_CUPS_GET_PRINTERS), 1);
    }

    #[test]
    fn unparseable_cups_server_is_an_error_naming_the_variable_and_never_the_local_default() {
        let bad = [
            "ftp://print.example",
            "ipp://",
            "://x",
            "ipp://:631",
            "print example",
            "a,b",
            "print.example:99999",
            "print.example:abc",
            "print.example:0",
            "[::1",
            "[nothex]",
            "ldap://alice:secret@print.example",
            "alice:secret@",
        ];
        for value in bad {
            let err = CupsServer::resolve(Some(value), None).expect_err(value);
            assert_eq!(err, INVALID_CUPS_SERVER, "{value}");
            assert!(err.contains("CUPS_SERVER"));
            assert!(!err.contains("secret"));
            let client = CupsPrintClient::from_values(Some(value), None).with_timeouts(fast());
            assert_eq!(
                client.availability(),
                Err(INVALID_CUPS_SERVER.to_owned()),
                "{value}"
            );
            assert_eq!(
                client.list_printers(),
                Err(PrintError::Unavailable(INVALID_CUPS_SERVER.to_owned())),
                "{value}"
            );
        }

        for unset in [None, Some(""), Some("  ")] {
            let server = CupsServer::resolve(unset, None).expect("local default");
            assert_eq!(
                server.endpoints.last(),
                Some(&CupsEndpoint::Tcp {
                    host: "localhost".to_owned(),
                    port: 631,
                })
            );
        }
    }

    #[test]
    fn credentials_in_the_value_are_used_as_user_name_only() {
        let server = CupsServer::resolve(Some("ipp://alice:secret@print.example:8631"), None).expect("parse");
        assert_eq!(server.user.as_deref(), Some("alice"));
    }

    #[test]
    fn remote_tcp_host_is_labelled_not_encrypted_and_local_ones_are_not() {
        let remote = CupsEndpoint::Tcp {
            host: "print.example".to_owned(),
            port: 631,
        };
        assert_eq!(remote.display_host(), "print.example, not encrypted");
        let remote_port = CupsEndpoint::Tcp {
            host: "print.example".to_owned(),
            port: 8631,
        };
        assert_eq!(remote_port.display_host(), "print.example:8631, not encrypted");
        let local = CupsEndpoint::Tcp {
            host: "127.0.0.1".to_owned(),
            port: 631,
        };
        assert_eq!(local.display_host(), local_hostname());
        assert_eq!(
            CupsEndpoint::Unix(PathBuf::from("/run/cups/cups.sock")).display_host(),
            local_hostname()
        );
    }

    #[test]
    fn job_states_are_classified_for_reconciliation() {
        let snap = |state, reasons: &[&str], documents| JobSnapshot {
            state,
            reasons: reasons.iter().map(|r| (*r).to_owned()).collect(),
            documents,
        };
        for state in [3, 5, 6, 9] {
            assert!(matches!(
                classify_job(&snap(state, &[], Some(1))),
                JobVerdict::Accepted
            ));
        }
        assert!(matches!(
            classify_job(&snap(4, &["job-incoming"], Some(1))),
            JobVerdict::Empty
        ));
        assert!(matches!(classify_job(&snap(4, &[], Some(0))), JobVerdict::Empty));
        assert!(matches!(
            classify_job(&snap(4, &["job-hold-until-specified"], Some(1))),
            JobVerdict::Accepted
        ));
        assert!(matches!(classify_job(&snap(4, &[], None)), JobVerdict::Unknown));
        assert!(matches!(
            classify_job(&snap(7, &[], Some(1))),
            JobVerdict::Dead("canceled")
        ));
        assert!(matches!(
            classify_job(&snap(8, &[], Some(1))),
            JobVerdict::Dead("aborted")
        ));
        assert!(matches!(
            classify_job(&snap(99, &[], Some(1))),
            JobVerdict::Unknown
        ));
    }
    #[test]
    fn cups_client_handles_chunked_response_and_ipp_error_status() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind stub");
        let port = listener.local_addr().expect("addr").port();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let (_, body) = read_http_request(&mut stream);
            let msg = parse_ipp_message(&body).expect("ipp req");
            let ipp_resp = build_ipp_response(0x0406, msg.request_id, |enc| {
                enc.attr_str(TAG_TEXT_WITHOUT_LANGUAGE, "status-message", "printer not found");
            });
            let chunk_header = format!("{:x}\r\n", ipp_resp.len());
            let _ = stream.write_all(
                b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n",
            );
            let _ = stream.write_all(chunk_header.as_bytes());
            let _ = stream.write_all(&ipp_resp);
            let _ = stream.write_all(b"\r\n0\r\n\r\n");
            let _ = stream.flush();
        });

        let dir = tempfile::tempdir().expect("tempdir");
        let pdf_path = dir.path().join("doc.pdf");
        fs::write(&pdf_path, b"%PDF-1.4\n%%EOF\n").expect("write");

        let client = CupsPrintClient::with_server(CupsServer::from_tcp("127.0.0.1", port));
        let err = client
            .print_via_cups(
                &pdf_path,
                "doc.pdf",
                &PrintJobOptions {
                    endpoint: Some(CupsEndpoint::Tcp {
                        host: "127.0.0.1".to_owned(),
                        port,
                    }),
                    ..PrintJobOptions::single_copy("Missing")
                },
            )
            .expect_err("expected error");
        assert!(err.message().contains("printer not found"));
        assert!(matches!(err, PrintError::Failed(_)));
        handle.join().expect("join");
    }

    #[test]
    fn print_module_has_no_child_process_usage() {
        let src = include_str!("print.rs");
        let forbidden = [
            concat!("std::process", "::Command"),
            concat!("Command", "::new"),
            concat!("lp", "stat"),
            concat!("cups", "ctl"),
        ];
        for needle in forbidden {
            assert!(!src.contains(needle), "print.rs must not reference `{needle}`");
        }
    }
}
