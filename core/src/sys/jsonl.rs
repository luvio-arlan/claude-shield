//! Private, bounded event logs. Call only from the background or manual flush paths.
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

pub(crate) fn rows<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> impl Iterator<Item = T> + '_ {
    bytes
        .split(|b| *b == b'\n')
        .filter(|l| !l.is_empty())
        .filter_map(|l| serde_json::from_slice(l).ok())
}

pub(crate) fn append<T: serde::Serialize>(
    dir: &Path,
    lock_name: &str,
    name: &str,
    batch: &[T],
    limit: usize,
) -> io::Result<()> {
    if batch.is_empty() || limit == 0 {
        return Ok(());
    }
    let batch = &batch[batch.len().saturating_sub(limit)..];
    // Serialize once, before taking the cross-process lock. Reserve a separator for torn tails.
    let mut payload = vec![b'\n'];
    for item in batch {
        serde_json::to_writer(&mut payload, item)?;
        payload.push(b'\n');
    }
    crate::fs_atomic::ensure_dir_private(dir)?;
    let lock = crate::platform::open_private_lock(&dir.join(lock_name))?;
    lock.lock()?;
    let path = dir.join(name);
    let room = limit - batch.len();
    let mut existing = Vec::new();
    match fs::File::open(&path) {
        Ok(mut file) => {
            let len = file.metadata()?.len();
            // Both record schemas exceed 32 bytes. For small logs only inspect the separator.
            if len > 0 && len < room as u64 * 32 {
                file.seek(SeekFrom::End(-1))?;
            }
            file.read_to_end(&mut existing)?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let separator = usize::from(existing.is_empty() || existing.ends_with(b"\n"));
    let mut start = existing.len();
    for (index, line) in existing.split_inclusive(|b| *b == b'\n').rev().enumerate() {
        if index == room {
            // Keep the newest suffix in the same buffer, then atomically replace the full log.
            existing.drain(..start);
            existing.extend_from_slice(&payload[if room == 0 { 1 } else { separator }..]);
            return crate::fs_atomic::write_atomic(&path, &existing, 0o600);
        }
        start -= line.len();
    }
    crate::platform::open_private_append(&path)?.write_all(&payload[separator..])
}
