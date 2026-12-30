use std::path::Path;

use clifexp_platform::print::{
    CupsPrintClient, PrintBackendKind, PrintError, PrintJobOptions, PrintOutcome, PrintService, PrinterList,
};

#[derive(Debug, Default)]
pub struct DesktopPrintService {
    cups: CupsPrintClient,
}

impl DesktopPrintService {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            cups: CupsPrintClient::from_env(),
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod platform {
    use std::collections::HashMap;
    use std::fs::File;
    use std::os::fd::AsFd as _;
    use std::path::Path;
    use std::sync::atomic::{AtomicU64, Ordering};

    use clifexp_platform::print::{
        CupsPrintClient, NO_PRINT_SERVICE, PrintBackendKind, PrintError, PrintOutcome, PrintService as _,
    };
    use zbus::MatchRule;
    use zbus::blocking::{Connection, MessageIterator};
    use zbus::message::Type as MessageType;
    use zbus::zvariant::{Fd, OwnedObjectPath, OwnedValue, Value};

    const PORTAL_DEST: &str = "org.freedesktop.portal.Desktop";
    const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
    const PRINT_IFACE: &str = "org.freedesktop.portal.Print";
    const REQUEST_IFACE: &str = "org.freedesktop.portal.Request";
    const PROPERTIES_IFACE: &str = "org.freedesktop.DBus.Properties";

    static HANDLE_SEQ: AtomicU64 = AtomicU64::new(1);

    fn next_handle_token(stage: &str) -> String {
        let seq = HANDLE_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        format!("clifexp_{stage}_{pid}_{seq}")
    }

    pub(super) fn sanitize_sender_name(unique_name: &str) -> String {
        unique_name.trim_start_matches(':').replace('.', "_")
    }

    pub(super) fn request_object_path(unique_name: &str, handle_token: &str) -> String {
        let sender = sanitize_sender_name(unique_name);
        format!("/org/freedesktop/portal/desktop/request/{sender}/{handle_token}")
    }

    fn portal_available() -> bool {
        let Ok(conn) = Connection::session() else {
            return false;
        };
        conn.call_method(
            Some(PORTAL_DEST),
            PORTAL_PATH,
            Some(PROPERTIES_IFACE),
            "Get",
            &(PRINT_IFACE, "version"),
        )
        .is_ok()
    }

    pub fn availability(cups: &CupsPrintClient) -> Result<PrintBackendKind, &'static str> {
        if portal_available() {
            return Ok(PrintBackendKind::Portal);
        }
        if cups.availability().is_ok() {
            return Ok(PrintBackendKind::Cups);
        }
        Err(NO_PRINT_SERVICE)
    }

    fn subscribe_response(conn: &Connection, path: &str) -> Result<MessageIterator, PrintError> {
        let rule = MatchRule::builder()
            .msg_type(MessageType::Signal)
            .interface(REQUEST_IFACE)
            .map_err(|err| PrintError::PortalUnavailable(err.to_string()))?
            .member("Response")
            .map_err(|err| PrintError::PortalUnavailable(err.to_string()))?
            .path(path)
            .map_err(|err| PrintError::PortalUnavailable(err.to_string()))?
            .build();
        MessageIterator::for_match_rule(rule, conn, None)
            .map_err(|err| PrintError::PortalUnavailable(err.to_string()))
    }

    fn wait_response(iter: MessageIterator) -> Result<(u32, HashMap<String, OwnedValue>), PrintError> {
        for item in iter {
            let msg = item.map_err(|err| PrintError::Failed(err.to_string()))?;
            if let Ok(body) = msg.body().deserialize::<(u32, HashMap<String, OwnedValue>)>() {
                return Ok(body);
            }
        }
        Err(PrintError::Failed(
            "print portal closed before responding".to_owned(),
        ))
    }

    pub fn print_via_portal(path: &Path, title: &str) -> Result<PrintOutcome, PrintError> {
        let file = File::open(path).map_err(|err| PrintError::Failed(format!("open PDF: {err}")))?;
        let conn = Connection::session().map_err(|err| PrintError::PortalUnavailable(err.to_string()))?;
        let unique = conn
            .unique_name()
            .ok_or_else(|| PrintError::PortalUnavailable("no session D-Bus unique name".to_owned()))?
            .as_str()
            .to_owned();

        let prep_token = next_handle_token("prepare");
        let prep_path = request_object_path(&unique, &prep_token);
        let prep_iter = subscribe_response(&conn, &prep_path)?;

        let empty_settings: HashMap<&str, Value<'_>> = HashMap::new();
        let empty_page_setup: HashMap<&str, Value<'_>> = HashMap::new();
        let mut prep_options: HashMap<&str, Value<'_>> = HashMap::new();
        prep_options.insert("handle_token", Value::from(prep_token.as_str()));
        prep_options.insert("modal", Value::from(true));

        let prep_reply = conn
            .call_method(
                Some(PORTAL_DEST),
                PORTAL_PATH,
                Some(PRINT_IFACE),
                "PreparePrint",
                &("", title, empty_settings, empty_page_setup, prep_options),
            )
            .map_err(|err| PrintError::PortalUnavailable(err.to_string()))?;
        let _returned_path: Result<OwnedObjectPath, _> = prep_reply.body().deserialize();

        let (prep_code, prep_results) = wait_response(prep_iter)?;
        if prep_code == 1 {
            return Ok(PrintOutcome::Cancelled);
        }
        if prep_code != 0 {
            return Err(PrintError::Failed("print dialog failed".to_owned()));
        }
        let token = prep_results
            .get("token")
            .and_then(|val| match &**val {
                Value::U32(n) => Some(*n),
                _ => None,
            })
            .ok_or_else(|| PrintError::Failed("print portal returned no token".to_owned()))?;

        let print_handle = next_handle_token("print");
        let print_path = request_object_path(&unique, &print_handle);
        let print_iter = subscribe_response(&conn, &print_path)?;

        let mut print_options: HashMap<&str, Value<'_>> = HashMap::new();
        print_options.insert("handle_token", Value::from(print_handle.as_str()));
        print_options.insert("token", Value::from(token));

        let print_reply = conn
            .call_method(
                Some(PORTAL_DEST),
                PORTAL_PATH,
                Some(PRINT_IFACE),
                "Print",
                &("", title, Fd::from(file.as_fd()), print_options),
            )
            .map_err(|err| PrintError::Failed(err.to_string()))?;
        let _returned_print_path: Result<OwnedObjectPath, _> = print_reply.body().deserialize();

        let (print_code, _) = wait_response(print_iter)?;
        match print_code {
            0 => Ok(PrintOutcome::Submitted {
                printer: None,
                job_id: None,
                host: None,
            }),
            1 => Ok(PrintOutcome::Cancelled),
            _ => Err(PrintError::Failed("print portal rejected the job".to_owned())),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn portal_request_path_formats_unique_name_and_handle_token() {
            assert_eq!(sanitize_sender_name(":1.42"), "1_42");
            assert_eq!(
                request_object_path(":1.42", "clifexp_prepare_100_1"),
                "/org/freedesktop/portal/desktop/request/1_42/clifexp_prepare_100_1"
            );
        }
    }
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
mod platform {
    use std::path::Path;

    use clifexp_platform::print::{CupsPrintClient, PrintBackendKind, PrintError, PrintOutcome};

    pub fn availability(_cups: &CupsPrintClient) -> Result<PrintBackendKind, &'static str> {
        Err("not yet available on this OS")
    }

    pub fn print_via_portal(_path: &Path, _title: &str) -> Result<PrintOutcome, PrintError> {
        Err(PrintError::Unavailable("not yet available on this OS".to_owned()))
    }
}

impl PrintService for DesktopPrintService {
    fn availability(&self) -> Result<PrintBackendKind, &'static str> {
        platform::availability(&self.cups)
    }

    fn list_printers(&self) -> Result<PrinterList, PrintError> {
        self.cups.list_printers()
    }

    fn print_via_portal(&self, path: &Path, title: &str) -> Result<PrintOutcome, PrintError> {
        platform::print_via_portal(path, title)
    }

    fn print_via_cups(
        &self,
        path: &Path,
        title: &str,
        options: &PrintJobOptions,
    ) -> Result<PrintOutcome, PrintError> {
        self.cups.print_via_cups(path, title, options)
    }
}
