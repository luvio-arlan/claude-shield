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

const MAX_JSONL_BYTES: u64 = 4 * 1024 * 1024;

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
    let mut existing = match crate::fs_atomic::read_bounded_regular_file_io(&path, MAX_JSONL_BYTES) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => {
            // Oversized log: fall back to tail of last MAX_JSONL_BYTES while still rejecting symlinks.
            let mut f = fs::File::open(&path)?;
            let len = f.metadata()?.len();
            if len > MAX_JSONL_BYTES {
                let _ = f.seek(SeekFrom::End(-(MAX_JSONL_BYTES as i64)));
            }
            let mut tail = Vec::new();
            f.take(MAX_JSONL_BYTES).read_to_end(&mut tail)?;
            if let Some(nl) = tail.iter().position(|&b| b == b'\n') {
                tail.drain(..=nl);
            }
            tail
        }
        Err(e) => return Err(e),
    };
    let separator = usize::from(existing.is_empty() || existing.ends_with(b"\n"));
    let mut start = existing.len();
    for (index, line) in existing.split_inclusive(|b| *b == b'\n').rev().enumerate() {
        if index == room {
            existing.drain(..start);
            existing.extend_from_slice(&payload[if room == 0 { 1 } else { separator }..]);
            return crate::fs_atomic::write_atomic(&path, &existing, 0o600);
        }
        start -= line.len();
    }
    crate::platform::open_private_append(&path)?.write_all(&payload[separator..])
}
