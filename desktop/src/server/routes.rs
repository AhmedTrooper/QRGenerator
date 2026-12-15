use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::task::{Context, Poll};

use axum::Json;
use axum::Router;
use axum::body::Body;
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncSeekExt, ReadBuf, SeekFrom};
use tokio_util::io::ReaderStream;

use crate::network;
use crate::server::ShareState;

const STREAM_CHUNK_BYTES: usize = 64 * 1024;

#[derive(Debug, Deserialize, Default)]
pub struct FileQuery {
    pub download: Option<u8>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
    pub shared_files: usize,
    pub shared_texts: usize,
    pub active_streams: usize,
    pub total_downloads: u64,
    pub total_bytes_streamed: u64,
}

/// Builds the pure Axum HTTP file-streaming and plain-text router (zero web UI).
pub fn build_router(state: Arc<ShareState>) -> Router {
    Router::new()
        .route("/health", get(health_handler))
        .route("/f/{token}", get(stream_file_token))
        .route("/f/{token}/{filename}", get(stream_file_named))
        .route("/t/{token}", get(plain_text_handler))
        .with_state(state)
}

async fn health_handler(State(state): State<Arc<ShareState>>) -> Json<HealthResponse> {
    let stats = state.stats();
    Json(HealthResponse {
        status: "ok".to_string(),
        shared_files: stats.shared_files,
        shared_texts: stats.shared_texts,
        active_streams: stats.active_streams,
        total_downloads: stats.total_downloads,
        total_bytes_streamed: stats.total_bytes_streamed,
    })
}

async fn plain_text_handler(
    State(state): State<Arc<ShareState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(token): Path<String>,
) -> Response {
    let Some(entry) = state.get_text(&token) else {
        return (StatusCode::NOT_FOUND, "Text token not found").into_response();
    };

    entry.reads.fetch_add(1, Ordering::Relaxed);
    state.record_event(
        "TEXT READ",
        peer.ip().to_string(),
        format!("{} chars", entry.content.chars().count()),
    );

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    (StatusCode::OK, headers, entry.content).into_response()
}

async fn stream_file_token(
    State(state): State<Arc<ShareState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(token): Path<String>,
    Query(query): Query<FileQuery>,
    headers: HeaderMap,
) -> Response {
    stream_file_inner(state, Some(peer), token, query, headers).await
}

async fn stream_file_named(
    State(state): State<Arc<ShareState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path((token, _filename)): Path<(String, String)>,
    Query(query): Query<FileQuery>,
    headers: HeaderMap,
) -> Response {
    stream_file_inner(state, Some(peer), token, query, headers).await
}

async fn stream_file_inner(
    state: Arc<ShareState>,
    peer: Option<SocketAddr>,
    token: String,
    query: FileQuery,
    req_headers: HeaderMap,
) -> Response {
    let Some(entry) = state.get_file(&token) else {
        return (StatusCode::NOT_FOUND, "Shared file token not found").into_response();
    };

    let mut file = match tokio::fs::File::open(&entry.path).await {
        Ok(file) => file,
        Err(_) => return (StatusCode::NOT_FOUND, "File no longer accessible").into_response(),
    };

    let metadata = match file.metadata().await {
        Ok(meta) => meta,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "Metadata error").into_response(),
    };
    let file_size = metadata.len();

    let force_download = query.download == Some(1) || entry.force_download;
    let disposition = build_content_disposition(&entry.file_name, force_download);

    let content_type = HeaderValue::from_str(&entry.mime_type)
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));

    // Parse optional RFC 9110 Range header (`bytes=...`).
    let range_header = req_headers.get(header::RANGE).and_then(|v| v.to_str().ok());

    let (status, start, length) = match range_header {
        Some(raw) => match parse_byte_range(raw, file_size) {
            Ok(Some((start, end))) => (StatusCode::PARTIAL_CONTENT, start, end - start + 1),
            Ok(None) => (StatusCode::OK, 0, file_size),
            Err(()) => {
                let mut resp_headers = HeaderMap::new();
                if let Ok(val) = HeaderValue::from_str(&format!("bytes */{file_size}")) {
                    resp_headers.insert(header::CONTENT_RANGE, val);
                }
                return (
                    StatusCode::RANGE_NOT_SATISFIABLE,
                    resp_headers,
                    "Requested byte range is not satisfiable",
                )
                    .into_response();
            }
        },
        None => (StatusCode::OK, 0, file_size),
    };

    if start > 0 && file.seek(SeekFrom::Start(start)).await.is_err() {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Failed to seek file").into_response();
    }

    if start == 0 {
        entry.downloads.fetch_add(1, Ordering::Relaxed);
        let peer_label = peer
            .map(|p| p.ip().to_string())
            .unwrap_or_else(|| "client".to_string());
        state.record_event(
            if force_download { "DOWNLOAD" } else { "STREAM" },
            entry.file_name.clone(),
            format!("-> {peer_label} ({})", network::format_bytes(file_size)),
        );
    }

    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(header::CONTENT_TYPE, content_type);
    resp_headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    resp_headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if let Ok(val) = HeaderValue::from_str(&disposition) {
        resp_headers.insert(header::CONTENT_DISPOSITION, val);
    }
    if let Ok(val) = HeaderValue::from_str(&length.to_string()) {
        resp_headers.insert(header::CONTENT_LENGTH, val);
    }
    if status == StatusCode::PARTIAL_CONTENT {
        let end = start + length - 1;
        if let Ok(val) = HeaderValue::from_str(&format!("bytes {start}-{end}/{file_size}")) {
            resp_headers.insert(header::CONTENT_RANGE, val);
        }
    }

    if length == 0 {
        return (status, resp_headers, Body::empty()).into_response();
    }

    let limited_reader = TrackedReader::new(
        file.take(length),
        Arc::clone(&entry.bytes_streamed),
        Arc::clone(&entry.active_streams),
    );
    let reader_stream = ReaderStream::with_capacity(limited_reader, STREAM_CHUNK_BYTES);

    (status, resp_headers, Body::from_stream(reader_stream)).into_response()
}

/// Parses a single HTTP `Range: bytes=...` header value against `total_len`.
/// Returns `Ok(None)` when the unit is non-bytes, `Ok(Some((start, end_inclusive)))` on valid range,
/// or `Err(())` for `416 Range Not Satisfiable`.
pub fn parse_byte_range(header_val: &str, total_len: u64) -> Result<Option<(u64, u64)>, ()> {
    let trimmed = header_val.trim();
    let Some(spec) = trimmed.strip_prefix("bytes=") else {
        return Ok(None);
    };
    if total_len == 0 || spec.contains(',') {
        return Err(());
    }

    let Some((start_str, end_str)) = spec.split_once('-') else {
        return Err(());
    };

    let start_str = start_str.trim();
    let end_str = end_str.trim();

    if start_str.is_empty() {
        let suffix_len: u64 = end_str.parse().map_err(|_| ())?;
        if suffix_len == 0 {
            return Err(());
        }
        let start = total_len.saturating_sub(suffix_len);
        return Ok(Some((start, total_len - 1)));
    }

    let start: u64 = start_str.parse().map_err(|_| ())?;
    if start >= total_len {
        return Err(());
    }

    let end = if end_str.is_empty() {
        total_len - 1
    } else {
        let requested_end: u64 = end_str.parse().map_err(|_| ())?;
        if requested_end < start {
            return Err(());
        }
        requested_end.min(total_len - 1)
    };

    Ok(Some((start, end)))
}

fn build_content_disposition(file_name: &str, force_download: bool) -> String {
    let kind = if force_download {
        "attachment"
    } else {
        "inline"
    };
    let ascii_fallback: String = file_name
        .chars()
        .map(|c| match c {
            '"' | '\\' | '\r' | '\n' => '_',
            c if c.is_ascii() && !c.is_control() => c,
            _ => '_',
        })
        .collect();
    let utf8_encoded = utf8_percent_encode(file_name, NON_ALPHANUMERIC).to_string();
    format!("{kind}; filename=\"{ascii_fallback}\"; filename*=UTF-8''{utf8_encoded}")
}

/// AsyncRead wrapper that atomically records streamed bytes and active streams.
struct TrackedReader<R> {
    inner: R,
    bytes_streamed: Arc<AtomicU64>,
    active_streams: Arc<AtomicUsize>,
}

impl<R> TrackedReader<R> {
    fn new(inner: R, bytes_streamed: Arc<AtomicU64>, active_streams: Arc<AtomicUsize>) -> Self {
        active_streams.fetch_add(1, Ordering::Relaxed);
        Self {
            inner,
            bytes_streamed,
            active_streams,
        }
    }
}

impl<R> Drop for TrackedReader<R> {
    fn drop(&mut self) {
        self.active_streams.fetch_sub(1, Ordering::Relaxed);
    }
}

impl<R: AsyncRead + Unpin> AsyncRead for TrackedReader<R> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        let poll = Pin::new(&mut self.inner).poll_read(cx, buf);
        if let Poll::Ready(Ok(())) = &poll {
            let delta = buf.filled().len().saturating_sub(before) as u64;
            if delta > 0 {
                self.bytes_streamed.fetch_add(delta, Ordering::Relaxed);
            }
        }
        poll
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::{ServerController, ServerStatus};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn parses_valid_and_invalid_byte_ranges() {
        assert_eq!(parse_byte_range("bytes=0-9", 100), Ok(Some((0, 9))));
        assert_eq!(parse_byte_range("bytes=50-", 100), Ok(Some((50, 99))));
        assert_eq!(parse_byte_range("bytes=-12", 100), Ok(Some((88, 99))));
        assert_eq!(parse_byte_range("bytes=0-500", 100), Ok(Some((0, 99))));
        assert_eq!(parse_byte_range("items=0-5", 100), Ok(None));
        assert_eq!(parse_byte_range("bytes=100-110", 100), Err(()));
        assert_eq!(parse_byte_range("bytes=20-10", 100), Err(()));
        assert_eq!(parse_byte_range("bytes=0-0", 0), Err(()));
    }

    async fn http_get(port: u16, path_and_query: &str, range: Option<&str>) -> (String, Vec<u8>) {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("connect");
        let mut req = format!(
            "GET {path_and_query} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n"
        );
        if let Some(r) = range {
            req.push_str(&format!("Range: {r}\r\n"));
        }
        req.push_str("\r\n");
        stream.write_all(req.as_bytes()).await.expect("write");

        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).await.expect("read");
        let split = buf
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("http headers");
        let head = String::from_utf8_lossy(&buf[..split]).to_string();
        let body = buf[split + 4..].to_vec();
        (head, body)
    }

    #[test]
    fn streams_files_ranges_and_plain_text_over_axum() {
        let temp_path = std::env::temp_dir().join(format!(
            "qrgenerator_stream_test_{}.txt",
            std::process::id()
        ));
        std::fs::write(&temp_path, b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ").expect("write temp");

        let state = Arc::new(ShareState::new());
        let file_snap = state.add_file(temp_path.clone(), false).expect("add file");
        let text_token = state.upsert_active_text("https://gpui.rs/docs/".to_string());

        let controller = ServerController::new(Arc::clone(&state));
        let status = controller.start(0).expect("start server");
        let port = match status {
            ServerStatus::Running { port, .. } => port,
            other => panic!("unexpected status: {other:?}"),
        };

        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();

        rt.block_on(async {
            let (head, body) = http_get(port, "/health", None).await;
            assert!(head.starts_with("HTTP/1.1 200 OK"));
            let health: HealthResponse = serde_json::from_slice(&body).expect("health json");
            assert_eq!(health.status, "ok");
            assert_eq!(health.shared_files, 1);

            let (head, body) = http_get(port, &format!("/f/{}", file_snap.token), None).await;
            assert!(head.starts_with("HTTP/1.1 200 OK"));
            assert!(head.to_ascii_lowercase().contains("accept-ranges: bytes"));
            assert_eq!(body, b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ");

            let (head, body) = http_get(
                port,
                &format!("/f/{}/sample.txt", file_snap.token),
                Some("bytes=10-15"),
            )
            .await;
            assert!(head.starts_with("HTTP/1.1 206 Partial Content"));
            assert!(
                head.to_ascii_lowercase()
                    .contains("content-range: bytes 10-15/36")
            );
            assert_eq!(body, b"ABCDEF");

            let (head, _) = http_get(
                port,
                &format!("/f/{}", file_snap.token),
                Some("bytes=999-1000"),
            )
            .await;
            assert!(head.starts_with("HTTP/1.1 416"));

            let (head, _) =
                http_get(port, &format!("/f/{}?download=1", file_snap.token), None).await;
            assert!(head.starts_with("HTTP/1.1 200 OK"));
            assert!(
                head.to_ascii_lowercase()
                    .contains("content-disposition: attachment")
            );

            let (head, body) = http_get(port, &format!("/t/{text_token}"), None).await;
            assert!(head.starts_with("HTTP/1.1 200 OK"));
            assert_eq!(body, b"https://gpui.rs/docs/");

            let (head, _) = http_get(port, "/f/nonexistent_token", None).await;
            assert!(head.starts_with("HTTP/1.1 404"));
        });

        controller.stop();
        let _ = std::fs::remove_file(&temp_path);
    }
}
