//! The blob store: immutable files named by their BLAKE3 hash, in `<library folder>/blobs/`,
//! with one `blob` row each. A blob is written to a temporary name and renamed, so a crash
//! never leaves half a blob under a real name; it is checked against its hash when read.

use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};

pub struct Blobs {
    pub dir: PathBuf,
}

impl Blobs {
    /// The store beside a library file.
    pub fn beside(db: &Path) -> Blobs {
        Blobs { dir: db.parent().unwrap_or(Path::new(".")).join("blobs") }
    }

    fn path(&self, h: &[u8; 32]) -> PathBuf {
        let x = crate_schema::hex(h);
        self.dir.join(&x[..2]).join(x)
    }

    /// Store `bytes` (once: the same bytes are one blob) and return the hash.
    pub fn put(&self, c: &Connection, kind: &str, bytes: &[u8]) -> Result<[u8; 32], String> {
        let h: [u8; 32] = *blake3::hash(bytes).as_bytes();
        let p = self.path(&h);
        if !p.exists() {
            std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
            let tmp = p.with_extension("tmp");
            std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
        }
        let rev = crate_schema::next_rev(c).map_err(|e| e.to_string())?;
        c.execute(
            "INSERT OR IGNORE INTO blob(hash, kind, size, first_seen, rev) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![&h[..], kind, bytes.len() as i64, crate_schema::now_ms(), rev],
        )
        .map_err(|e| e.to_string())?;
        Ok(h)
    }

    /// Read a blob back; an error if it is missing or its bytes no longer match its hash.
    pub fn get(&self, h: &[u8]) -> Result<Vec<u8>, String> {
        let h: [u8; 32] = h.try_into().map_err(|_| "a blob hash is 32 bytes".to_string())?;
        let b = std::fs::read(self.path(&h)).map_err(|e| format!("blob {}: {e}", crate_schema::hex(&h)))?;
        if blake3::hash(&b).as_bytes() != &h {
            return Err(format!("blob {} is damaged", crate_schema::hex(&h)));
        }
        Ok(b)
    }
}
