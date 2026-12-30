use std::fmt::Write as _;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

pub const NO_PRINT_SERVICE: &str = "no print service (portal or CUPS)";
pub const MAX_COPIES: u32 = 999;

const DEFAULT_CUPS_PORT: u16 = 631;
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
const PRINT_TIMEOUT: Duration = Duration::from_secs(15);

const IPP_VERSION_MAJOR: u8 = 1;
const IPP_VERSION_MINOR: u8 = 1;

const OP_PRINT_JOB: u16 = 0x0002;
const OP_CUPS_GET_DEFAULT: u16 = 0x4001;
const OP_CUPS_GET_PRINTERS: u16 = 0x4002;

const STATUS_OK_MAX: u16 = 0x00FF;
const STATUS_NOT_FOUND: u16 = 0x0406;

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
}

impl PrintJobOptions {
    #[must_use]
    pub fn single_copy(printer: impl Into<String>) -> Self {
        Self {
            printer: printer.into(),
            copies: 1,
            page_ranges: Vec::new(),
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
}

impl PrintError {
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            Self::Unavailable(msg) | Self::PortalUnavailable(msg) | Self::Failed(msg) => msg,
        }
    }
}

pub trait PrintService: Send + Sync + 'static {
    fn availability(&self) -> Result<PrintBackendKind, &'static str>;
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
                    host.clone()
                } else {
                    format!("{host}:{port}")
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
    #[must_use]
    pub fn from_env() -> Self {
        if let Ok(raw) = std::env::var("CUPS_SERVER") {
            let trimmed = raw.trim();
            if !trimmed.is_empty()
                && let Some(parsed) = Self::parse(trimmed)
            {
                return parsed;
            }
        }
        Self::default_local()
    }

    #[must_use]
    pub fn default_local() -> Self {
        let mut endpoints = Vec::new();
        #[cfg(unix)]
        {
            for candidate in ["/run/cups/cups.sock", "/var/run/cups/cups.sock"] {
                let path = PathBuf::from(candidate);
                if path.exists() {
                    endpoints.push(CupsEndpoint::Unix(path));
                }
            }
        }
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

    #[must_use]
    pub fn parse(spec: &str) -> Option<Self> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return None;
        }
        if trimmed.starts_with('/') {
            return Some(Self {
                endpoints: vec![CupsEndpoint::Unix(PathBuf::from(trimmed))],
                user: current_user(),
            });
        }
        let rest = trimmed
            .strip_prefix("ipp://")
            .or_else(|| trimmed.strip_prefix("http://"))
            .or_else(|| trimmed.strip_prefix("ipps://"))
            .or_else(|| trimmed.strip_prefix("https://"))
            .unwrap_or(trimmed);
        let authority = rest.split('/').next().unwrap_or("");
        if authority.is_empty() {
            return None;
        }
        let (user, host_port) = match authority.rsplit_once('@') {
            Some((u, hp)) if !u.is_empty() => (Some(u.to_owned()), hp),
            _ => (current_user(), authority),
        };
        let (host, port) = parse_host_port(host_port)?;
        Some(Self {
            endpoints: vec![CupsEndpoint::Tcp { host, port }],
            user,
        })
    }
}

fn parse_host_port(input: &str) -> Option<(String, u16)> {
    if let Some(rest) = input.strip_prefix('[') {
        let (host, tail) = rest.split_once(']')?;
        if host.is_empty() {
            return None;
        }
        if tail.is_empty() {
            return Some((host.to_owned(), DEFAULT_CUPS_PORT));
        }
        let port = tail.strip_prefix(':')?.parse::<u16>().ok()?;
        return Some((host.to_owned(), port));
    }
    if let Some((host, port_str)) = input.rsplit_once(':')
        && !host.is_empty()
        && !host.contains(':')
        && let Ok(port) = port_str.parse::<u16>()
    {
        return Some((host.to_owned(), port));
    }
    if input.is_empty() {
        return None;
    }
    Some((input.to_owned(), DEFAULT_CUPS_PORT))
}

fn is_loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1"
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

#[derive(Debug, Clone)]
pub struct CupsPrintClient {
    server: Option<CupsServer>,
}

impl Default for CupsPrintClient {
    fn default() -> Self {
        Self::from_env()
    }
}

impl CupsPrintClient {
    #[must_use]
    pub const fn from_env() -> Self {
        Self { server: None }
    }

    #[must_use]
    pub const fn with_server(server: CupsServer) -> Self {
        Self { server: Some(server) }
    }

    fn resolve_server(&self) -> CupsServer {
        self.server.clone().unwrap_or_else(CupsServer::from_env)
    }

    fn send_ipp(
        &self,
        resource: &str,
        timeout: Duration,
        build: impl Fn(&CupsEndpoint, Option<&str>) -> Vec<u8>,
    ) -> Result<(IppMessage, CupsEndpoint), PrintError> {
        let server = self.resolve_server();
        let mut last_err = String::from(NO_PRINT_SERVICE);
        for endpoint in &server.endpoints {
            let body = build(endpoint, server.user.as_deref());
            match exchange_http_ipp(endpoint, resource, &body, timeout) {
                Ok(raw) => {
                    let msg = parse_ipp_message(&raw).map_err(PrintError::Failed)?;
                    return Ok((msg, endpoint.clone()));
                }
                Err(err) => {
                    last_err = err;
                }
            }
        }
        Err(PrintError::Unavailable(last_err))
    }
}

impl PrintService for CupsPrintClient {
    fn availability(&self) -> Result<PrintBackendKind, &'static str> {
        let req = build_get_printers_request(1);
        match self.send_ipp("/", PROBE_TIMEOUT, |_, _| req.clone()) {
            Ok((msg, _)) if msg.code <= STATUS_OK_MAX || msg.code == STATUS_NOT_FOUND => {
                Ok(PrintBackendKind::Cups)
            }
            _ => Err(NO_PRINT_SERVICE),
        }
    }

    fn list_printers(&self) -> Result<PrinterList, PrintError> {
        let get_printers_req = build_get_printers_request(1);
        let (printers_msg, endpoint) =
            match self.send_ipp("/", PROBE_TIMEOUT, |_, _| get_printers_req.clone()) {
                Ok(pair) => pair,
                Err(PrintError::Unavailable(_)) => {
                    return Err(PrintError::Unavailable(NO_PRINT_SERVICE.to_owned()));
                }
                Err(err) => return Err(err),
            };
        if printers_msg.code == STATUS_NOT_FOUND {
            return Ok(PrinterList {
                printers: Vec::new(),
                host: endpoint.display_host(),
            });
        }
        if printers_msg.code > STATUS_OK_MAX {
            let detail = ipp_status_message(&printers_msg);
            return Err(PrintError::Failed(format!(
                "CUPS Get-Printers failed (0x{:04x}): {detail}",
                printers_msg.code
            )));
        }

        let default_name = query_default_printer(&endpoint, PROBE_TIMEOUT);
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
        let pdf_bytes = fs::read(path).map_err(|err| PrintError::Failed(format!("read PDF: {err}")))?;
        let resource = format!("/printers/{}", encode_uri_segment(printer));
        let (resp, endpoint) = self
            .send_ipp(&resource, PRINT_TIMEOUT, |ep, user| {
                build_print_job_request(1, &ep.printer_uri(printer), user, title, options, &pdf_bytes)
            })
            .map_err(|err| match err {
                PrintError::Unavailable(_) => PrintError::Unavailable(NO_PRINT_SERVICE.to_owned()),
                other => other,
            })?;
        if resp.code > STATUS_OK_MAX {
            let detail = ipp_status_message(&resp);
            return Err(PrintError::Failed(format!(
                "CUPS Print-Job failed (0x{:04x}): {detail}",
                resp.code
            )));
        }
        let job_id = resp
            .groups
            .iter()
            .filter(|g| g.tag == TAG_JOB_ATTRIBUTES)
            .find_map(|g| g.first_i32("job-id"))
            .and_then(|v| u32::try_from(v).ok());
        Ok(PrintOutcome::Submitted {
            printer: Some(printer.to_owned()),
            job_id,
            host: Some(endpoint.display_host()),
        })
    }
}

fn query_default_printer(endpoint: &CupsEndpoint, timeout: Duration) -> Option<String> {
    let req = build_get_default_request(2);
    let raw = exchange_http_ipp(endpoint, "/", &req, timeout).ok()?;
    let msg = parse_ipp_message(&raw).ok()?;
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

fn build_print_job_request(
    request_id: u32,
    printer_uri: &str,
    user: Option<&str>,
    job_name: &str,
    options: &PrintJobOptions,
    pdf_bytes: &[u8],
) -> Vec<u8> {
    let mut enc = IppEncoder::new(OP_PRINT_JOB, request_id);
    enc.group(TAG_OPERATION_ATTRIBUTES);
    enc.attr_str(TAG_CHARSET, "attributes-charset", "utf-8");
    enc.attr_str(TAG_NATURAL_LANGUAGE, "attributes-natural-language", "en");
    enc.attr_str(TAG_URI, "printer-uri", printer_uri);
    if let Some(user) = user
        && !user.is_empty()
    {
        enc.attr_str(TAG_NAME_WITHOUT_LANGUAGE, "requesting-user-name", user);
    }
    if !job_name.is_empty() {
        enc.attr_str(TAG_NAME_WITHOUT_LANGUAGE, "job-name", job_name);
    }
    enc.attr_str(TAG_MIME_MEDIA_TYPE, "document-format", "application/pdf");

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
    enc.finish(pdf_bytes)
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

fn exchange_http_ipp(
    endpoint: &CupsEndpoint,
    resource: &str,
    ipp_body: &[u8],
    timeout: Duration,
) -> Result<Vec<u8>, String> {
    let host_header = endpoint.host_header();
    match endpoint {
        #[cfg(unix)]
        CupsEndpoint::Unix(path) => {
            let mut stream = UnixStream::connect(path).map_err(|err| format!("{}: {err}", path.display()))?;
            let _ = stream.set_read_timeout(Some(timeout));
            let _ = stream.set_write_timeout(Some(timeout));
            send_http_ipp(&mut stream, &host_header, resource, ipp_body)
        }
        #[cfg(not(unix))]
        CupsEndpoint::Unix(_) => Err("Unix domain sockets are not supported on this OS".to_owned()),
        CupsEndpoint::Tcp { host, port } => {
            let addrs: Vec<SocketAddr> = (host.as_str(), *port)
                .to_socket_addrs()
                .map_err(|err| format!("{host}:{port}: {err}"))?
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
            Err(format!("{host}:{port}: {last_err}"))
        }
    }
}

fn send_http_ipp<S: Read + Write>(
    stream: &mut S,
    host_header: &str,
    resource: &str,
    ipp_body: &[u8],
) -> Result<Vec<u8>, String> {
    let header = format!(
        "POST {resource} HTTP/1.1\r\nHost: {host_header}\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        ipp_body.len()
    );
    stream
        .write_all(header.as_bytes())
        .and_then(|()| stream.write_all(ipp_body))
        .and_then(|()| stream.flush())
        .map_err(|err| format!("IPP write failed: {err}"))?;

    let mut reader = BufReader::new(stream);
    let (status, content_length, chunked) = read_http_headers(&mut reader)?;
    if status != 200 {
        return Err(format!("CUPS HTTP status {status}"));
    }
    if chunked {
        read_chunked_body(&mut reader)
    } else if let Some(len) = content_length {
        let mut body = vec![0u8; len];
        reader
            .read_exact(&mut body)
            .map_err(|err| format!("IPP read body failed: {err}"))?;
        Ok(body)
    } else {
        let mut body = Vec::new();
        reader
            .read_to_end(&mut body)
            .map_err(|err| format!("IPP read body failed: {err}"))?;
        Ok(body)
    }
}

fn read_http_headers<R: BufRead>(reader: &mut R) -> Result<(u16, Option<usize>, bool), String> {
    loop {
        let mut status_line = String::new();
        let n = reader
            .read_line(&mut status_line)
            .map_err(|err| format!("IPP read status failed: {err}"))?;
        if n == 0 {
            return Err("empty HTTP response from CUPS".to_owned());
        }
        let status = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|code| code.parse::<u16>().ok())
            .ok_or_else(|| format!("malformed HTTP status line: {}", status_line.trim()))?;
        let mut content_length = None;
        let mut chunked = false;
        loop {
            let mut line = String::new();
            let read = reader
                .read_line(&mut line)
                .map_err(|err| format!("IPP read header failed: {err}"))?;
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
        return Ok((status, content_length, chunked));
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
    pub availability: Result<PrintBackendKind, &'static str>,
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
            availability: Err(NO_PRINT_SERVICE),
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
    fn availability(&self) -> Result<PrintBackendKind, &'static str> {
        self.availability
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
mod tests {
    use std::net::TcpListener;
    use std::sync::Arc;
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
    fn ipp_request_and_response_round_trip() {
        let opts = PrintJobOptions {
            printer: "Office Laser".to_owned(),
            copies: 3,
            page_ranges: vec![PageRange { start: 1, end: 2 }, PageRange { start: 5, end: 5 }],
        };
        let pdf = b"%PDF-1.7\n%%EOF\n";
        let raw = build_print_job_request(
            7,
            "ipp://localhost:631/printers/Office%20Laser",
            Some("alice"),
            "report.pdf",
            &opts,
            pdf,
        );
        let parsed = parse_ipp_message(&raw).expect("parse request");
        assert_eq!(parsed.version, (1, 1));
        assert_eq!(parsed.code, OP_PRINT_JOB);
        assert_eq!(parsed.request_id, 7);
        assert_eq!(parsed.payload, pdf);
        let op = &parsed.groups[0];
        assert_eq!(op.tag, TAG_OPERATION_ATTRIBUTES);
        assert_eq!(op.first_str("document-format"), Some("application/pdf"));
        assert_eq!(op.first_str("job-name"), Some("report.pdf"));
        assert_eq!(op.first_str("requesting-user-name"), Some("alice"));
        let job = &parsed.groups[1];
        assert_eq!(job.tag, TAG_JOB_ATTRIBUTES);
        assert_eq!(job.first_i32("copies"), Some(3));
        assert_eq!(
            job.all_ranges("page-ranges"),
            vec![PageRange { start: 1, end: 2 }, PageRange { start: 5, end: 5 },]
        );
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

    #[test]
    fn cups_client_lists_printers_default_first_and_submits_pdf_to_local_ipp_stub() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind stub");
        let port = listener.local_addr().expect("addr").port();
        let captured = Arc::new(Mutex::new(Vec::<(String, IppMessage)>::new()));
        let captured_srv = Arc::clone(&captured);

        let handle = thread::spawn(move || {
            for _ in 0..4 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let (path, body) = read_http_request(&mut stream);
                let msg = parse_ipp_message(&body).expect("ipp req");
                let req_id = msg.request_id;
                let op = msg.code;
                captured_srv.lock().expect("lock").push((path, msg));

                let ipp_resp = match op {
                    OP_CUPS_GET_PRINTERS => build_ipp_response(0x0000, req_id, |enc| {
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
                    }),
                    OP_CUPS_GET_DEFAULT => build_ipp_response(0x0000, req_id, |enc| {
                        enc.group(TAG_PRINTER_ATTRIBUTES);
                        enc.attr_str(TAG_NAME_WITHOUT_LANGUAGE, "printer-name", "Zeta_Laser");
                    }),
                    OP_PRINT_JOB => build_ipp_response(0x0000, req_id, |enc| {
                        enc.group(TAG_JOB_ATTRIBUTES);
                        enc.attr_i32(TAG_INTEGER, "job-id", 77);
                    }),
                    _ => build_ipp_response(0x0501, req_id, |_| {}),
                };
                let http = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    ipp_resp.len()
                );
                let _ = stream.write_all(http.as_bytes());
                let _ = stream.write_all(&ipp_resp);
                let _ = stream.flush();
            }
        });

        let client = CupsPrintClient::with_server(CupsServer::from_tcp("127.0.0.1", port));
        assert_eq!(client.availability(), Ok(PrintBackendKind::Cups));

        let listed = client.list_printers().expect("list printers");
        assert_eq!(listed.printers.len(), 2);
        assert_eq!(listed.printers[0].name, "Zeta_Laser");
        assert!(listed.printers[0].is_default);
        assert_eq!(listed.printers[1].name, "Alpha_Inkjet");
        assert!(!listed.printers[1].is_default);

        let dir = tempfile::tempdir().expect("tempdir");
        let pdf_path = dir.path().join("sample.pdf");
        let pdf_bytes = b"%PDF-1.4\n1 0 obj <<>> endobj\n%%EOF\n";
        fs::write(&pdf_path, pdf_bytes).expect("write pdf");

        let opts = PrintJobOptions {
            printer: "Zeta_Laser".to_owned(),
            copies: 2,
            page_ranges: vec![PageRange { start: 1, end: 3 }],
        };
        let outcome = client
            .print_via_cups(&pdf_path, "sample.pdf", &opts)
            .expect("print job");
        assert_eq!(
            outcome,
            PrintOutcome::Submitted {
                printer: Some("Zeta_Laser".to_owned()),
                job_id: Some(77),
                host: Some(local_hostname()),
            }
        );

        handle.join().expect("stub thread");
        let requests = captured.lock().expect("lock");
        let (path, print_req) = requests.last().expect("print request");
        assert_eq!(path, "/printers/Zeta_Laser");
        assert_eq!(print_req.code, OP_PRINT_JOB);
        assert_eq!(print_req.payload, pdf_bytes);
        assert_eq!(
            print_req.groups[0].first_str("document-format"),
            Some("application/pdf")
        );
        assert_eq!(print_req.groups[0].first_str("job-name"), Some("sample.pdf"));
        assert_eq!(print_req.groups[1].first_i32("copies"), Some(2));
        assert_eq!(
            print_req.groups[1].all_ranges("page-ranges"),
            vec![PageRange { start: 1, end: 3 }]
        );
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
            .print_via_cups(&pdf_path, "doc.pdf", &PrintJobOptions::single_copy("Missing"))
            .expect_err("expected error");
        assert!(err.message().contains("printer not found"));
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
