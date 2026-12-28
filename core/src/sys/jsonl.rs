//! Private, bounded event logs. Call only from the background or manual flush paths.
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
    let mut payload = Vec::new();
    for item in batch {
        serde_json::to_writer(&mut payload, item)?;
        payload.push(b'\n');
    }
    let cap = MAX_JSONL_BYTES as usize;
    if payload.len() > cap {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "log batch exceeds size limit"));
    }
    crate::fs_atomic::ensure_dir_private(dir)?;
    let lock = crate::platform::open_private_lock(&dir.join(lock_name))?;
    lock.lock()?;
    let path = dir.join(name);
    let mut existing = Vec::new();
    let mut rotate = false;
    match crate::fs_atomic::open_regular_file(&path) {
        Ok((mut file, len)) => {
            if len > MAX_JSONL_BYTES {
                file.seek(SeekFrom::End(-(MAX_JSONL_BYTES as i64)))?;
                rotate = true;
            }
            existing.reserve((len.min(MAX_JSONL_BYTES) as usize).saturating_add(1));
            file.take(MAX_JSONL_BYTES).read_to_end(&mut existing)?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    // Rotate on either limit, even if the old log was one oversized, unterminated line.
    let mut start = existing.len();
    let sep = usize::from(!existing.is_empty() && !existing.ends_with(b"\n"));
    let room = cap.saturating_sub(payload.len() + sep);
    for line in existing.split_inclusive(|b| *b == b'\n').rev().take(limit - batch.len()) {
        if existing.len() - start + line.len() > room { break; }
        start -= line.len();
    }
    if rotate || start > 0 {
        existing.drain(..start);
        if !existing.is_empty() && sep != 0 { existing.push(b'\n'); }
        existing.extend_from_slice(&payload);
        return crate::fs_atomic::write_atomic(&path, &existing, 0o600);
    }
    if sep != 0 { payload.insert(0, b'\n'); }
    crate::platform::open_private_append(&path)?.write_all(&payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn byte_limit_recovers_oversized_logs_and_keeps_complete_recent_rows() {
        let dir = crate::TestTempPath(std::env::temp_dir().join(format!("cs-log-limit-{}", std::process::id())));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("events.jsonl");
        let mut file = fs::File::create(&path).unwrap();
        file.set_len(MAX_JSONL_BYTES + 80).unwrap();
        file.seek(SeekFrom::End(0)).unwrap();
        file.write_all(b"\n1\n2").unwrap();
        drop(file);
        append(&dir, ".events.lock", "events.jsonl", &[3, 4], 2000).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"1\n2\n3\n4\n");
        append(&dir, ".events.lock", "events.jsonl", &[5, 6], 1).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"6\n");
    }
}
