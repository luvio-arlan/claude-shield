use super::{AegisHistoryEntry, StoreSnapshot, MAX_HISTORY_ENTRIES};
use std::fs::{self, File};
#[cfg(any(not(windows), test))]
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub(super) fn read_bytes(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => match fs::symlink_metadata(path) {
            Err(missing) if missing.kind() == io::ErrorKind::NotFound => Ok(None),
            _ => Err(err),
        },
        Err(err) => Err(err),
    }
}

type Reply = Sender<Result<usize, String>>;
enum Change {
    Visit(AegisHistoryEntry),
    Flush(Option<StoreSnapshot>, Reply),
}

#[derive(Debug)]
pub(super) struct Writer {
    sender: Option<Sender<Change>>,
    worker: Option<JoinHandle<()>>,
}

impl Writer {
    pub(super) fn start(
        path: PathBuf,
        baseline: Option<Vec<u8>>,
        snapshot: StoreSnapshot,
    ) -> Result<Self, String> {
        let (tx, rx) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("aegis-store".into())
            .spawn(move || run(rx, path, baseline, snapshot))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            sender: Some(tx),
            worker: Some(worker),
        })
    }

    fn send(&self, change: Change) -> Result<(), String> {
        self.sender
            .as_ref()
            .ok_or("store closed")?
            .send(change)
            .map_err(|_| "store worker stopped".into())
    }

    pub(super) fn visit(&self, entry: AegisHistoryEntry) -> Result<(), String> {
        self.send(Change::Visit(entry))
    }

    pub(super) fn flush(&self, replacement: Option<StoreSnapshot>) -> Result<usize, String> {
        let (tx, rx) = mpsc::channel();
        self.send(Change::Flush(replacement, tx))?;
        rx.recv().map_err(|_| "store worker stopped")?
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

// The first mutation seeds the mirror. A fixed batching interval also bounds delay during a burst.
fn run(
    rx: Receiver<Change>,
    path: PathBuf,
    mut baseline: Option<Vec<u8>>,
    mut snap: StoreSnapshot,
) {
    const INTERVAL: Duration = Duration::from_millis(400);
    let mut deadline = Some(Instant::now() + INTERVAL);
    let mut dirty = true;
    let mut writes = 0;
    loop {
        let message = match deadline {
            Some(end) if end <= Instant::now() => Err(RecvTimeoutError::Timeout),
            Some(end) => rx.recv_timeout(end.saturating_duration_since(Instant::now())),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let mut closing = false;
        let mut reply = None;
        match message {
            Ok(Change::Visit(entry)) => {
                snap.history.retain(|h| h.url != entry.url);
                snap.history.insert(0, entry);
                snap.history.truncate(MAX_HISTORY_ENTRIES);
                dirty = true;
                deadline.get_or_insert_with(|| Instant::now() + INTERVAL);
                continue;
            }
            Ok(Change::Flush(replacement, tx)) => {
                if let Some(updated) = replacement {
                    snap = updated;
                    dirty = true;
                }
                reply = Some(tx);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => closing = true,
        }
        deadline = None;
        let result = if dirty {
            persist(&path, &snap, &mut baseline).map(|()| {
                dirty = false;
                writes += 1;
                writes
            })
        } else {
            Ok(writes)
        };
        if let Some(tx) = reply {
            let _ = tx.send(result);
        } else if let Err(error) = result {
            eprintln!("Aegis store save failed: {error}");
        }
        if closing {
            return;
        }
    }
}

fn persist(
    path: &Path,
    snapshot: &StoreSnapshot,
    baseline: &mut Option<Vec<u8>>,
) -> Result<(), String> {
    // Do not let a delayed save overwrite an unreadable or externally replaced profile.
    if read_bytes(path).map_err(|e| e.to_string())? != *baseline {
        return Err("store changed since load".into());
    }
    let bytes = serde_json::to_vec(snapshot).map_err(|e| e.to_string())?;
    write_atomic(path, &bytes)?;
    *baseline = Some(bytes);
    Ok(())
}

pub fn write_atomic(dst: &Path, bytes: &[u8]) -> Result<(), String> {
    write_with(dst, bytes, publish).map_err(|e| format!("atomic write failed: {e}"))
}

fn write_with(
    dst: &Path,
    bytes: &[u8],
    publish_file: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dst.with_file_name(format!(".store.{}.{}.tmp", std::process::id(), seq));
    let mut file = create_private_new(&tmp)?;
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| publish_file(&tmp, dst));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[cfg(not(windows))]
fn create_private_new(path: &Path) -> io::Result<File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)
    }
    #[cfg(not(unix))]
    {
        OpenOptions::new().write(true).create_new(true).open(path)
    }
}

#[cfg(windows)]
fn create_private_new(path: &Path) -> io::Result<File> {
    use std::os::windows::io::FromRawHandle;
    use windows::core::{w, HSTRING};
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_WRITE, FILE_SHARE_NONE,
    };

    let mut sd = PSECURITY_DESCRIPTOR::default();
    let sddl = w!("D:P(A;;GA;;;OW)(A;;GA;;;BA)(A;;GA;;;SY)");
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl, SDDL_REVISION_1, &mut sd, None)
            .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xffff))?;
    }
    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: false.into(),
    };
    let wide = HSTRING::from(path.as_os_str());
    let opened = unsafe {
        CreateFileW(
            &wide,
            FILE_GENERIC_WRITE.0,
            FILE_SHARE_NONE,
            Some(&sa as *const _),
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    };
    unsafe {
        let _ = LocalFree(Some(HLOCAL(sd.0)));
    }
    let handle = opened.map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xffff))?;
    Ok(unsafe { File::from_raw_handle(handle.0) })
}

#[cfg(not(windows))]
fn publish(tmp: &Path, dst: &Path) -> io::Result<()> {
    fs::rename(tmp, dst)
}

#[cfg(windows)]
fn publish(tmp: &Path, dst: &Path) -> io::Result<()> {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    let from = HSTRING::from(tmp.as_os_str());
    let to = HSTRING::from(dst.as_os_str());
    retry_replace(|| {
        unsafe {
            MoveFileExW(
                &from,
                &to,
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        }
        .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xffff))
    })
}

#[cfg(any(windows, test))]
fn retry_replace(mut replace: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    for attempt in 0..19 {
        match replace() {
            Err(err) if matches!(err.raw_os_error(), Some(5 | 32)) => {
                thread::sleep(Duration::from_millis((attempt.min(8) + 1) * 2));
            }
            result => return result,
        }
    }
    replace()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publication_preserves_destination_until_replace_succeeds() {
        let dir = std::env::temp_dir().join(format!(
            "aegis-replace-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        let path = dir.join("store.json");
        write_atomic(&path, b"old").unwrap();
        for (code, attempts, succeeds) in [(5, 20, false), (87, 1, false), (32, 3, true)] {
            let mut count = 0;
            let result = write_with(&path, b"new", |tmp, dst| {
                retry_replace(|| {
                    count += 1;
                    assert_eq!(fs::read(dst).unwrap(), b"old");
                    if succeeds && count == attempts {
                        publish(tmp, dst)
                    } else {
                        Err(io::Error::from_raw_os_error(code))
                    }
                })
            });
            assert_eq!(count, attempts);
            assert_eq!(result.is_ok(), succeeds);
            assert_eq!(
                fs::read(&path).unwrap(),
                if succeeds { b"new" } else { b"old" }
            );
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn locked_windows_file_is_never_deleted_before_publish() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!(
            "aegis-lock-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        let path = dir.join("store.json");
        write_atomic(&path, b"old").unwrap();
        let lock = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        assert!(write_atomic(&path, b"new").is_err());
        drop(lock);
        assert_eq!(fs::read(&path).unwrap(), b"old");
        write_atomic(&path, b"new").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        fs::remove_dir_all(dir).unwrap();
    }
}
