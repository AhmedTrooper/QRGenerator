pub mod routes;

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::{Context, bail};
use rand::RngCore;
use tokio::sync::oneshot;

use crate::network;

const MAX_RECENT_EVENTS: usize = 24;

/// A local file registered for LAN HTTP streaming via Axum.
#[derive(Clone, Debug)]
pub struct SharedFileEntry {
    pub token: String,
    pub path: PathBuf,
    pub file_name: String,
    pub size_bytes: u64,
    pub mime_type: String,
    pub force_download: bool,
    pub downloads: Arc<AtomicU64>,
    pub bytes_streamed: Arc<AtomicU64>,
    pub active_streams: Arc<AtomicUsize>,
}

/// Snapshot of a shared file's metrics for UI rendering.
#[derive(Clone, Debug)]
pub struct SharedFileSnapshot {
    pub token: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub mime_type: String,
    pub force_download: bool,
    pub downloads: u64,
    pub bytes_streamed: u64,
    pub active_streams: usize,
}

impl From<&SharedFileEntry> for SharedFileSnapshot {
    fn from(entry: &SharedFileEntry) -> Self {
        Self {
            token: entry.token.clone(),
            file_name: entry.file_name.clone(),
            size_bytes: entry.size_bytes,
            mime_type: entry.mime_type.clone(),
            force_download: entry.force_download,
            downloads: entry.downloads.load(Ordering::Relaxed),
            bytes_streamed: entry.bytes_streamed.load(Ordering::Relaxed),
            active_streams: entry.active_streams.load(Ordering::Relaxed),
        }
    }
}

/// A text or URL entry exposed at `GET /t/{token}` as plain UTF-8 text.
#[derive(Clone, Debug)]
pub struct SharedTextEntry {
    pub content: String,
    pub reads: Arc<AtomicU64>,
}

/// Recent transfer event observed by the Axum server and shown in desktop UI.
#[derive(Clone, Debug)]
pub struct TransferEvent {
    pub kind: String,
    pub target: String,
    pub detail: String,
}

/// Aggregate counters across all active shares.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServerStats {
    pub shared_files: usize,
    pub shared_texts: usize,
    pub active_streams: usize,
    pub total_downloads: u64,
    pub total_bytes_streamed: u64,
}

/// Thread-safe state shared in-process between the GPUI desktop app and Axum handlers.
#[derive(Debug, Default)]
pub struct ShareState {
    files: RwLock<Vec<SharedFileEntry>>,
    texts: RwLock<HashMap<String, SharedTextEntry>>,
    active_text_token: RwLock<Option<String>>,
    events: RwLock<VecDeque<TransferEvent>>,
}

impl ShareState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers either a regular file or up to 32 immediate non-hidden regular files in a folder.
    pub fn add_path(
        &self,
        path: PathBuf,
        force_download: bool,
    ) -> anyhow::Result<Vec<SharedFileSnapshot>> {
        let canonical = std::fs::canonicalize(&path)
            .with_context(|| format!("Cannot access {}", path.display()))?;
        let meta = std::fs::metadata(&canonical)
            .with_context(|| format!("Cannot read metadata for {}", canonical.display()))?;

        if meta.is_file() {
            return Ok(vec![self.add_file(canonical, force_download)?]);
        }

        if meta.is_dir() {
            let mut entries: Vec<PathBuf> = std::fs::read_dir(&canonical)
                .with_context(|| format!("Cannot read folder {}", canonical.display()))?
                .filter_map(|res| res.ok())
                .map(|entry| entry.path())
                .filter(|p| {
                    let is_hidden = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with('.'));
                    !is_hidden && p.is_file()
                })
                .collect();

            entries.sort();
            entries.truncate(32);

            if entries.is_empty() {
                bail!("Folder {} contains no regular files", canonical.display());
            }

            let mut added = Vec::with_capacity(entries.len());
            for child in entries {
                added.push(self.add_file(child, force_download)?);
            }
            return Ok(added);
        }

        bail!("{} is not a regular file or folder", canonical.display());
    }

    /// Registers a regular local file for HTTP range streaming.
    pub fn add_file(
        &self,
        path: PathBuf,
        force_download: bool,
    ) -> anyhow::Result<SharedFileSnapshot> {
        let canonical = std::fs::canonicalize(&path)
            .with_context(|| format!("Cannot access file {}", path.display()))?;
        let meta = std::fs::metadata(&canonical)
            .with_context(|| format!("Cannot read metadata for {}", canonical.display()))?;
        if !meta.is_file() {
            bail!("{} is not a regular file", canonical.display());
        }

        let file_name = canonical
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| !n.is_empty())
            .unwrap_or("shared_file")
            .to_string();

        let mime_type = mime_guess::from_path(&canonical)
            .first_or_octet_stream()
            .essence_str()
            .to_string();

        // Reuse existing entry if the same canonical file is already shared.
        {
            let mut guard = self.files.write().expect("files lock poisoned");
            if let Some(existing) = guard.iter_mut().find(|f| f.path == canonical) {
                existing.size_bytes = meta.len();
                existing.force_download = force_download;
                return Ok(SharedFileSnapshot::from(&*existing));
            }

            let entry = SharedFileEntry {
                token: generate_token(),
                path: canonical,
                file_name: file_name.clone(),
                size_bytes: meta.len(),
                mime_type,
                force_download,
                downloads: Arc::new(AtomicU64::new(0)),
                bytes_streamed: Arc::new(AtomicU64::new(0)),
                active_streams: Arc::new(AtomicUsize::new(0)),
            };
            let snap = SharedFileSnapshot::from(&entry);
            guard.insert(0, entry);
            drop(guard);

            self.record_event(
                "SHARED",
                file_name,
                format!("{} ready on LAN", network::format_bytes(snap.size_bytes)),
            );
            Ok(snap)
        }
    }

    /// Removes a shared file by token so future requests return 404.
    pub fn remove_file(&self, token: &str) -> bool {
        let mut guard = self.files.write().expect("files lock poisoned");
        let before = guard.len();
        let removed_name = guard
            .iter()
            .find(|f| f.token == token)
            .map(|f| f.file_name.clone());
        guard.retain(|f| f.token != token);
        let removed = guard.len() != before;
        drop(guard);

        if let Some(name) = removed_name {
            self.record_event("REVOKED", name, "Stopped sharing".to_string());
        }
        removed
    }

    /// Toggles inline streaming vs attachment download for a shared file.
    pub fn toggle_file_disposition(&self, token: &str) -> Option<bool> {
        let mut guard = self.files.write().expect("files lock poisoned");
        let entry = guard.iter_mut().find(|f| f.token == token)?;
        entry.force_download = !entry.force_download;
        Some(entry.force_download)
    }

    /// Looks up a shared file by token for streaming.
    pub fn get_file(&self, token: &str) -> Option<SharedFileEntry> {
        let guard = self.files.read().expect("files lock poisoned");
        guard.iter().find(|f| f.token == token).cloned()
    }

    /// Lists all shared files newest-first.
    pub fn list_files(&self) -> Vec<SharedFileSnapshot> {
        let guard = self.files.read().expect("files lock poisoned");
        guard.iter().map(SharedFileSnapshot::from).collect()
    }

    /// Creates or updates the active plain-text entry served at `GET /t/{token}`.
    pub fn upsert_active_text(&self, content: String) -> String {
        let mut active_guard = self
            .active_text_token
            .write()
            .expect("active text lock poisoned");
        let mut texts_guard = self.texts.write().expect("texts lock poisoned");

        if let Some(existing_token) = active_guard.as_ref()
            && let Some(entry) = texts_guard.get_mut(existing_token)
        {
            entry.content = content;
            return existing_token.clone();
        }

        let token = generate_token();
        texts_guard.insert(
            token.clone(),
            SharedTextEntry {
                content,
                reads: Arc::new(AtomicU64::new(0)),
            },
        );
        *active_guard = Some(token.clone());
        token
    }

    /// Looks up a shared text snippet by token.
    pub fn get_text(&self, token: &str) -> Option<SharedTextEntry> {
        let guard = self.texts.read().expect("texts lock poisoned");
        guard.get(token).cloned()
    }

    /// Records a transfer or lifecycle event for display inside the desktop UI.
    pub fn record_event(
        &self,
        kind: impl Into<String>,
        target: impl Into<String>,
        detail: impl Into<String>,
    ) {
        let event = TransferEvent {
            kind: kind.into(),
            target: target.into(),
            detail: detail.into(),
        };

        let mut guard = self.events.write().expect("events lock poisoned");
        guard.push_front(event);
        while guard.len() > MAX_RECENT_EVENTS {
            guard.pop_back();
        }
    }

    /// Returns recent transfer events newest-first.
    pub fn recent_events(&self) -> Vec<TransferEvent> {
        let guard = self.events.read().expect("events lock poisoned");
        guard.iter().cloned().collect()
    }

    /// Computes live aggregate counters across all shares.
    pub fn stats(&self) -> ServerStats {
        let files = self.files.read().expect("files lock poisoned");
        let texts = self.texts.read().expect("texts lock poisoned");
        let mut active_streams = 0usize;
        let mut total_downloads = 0u64;
        let mut total_bytes_streamed = 0u64;

        for file in files.iter() {
            active_streams += file.active_streams.load(Ordering::Relaxed);
            total_downloads += file.downloads.load(Ordering::Relaxed);
            total_bytes_streamed += file.bytes_streamed.load(Ordering::Relaxed);
        }

        ServerStats {
            shared_files: files.len(),
            shared_texts: texts.len(),
            active_streams,
            total_downloads,
            total_bytes_streamed,
        }
    }
}

/// Live lifecycle status of the embedded Axum + Tokio HTTP server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerStatus {
    Stopped,
    Running { bind_addr: SocketAddr, port: u16 },
    Error(String),
}

struct RunningHandle {
    shutdown_tx: Option<oneshot::Sender<()>>,
    listener_dropped_rx: Option<Receiver<()>>,
    cancel_flag: Arc<AtomicBool>,
    join_handle: Option<JoinHandle<()>>,
}

/// Owns the dedicated Tokio runtime thread running the Axum LAN streaming server.
pub struct ServerController {
    state: Arc<ShareState>,
    status: Arc<RwLock<ServerStatus>>,
    generation: Arc<AtomicU64>,
    running: Mutex<Option<RunningHandle>>,
}

impl ServerController {
    pub fn new(state: Arc<ShareState>) -> Self {
        Self {
            state,
            status: Arc::new(RwLock::new(ServerStatus::Stopped)),
            generation: Arc::new(AtomicU64::new(0)),
            running: Mutex::new(None),
        }
    }

    pub fn status(&self) -> ServerStatus {
        self.status.read().expect("status lock poisoned").clone()
    }

    pub fn is_running(&self) -> bool {
        matches!(self.status(), ServerStatus::Running { .. })
    }

    /// Starts the Axum server on `0.0.0.0:<preferred_port>` (falling back to an ephemeral port if busy).
    pub fn start(&self, preferred_port: u16) -> anyhow::Result<ServerStatus> {
        self.stop();

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .thread_name("axum-tokio")
            .enable_all()
            .build()
            .context("Failed to initialize Tokio runtime")?;

        // Bind synchronously inside the Tokio runtime before spawning so errors or bound port are known immediately.
        let (listener, actual_addr) = runtime.block_on(async move {
            let preferred_addr = SocketAddr::from(([0, 0, 0, 0], preferred_port));
            let listener = match tokio::net::TcpListener::bind(preferred_addr).await {
                Ok(listener) => listener,
                Err(_) if preferred_port != 0 => {
                    tokio::net::TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], 0)))
                        .await
                        .context("Failed to bind Axum TCP listener on fallback port")?
                }
                Err(err) => return Err(anyhow::Error::from(err)),
            };
            let local_addr = listener.local_addr()?;
            Ok::<_, anyhow::Error>((listener, local_addr))
        })?;

        let run_gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let generation_ref = Arc::clone(&self.generation);
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let (listener_dropped_tx, listener_dropped_rx) = mpsc::sync_channel::<()>(1);
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_flag_routes = Arc::clone(&cancel_flag);
        let status_ref = Arc::clone(&self.status);
        let state_ref = Arc::clone(&self.state);

        let running_status = ServerStatus::Running {
            bind_addr: actual_addr,
            port: actual_addr.port(),
        };
        *self.status.write().expect("status lock poisoned") = running_status.clone();
        self.state.record_event(
            "SERVER",
            format!(":{}", actual_addr.port()),
            "Axum streaming server online".to_string(),
        );

        let join_handle = std::thread::Builder::new()
            .name("axum-server".to_string())
            .spawn(move || {
                let router = routes::build_router(state_ref, cancel_flag_routes);
                let result = runtime.block_on(async move {
                    let serve = axum::serve(
                        listener,
                        router.into_make_service_with_connect_info::<SocketAddr>(),
                    );
                    tokio::select! {
                        biased;
                        _ = shutdown_rx => Ok(()),
                        res = serve => res,
                    }
                });

                // Listener & accept loop are dropped immediately above; signal stop() before shutting down runtime.
                let _ = listener_dropped_tx.send(());
                runtime.shutdown_background();

                if generation_ref.load(Ordering::SeqCst) == run_gen {
                    let mut status_guard = status_ref.write().expect("status lock poisoned");
                    if let Err(err) = result {
                        *status_guard = ServerStatus::Error(err.to_string());
                    } else {
                        *status_guard = ServerStatus::Stopped;
                    }
                }
            })
            .context("Failed to spawn Axum server thread")?;

        *self.running.lock().expect("running lock poisoned") = Some(RunningHandle {
            shutdown_tx: Some(shutdown_tx),
            listener_dropped_rx: Some(listener_dropped_rx),
            cancel_flag,
            join_handle: Some(join_handle),
        });

        Ok(running_status)
    }

    /// Immediately stops the Axum server and aborts active streams without blocking the UI thread.
    pub fn stop(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        let handle = self.running.lock().expect("running lock poisoned").take();
        if let Some(mut handle) = handle {
            handle.cancel_flag.store(true, Ordering::SeqCst);
            if let Some(tx) = handle.shutdown_tx.take() {
                let _ = tx.send(());
            }
            if let Some(rx) = handle.listener_dropped_rx.take() {
                let _ = rx.recv_timeout(Duration::from_millis(80));
            }
            if let Some(join) = handle.join_handle.take() {
                // Reap thread handle asynchronously so UI never stalls on active tokio::fs tasks.
                let _ = std::thread::Builder::new()
                    .name("axum-reap".to_string())
                    .spawn(move || {
                        let _ = join.join();
                    });
            }
            *self.status.write().expect("status lock poisoned") = ServerStatus::Stopped;
            self.state.record_event(
                "SERVER",
                "Stopped".to_string(),
                "Axum streaming server offline".to_string(),
            );
        } else {
            *self.status.write().expect("status lock poisoned") = ServerStatus::Stopped;
        }
    }
}

impl Drop for ServerController {
    fn drop(&mut self) {
        self.stop();
    }
}

fn generate_token() -> String {
    let mut bytes = [0u8; 12];
    rand::rng().fill_bytes(&mut bytes);
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}
