//! The few network calls the launcher makes, and what their failures mean.

use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

pub const REPOSITORY: &str = "Golden-King05/March-of-Civilizations";

/// What went wrong, in terms a player can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetError {
    /// Could not reach the server at all.
    Offline(String),
    /// GitHub allows 60 unauthenticated API requests an hour per network; the raw
    /// 403 or 429 reads like an outage when it is really a rate limit.
    RateLimited,
    /// 404: for the dev manifest that means "no dev build has been published yet".
    NotFound,
    Http(u16),
}

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NetError::Offline(why) => write!(f, "couldn't reach GitHub ({why})"),
            NetError::RateLimited => write!(
                f,
                "GitHub is limiting requests from this network for a while; wait a few minutes and press Refresh"
            ),
            NetError::NotFound => write!(f, "not found"),
            NetError::Http(code) => write!(f, "GitHub answered with an error ({code})"),
        }
    }
}

/// Maps an HTTP status to a result.
pub fn classify(status: u16) -> Result<(), NetError> {
    match status {
        200..=299 => Ok(()),
        403 | 429 => Err(NetError::RateLimited),
        404 => Err(NetError::NotFound),
        other => Err(NetError::Http(other)),
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .user_agent(concat!("moc-launcher/", env!("CARGO_PKG_VERSION")))
        .build()
}

fn request(url: &str, accept: &str) -> Result<ureq::Response, NetError> {
    match agent().get(url).set("Accept", accept).call() {
        Ok(response) => Ok(response),
        Err(ureq::Error::Status(code, _)) => {
            Err(classify(code).err().unwrap_or(NetError::Http(code)))
        }
        Err(ureq::Error::Transport(transport)) => Err(NetError::Offline(transport.to_string())),
    }
}

/// Fetches a small document into memory.
pub fn get_bytes(url: &str) -> Result<Vec<u8>, NetError> {
    let mut body = Vec::new();
    request(url, "application/json")?
        .into_reader()
        .take(64 * 1024 * 1024)
        .read_to_end(&mut body)
        .map_err(|e| NetError::Offline(e.to_string()))?;
    Ok(body)
}

/// Streams a download into `sink`, counting bytes as they are written so the UI
/// can show them move. Asks for raw bytes: without `application/octet-stream`
/// GitHub's asset endpoint returns JSON metadata instead of the file.
pub fn download(
    url: &str,
    sink: &mut impl std::io::Write,
    progress: &Arc<AtomicU64>,
) -> Result<(), NetError> {
    let mut reader = request(url, "application/octet-stream")?.into_reader();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|e| NetError::Offline(e.to_string()))?;
        if read == 0 {
            return Ok(());
        }
        sink.write_all(&buffer[..read])
            .map_err(|e| NetError::Offline(e.to_string()))?;
        progress.fetch_add(read as u64, Ordering::Relaxed);
    }
}

/// The list of published releases, from the API. Rate-limited, so it is asked
/// for once at startup and again only when the player presses Refresh.
pub fn releases_url() -> String {
    format!("https://api.github.com/repos/{REPOSITORY}/releases?per_page=100")
}

/// The rolling dev build's manifest: a plain file download, not an API call, so
/// polling it every minute does not use up the API allowance.
pub fn dev_manifest_url() -> String {
    format!("https://github.com/{REPOSITORY}/releases/download/dev/dev-manifest.json")
}

/// The dev build's archive for a platform, from the one fixed tag it lives under.
pub fn dev_archive_url(archive_name: &str) -> String {
    format!("https://github.com/{REPOSITORY}/releases/download/dev/{archive_name}")
}

/// The launcher's own update manifest, read from the `launcher` branch by raw
/// file URL for the same reason.
pub fn launcher_manifest_url() -> String {
    format!("https://raw.githubusercontent.com/{REPOSITORY}/launcher/launcher/manifest.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_are_translated_into_what_the_player_can_do() {
        assert_eq!(classify(200), Ok(()));
        assert_eq!(classify(403), Err(NetError::RateLimited));
        assert_eq!(classify(429), Err(NetError::RateLimited));
        assert_eq!(classify(404), Err(NetError::NotFound));
        assert_eq!(classify(500), Err(NetError::Http(500)));
        assert!(NetError::RateLimited.to_string().contains("Refresh"));
    }

    #[test]
    fn the_dev_check_and_self_update_stay_off_the_rate_limited_api() {
        assert!(!dev_manifest_url().contains("api.github.com"));
        assert!(!launcher_manifest_url().contains("api.github.com"));
        assert!(releases_url().contains("api.github.com"));
    }

    /// Serves one canned response per connection on a local port, so the real
    /// download code runs against a real socket.
    fn serve(responses: Vec<(u16, Vec<u8>)>) -> String {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for (status, body) in responses {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut request = [0u8; 2048];
                let _ = stream.read(&mut request);
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        format!("http://{address}/file")
    }

    #[test]
    fn a_download_streams_every_byte_and_counts_them() {
        let payload: Vec<u8> = (0..300_000u32).map(|n| (n % 251) as u8).collect();
        let url = serve(vec![(200, payload.clone())]);
        let progress = Arc::new(AtomicU64::new(0));
        let mut sink = Vec::new();
        download(&url, &mut sink, &progress).unwrap();
        assert_eq!(sink, payload);
        assert_eq!(progress.load(Ordering::Relaxed), payload.len() as u64);
    }

    #[test]
    fn http_errors_come_back_as_what_they_mean() {
        let url = serve(vec![(404, b"no".to_vec()), (429, b"slow down".to_vec())]);
        let progress = Arc::new(AtomicU64::new(0));
        assert_eq!(
            download(&url, &mut Vec::new(), &progress),
            Err(NetError::NotFound)
        );
        assert_eq!(get_bytes(&url), Err(NetError::RateLimited));
    }

    #[test]
    fn an_unreachable_server_is_offline_not_a_panic() {
        // Port 1 on localhost: nothing listens there.
        let result = get_bytes("http://127.0.0.1:1/x");
        assert!(matches!(result, Err(NetError::Offline(_))), "{result:?}");
    }
}
