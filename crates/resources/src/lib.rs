//! **What a host keeps for a package it hosts**
//! (`infra-client-requirements.md` §9.3): its storage block and its log,
//! each provisioned per instance in the host's own storage and bounded as
//! the package declared; and the most the host carries back from it.
//!
//! **A hosted package is software its operator chose to run** [author,
//! 2026-11-29] (`infra-client-requirements.md` §9.2): it runs in a
//! container on a socket of its own, which the host's runner starts, and
//! the node runs none itself. What is here is what the node keeps on a
//! package's behalf and serves it over its own surface; nothing here
//! confines anything.

// Every public item carries its own documentation: the source is the
// fourth reading of the design, and a bare name is not one.
#![warn(missing_docs)]

use std::sync::Mutex;

/// A name a package may keep a file under in its block: `[A-Za-z0-9._-]`,
/// one to 64 bytes, no path in it.
pub const BLOCK_NAME: &str = "[A-Za-z0-9._-]{1,64}";

fn block_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name != "."
        && name != ".."
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
}

/// **A package's storage block** (`infra-client-requirements.md` §9.3): a
/// directory of the host's, provisioned per instance, with a byte ceiling
/// the host enforces on every write and `sync` as the durability
/// discipline.  Files are flat and named ([`BLOCK_NAME`]); nothing in
/// here is read by the host or by anybody else.  A package reaches it
/// over the host's own surface [author, 2026-11-05]: the ceiling is
/// enforced *on every write*, and a package writing the host's filesystem
/// directly is one the host does not interpose on.
pub struct Block {
    dir: std::path::PathBuf,
    quota: u64,
    lock: Mutex<()>,
}

impl Block {
    /// Provision the block at `dir`, creating it where it is not, with
    /// `quota` bytes as its ceiling.
    pub fn provision(dir: impl Into<std::path::PathBuf>, quota: u64) -> std::io::Result<Block> {
        let dir = dir.into();
        std::fs::create_dir_all(&dir)?;
        Ok(Block {
            dir,
            quota,
            lock: Mutex::new(()),
        })
    }

    /// Where the block is.
    #[must_use]
    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    /// The ceiling, in bytes.
    #[must_use]
    pub fn quota(&self) -> u64 {
        self.quota
    }

    fn path(&self, name: &str) -> Result<std::path::PathBuf, String> {
        if !block_name_ok(name) {
            return Err(format!(
                "`{name}` is not a block name: {BLOCK_NAME}, and no path"
            ));
        }
        Ok(self.dir.join(name))
    }

    /// How many bytes the block holds in all.
    #[must_use]
    pub fn used(&self) -> u64 {
        std::fs::read_dir(&self.dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter_map(|e| e.metadata().ok())
                    .filter(|m| m.is_file())
                    .map(|m| m.len())
                    .sum()
            })
            .unwrap_or(0)
    }

    /// `len` bytes of `name` from `offset`, fewer where the file ends.
    pub fn read(&self, name: &str, offset: u64, len: usize) -> Result<Vec<u8>, String> {
        use std::io::{Read as _, Seek as _};
        let p = self.path(name)?;
        let mut f = match std::fs::File::open(&p) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.to_string()),
        };
        f.seek(std::io::SeekFrom::Start(offset))
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        f.take(len as u64)
            .read_to_end(&mut out)
            .map_err(|e| e.to_string())?;
        Ok(out)
    }

    /// Write `bytes` into `name` at `offset`, extending the file where it
    /// ends before; the file's size after.  **Refused where the block
    /// would exceed its quota**, with the quota named, and nothing is
    /// written then.
    pub fn write(&self, name: &str, offset: u64, bytes: &[u8]) -> Result<u64, String> {
        use std::io::{Seek as _, Write as _};
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let p = self.path(name)?;
        let before = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        let end = offset.checked_add(bytes.len() as u64).ok_or_else(|| {
            format!(
                "the block's quota is {} bytes: write offset overflow",
                self.quota
            )
        })?;
        let after = before.max(end);
        let used = self.used();
        let projected = used
            .saturating_sub(before)
            .checked_add(after)
            .ok_or_else(|| {
                format!(
                    "the block's quota is {} bytes: projected size overflow",
                    self.quota
                )
            })?;
        if projected > self.quota {
            return Err(format!(
                "the block's quota is {} bytes: {} held, and this write would make {}",
                self.quota, used, projected
            ));
        }
        let mut f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&p)
            .map_err(|e| e.to_string())?;
        f.seek(std::io::SeekFrom::Start(offset))
            .map_err(|e| e.to_string())?;
        f.write_all(bytes).map_err(|e| e.to_string())?;
        Ok(after)
    }

    /// **Whether a write would pass the ceiling**, and the ceiling if it
    /// would.  [`Block::write`] refuses on its own and names the quota in
    /// doing so; this is for a caller that must also say *which kind* of
    /// refusal it was — the host surface answering a socket-backed
    /// instance (`infra-client-requirements.md` §9.3) distinguishes a
    /// write over the ceiling from a write that failed for any other
    /// reason, and the ceiling is not a server fault.
    pub fn would_exceed(&self, name: &str, offset: u64, len: usize) -> Option<u64> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(p) = self.path(name) else {
            return None;
        };
        let before = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        let Some(end) = offset.checked_add(len as u64) else {
            return Some(self.quota);
        };
        let after = before.max(end);
        let used = self.used();
        let projected = used.saturating_sub(before).checked_add(after);
        match projected {
            Some(total) if total <= self.quota => None,
            _ => Some(self.quota),
        }
    }

    /// `sync`: when this returns, what was written to `name` is on
    /// stable storage — the host's entire persistence contract.
    pub fn sync(&self, name: &str) -> Result<(), String> {
        let p = self.path(name)?;
        let f = std::fs::File::open(&p).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        if let Ok(d) = std::fs::File::open(&self.dir) {
            let _ = d.sync_all();
        }
        Ok(())
    }

    /// The size of `name`, 0 where there is no such file.
    pub fn size(&self, name: &str) -> Result<u64, String> {
        let p = self.path(name)?;
        Ok(std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0))
    }

    /// The names held, sorted.
    #[must_use]
    pub fn list(&self) -> Vec<String> {
        let mut out: Vec<String> = std::fs::read_dir(&self.dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter(|e| e.metadata().map(|m| m.is_file()).unwrap_or(false))
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default();
        out.sort();
        out
    }

    /// Remove `name`; nothing where there is no such file.
    pub fn remove(&self, name: &str) -> Result<(), String> {
        let p = self.path(name)?;
        match std::fs::remove_file(&p) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Destroy the block and everything in it: the lifecycle's end, an
    /// operator's act and never a reload's.
    pub fn destroy(self) -> std::io::Result<()> {
        std::fs::remove_dir_all(&self.dir)
    }
}

/// **A package's operator-visible log** (`infra-client-requirements.md`
/// §9.3): lines the package writes, each stamped by the host, kept in one
/// file bounded at `retain` bytes — the oldest lines go first.  For
/// operators, never members.
pub struct LogFile {
    path: std::path::PathBuf,
    retain: u64,
    lock: Mutex<()>,
}

impl LogFile {
    /// A log at `path`, retaining `retain` bytes.
    pub fn at(path: impl Into<std::path::PathBuf>, retain: u64) -> std::io::Result<LogFile> {
        let path = path.into();
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        Ok(LogFile {
            path,
            retain,
            lock: Mutex::new(()),
        })
    }

    /// Where the log is.
    #[must_use]
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Append one line, stamped with the host's clock in milliseconds;
    /// the file is cut back to the retained bytes, whole lines, after.
    pub fn write(&self, line: &str) {
        use std::io::Write as _;
        let _held = self.lock.lock().unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let one = format!("{now} {}\n", line.replace(['\r', '\n'], " "));
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&self.path)
        {
            let _ = f.write_all(one.as_bytes());
        }
        if let Ok(m) = std::fs::metadata(&self.path)
            && m.len() > self.retain
            && let Ok(bytes) = std::fs::read(&self.path)
        {
            let cut = bytes.len().saturating_sub(self.retain as usize);
            let from = bytes[cut..]
                .iter()
                .position(|b| *b == b'\n')
                .map_or(cut, |i| cut + i + 1);
            let _ = std::fs::write(&self.path, &bytes[from..]);
        }
    }

    /// The lines retained, oldest first.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        std::fs::read_to_string(&self.path)
            .map(|s| s.lines().map(str::to_string).collect())
            .unwrap_or_default()
    }
}

/// **What the host carries back from a package.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Bytes of one answer the host will carry back.
    pub response: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            // **what one message may be on the wire** (`wire-format.md`
            // §11) [author, 2026-11-24]: a host takes no less from a
            // package than the path to it carries
            response: 16 << 20,
        }
    }
}
