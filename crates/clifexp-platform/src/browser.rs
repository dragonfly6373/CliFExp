//! Opens web addresses in the default browser (T050).

use std::io;

const SCHEMES: [&str; 2] = ["https://", "http://"];

/// Whether `url` is an `http://` or `https://` address the browser may open.
#[must_use]
pub fn is_web_url(url: &str) -> bool {
    SCHEMES.iter().any(|scheme| {
        url.len() > scheme.len()
            && url
                .get(..scheme.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(scheme))
    }) && !url.chars().any(char::is_control)
}

/// Opens `url` in the default browser without starting a shell.
///
/// # Errors
/// Returns `InvalidInput` for anything but an `http://` or `https://` address, or the launcher's error.
pub fn open_url(url: &str) -> io::Result<()> {
    if !is_web_url(url) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not an http(s) address",
        ));
    }
    webbrowser::open(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_http_addresses_are_opened() {
        assert!(is_web_url("https://example.com/a?b=1"));
        assert!(is_web_url("HTTP://example.com"));
        for url in [
            "file:///etc/passwd",
            "https://",
            "javascript:alert(1)",
            "ftp://x",
            "https://a\nb",
        ] {
            assert!(!is_web_url(url), "{url}");
            if !url.starts_with("https://a") {
                assert_eq!(
                    open_url(url).map_err(|err| err.kind()),
                    Err(io::ErrorKind::InvalidInput)
                );
            }
        }
    }
}
