//! Single-instance coordination via localhost loopback IPC.
//!
//! When a second `scribolt` process is launched (for example, by double-clicking
//! a file in Windows Explorer or running `scribolt path/to/file` from a terminal),
//! it forwards the requested file paths to the already-running primary instance
//! and exits immediately. The primary instance opens the files as new tabs (or
//! activates an already-open tab) and brings its window to the foreground.

use directories::ProjectDirs;
use futures::channel::mpsc::{self, UnboundedReceiver};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// File-open payload delivered to the primary window when another `scribolt`
/// process is launched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalOpenRequest {
    pub files: Vec<PathBuf>,
    pub read_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct InstanceLock {
    port: u16,
    token: String,
    pid: u32,
}

#[derive(Debug, Serialize, Deserialize)]
struct WireRequest {
    token: String,
    files: Vec<PathBuf>,
    read_only: bool,
}

/// Keeps the primary instance lock file and background IPC listener alive.
pub struct SingleInstanceGuard {
    lock_path: PathBuf,
    token: String,
    shutdown: Arc<AtomicBool>,
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        // Only remove the lock file if it still belongs to this instance.
        if let Ok(raw) = std::fs::read_to_string(&self.lock_path) {
            if let Ok(existing) = serde_json::from_str::<InstanceLock>(&raw) {
                if existing.token == self.token {
                    let _ = std::fs::remove_file(&self.lock_path);
                }
            }
        }
    }
}

/// Outcome of attempting to acquire single-instance ownership at startup.
pub enum InstanceAcquisition {
    /// Successfully forwarded arguments (and activation signal) to the running
    /// primary instance; the caller should exit immediately.
    ForwardedToExisting,
    /// This process is the primary instance. Keep the guard alive until exit
    /// and drain incoming [`ExternalOpenRequest`] events from the receiver.
    Primary {
        guard: SingleInstanceGuard,
        rx: UnboundedReceiver<ExternalOpenRequest>,
    },
}

fn default_lock_path() -> PathBuf {
    if let Some(dirs) = ProjectDirs::from("io", "scribolt", "Scribolt") {
        let dir = dirs.data_local_dir();
        let _ = std::fs::create_dir_all(dir);
        dir.join("instance.json")
    } else {
        std::env::temp_dir().join("scribolt-instance.json")
    }
}

fn generate_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    format!("{pid:x}-{nanos:x}")
}

/// Try to forward `files` (and window activation) to an existing Scribolt
/// instance; if none is reachable, become the primary instance.
pub fn acquire_or_forward(files: &[PathBuf], read_only: bool) -> InstanceAcquisition {
    acquire_or_forward_at(&default_lock_path(), files, read_only)
}

fn acquire_or_forward_at(
    lock_path: &Path,
    files: &[PathBuf],
    read_only: bool,
) -> InstanceAcquisition {
    if try_forward_to_existing(lock_path, files, read_only) {
        return InstanceAcquisition::ForwardedToExisting;
    }

    let (tx, rx) = mpsc::unbounded();
    let shutdown = Arc::new(AtomicBool::new(false));
    let token = generate_token();

    match TcpListener::bind("127.0.0.1:0") {
        Ok(listener) => {
            if let Ok(local_addr) = listener.local_addr() {
                let lock = InstanceLock {
                    port: local_addr.port(),
                    token: token.clone(),
                    pid: std::process::id(),
                };
                if let Some(parent) = lock_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Ok(json) = serde_json::to_string(&lock) {
                    let tmp = lock_path.with_extension("json.tmp");
                    if std::fs::write(&tmp, &json).is_ok() {
                        if std::fs::rename(&tmp, lock_path).is_err() {
                            let _ = std::fs::write(lock_path, &json);
                            let _ = std::fs::remove_file(&tmp);
                        }
                    } else {
                        let _ = std::fs::write(lock_path, &json);
                    }
                }

                let expected_token = token.clone();
                let shutdown_flag = shutdown.clone();
                std::thread::spawn(move || {
                    for stream in listener.incoming() {
                        if shutdown_flag.load(Ordering::SeqCst) {
                            break;
                        }
                        let Ok(mut stream) = stream else {
                            continue;
                        };
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                        let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
                        let mut line = String::new();
                        let mut reader = BufReader::new(&stream);
                        if reader.read_line(&mut line).is_err() {
                            continue;
                        }
                        if let Ok(req) = serde_json::from_str::<WireRequest>(line.trim()) {
                            if req.token == expected_token {
                                let sent = tx
                                    .unbounded_send(ExternalOpenRequest {
                                        files: req.files,
                                        read_only: req.read_only,
                                    })
                                    .is_ok();
                                let reply = if sent { b"OK\n".as_slice() } else { b"ERR\n".as_slice() };
                                let _ = stream.write_all(reply);
                                let _ = stream.flush();
                            }
                        }
                    }
                });
            }
        }
        Err(err) => {
            log::warn!("Could not start single-instance IPC listener: {err}");
        }
    }

    InstanceAcquisition::Primary {
        guard: SingleInstanceGuard {
            lock_path: lock_path.to_path_buf(),
            token,
            shutdown,
        },
        rx,
    }
}

fn try_forward_to_existing(lock_path: &Path, files: &[PathBuf], read_only: bool) -> bool {
    let Ok(raw) = std::fs::read_to_string(lock_path) else {
        return false;
    };
    let Ok(lock) = serde_json::from_str::<InstanceLock>(&raw) else {
        return false;
    };
    let addr: SocketAddr = ([127, 0, 0, 1], lock.port).into();
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(250)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(600)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));

    let payload = WireRequest {
        token: lock.token,
        files: files.to_vec(),
        read_only,
    };
    let Ok(mut json) = serde_json::to_string(&payload) else {
        return false;
    };
    json.push('\n');
    if stream.write_all(json.as_bytes()).is_err() || stream.flush().is_err() {
        return false;
    }

    let mut response = String::new();
    let mut reader = BufReader::new(&stream);
    reader.read_line(&mut response).is_ok() && response.trim() == "OK"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forwards_files_to_primary_instance_and_recovers_stale_lock() {
        let dir = tempfile::tempdir().unwrap();
        let lock_path = dir.path().join("instance.json");

        // Write a stale lock pointing to an unused port; primary should recover cleanly.
        std::fs::write(
            &lock_path,
            r#"{"port":1,"token":"stale-token","pid":999999}"#,
        )
        .unwrap();

        let primary = acquire_or_forward_at(&lock_path, &[], false);
        let (guard, mut rx) = match primary {
            InstanceAcquisition::Primary { guard, rx } => (guard, rx),
            InstanceAcquisition::ForwardedToExisting => panic!("expected primary instance"),
        };

        let target_files = vec![PathBuf::from("C:/docs/demo.md")];
        let secondary = acquire_or_forward_at(&lock_path, &target_files, true);
        assert!(matches!(secondary, InstanceAcquisition::ForwardedToExisting));

        let received = futures::executor::block_on(futures::StreamExt::next(&mut rx)).unwrap();
        assert_eq!(received.files, target_files);
        assert!(received.read_only);

        drop(guard);
        assert!(!lock_path.exists());
    }
}
