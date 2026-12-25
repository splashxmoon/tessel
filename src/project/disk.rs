//! Writing files so that a full disk, a crash or a power cut never costs what
//! was there: everything goes to a new file first, that file is forced onto the
//! disk, and only then does it take the old one's name. A name is swapped in
//! one step by every file system Tessel runs on, so a reader finds the old
//! file or the new one and never half of either.
use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

const END: &str = ".tessel-part";

/// A file on its way, gone again unless it got there.
struct Part(PathBuf, bool);
impl Drop for Part {
    fn drop(&mut self) {
        if !self.1 {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

/// Why a file could not be read or written, for a person.
pub fn why(e: &io::Error) -> String {
    match e.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => "the disk is full".into(),
        ErrorKind::PermissionDenied => "Tessel has no permission for that file or folder".into(),
        ErrorKind::ReadOnlyFilesystem => "that disk can only be read".into(),
        ErrorKind::NotFound => "that folder or file is gone".into(),
        ErrorKind::NotADirectory => "that is not a folder".into(),
        ErrorKind::IsADirectory => "that is a folder".into(),
        ErrorKind::InvalidFilename => "that name is too long or not allowed there".into(),
        _ => e.to_string(),
    }
}

/// A file's name, to speak of it.
pub fn called(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// Puts `data` at `path`, whole or not at all.
pub fn write(path: &Path, data: &[u8]) -> Result<(), String> {
    put(path, data, true)
}
/// The same without waiting for the disk, for copies of what is also elsewhere.
pub fn quick(path: &Path, data: &[u8]) -> Result<(), String> {
    put(path, data, false)
}

fn put(path: &Path, data: &[u8], sure: bool) -> Result<(), String> {
    swap(path, data, sure).map_err(|e| {
        let left = if path.exists() {
            " The file that was there is unchanged."
        } else {
            ""
        };
        format!("Could not save {}: {}.{left}", called(path), why(&e))
    })
}

fn swap(path: &Path, data: &[u8], sure: bool) -> io::Result<()> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    // Through a link to the file itself, or the link would be replaced.
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let was = std::fs::metadata(&path).ok();
    if let Some(m) = &was {
        if m.is_dir() {
            return Err(ErrorKind::IsADirectory.into());
        }
        // Swapping needs no leave from the file, so ask for it.
        if m.permissions().readonly() {
            return Err(io::Error::other(
                "the file is locked or can only be read, so save it under another name",
            ));
        }
    }
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    let to = dir.join(format!(".{}-{n}{END}", std::process::id()));
    // One of the same name is from a program that is gone.
    let _ = std::fs::remove_file(&to);
    let mut f = OpenOptions::new().write(true).create_new(true).open(&to)?;
    let mut part = Part(to, false);
    f.write_all(data)?;
    if let Some(m) = was {
        let _ = f.set_permissions(m.permissions());
    }
    // On a Mac this waits for the disk itself, not only its memory.
    if sure {
        f.sync_all()?;
    }
    drop(f);
    std::fs::rename(&part.0, &path)?;
    part.1 = true;
    // The new name has to last as well.
    #[cfg(unix)]
    if sure {
        let _ = File::open(dir).and_then(|d| d.sync_all());
    }
    Ok(())
}

/// Clears away what writes cut short by a crash left in a folder.
pub fn sweep(dir: &Path) {
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = || {
            let t = f.metadata().and_then(|m| m.modified()).ok()?;
            Some(t.elapsed().ok()? > Duration::from_secs(3600))
        };
        if f.file_name().to_string_lossy().ends_with(END) && old() == Some(true) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

/// Holds a folder for this program until it is dropped, or the program ends in
/// any way at all. None when another one has it.
pub fn hold(dir: &Path) -> io::Result<Option<File>> {
    let f = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("lock"))?;
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        // A disk without locks: better to go on than to refuse the work.
        Err(std::fs::TryLockError::Error(_)) => Ok(Some(f)),
    }
}

/// A short name for what is in some data.
pub fn sum(data: &[u8]) -> String {
    let d = ring::digest::digest(&ring::digest::SHA256, data);
    d.as_ref()[..16]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
