use anyhow::{Context, Result, anyhow};
use std::fs;
use std::path::{Path, PathBuf};

/// Texts exceeding 4 KiB are spilled to BLAKE3 content-addressed blobs per DESIGN.md Section 2.3.
pub const INLINE_TEXT_THRESHOLD_BYTES: usize = 4096;

#[derive(Debug, Clone)]
pub struct BlobStore {
    root: PathBuf,
}

impl BlobStore {
    pub fn new(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        fs::create_dir_all(&root)
            .with_context(|| format!("failed to create blobs dir {}", root.display()))?;
        Ok(Self { root })
    }

    pub fn hash_bytes(data: &[u8]) -> String {
        blake3::hash(data).to_hex().to_string()
    }

    pub fn blob_path(&self, hash: &str) -> Result<PathBuf> {
        if hash.len() < 4 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(anyhow!("invalid blob hash"));
        }
        let shard = &hash[..2];
        Ok(self.root.join(shard).join(hash))
    }

    /// Stores bytes by BLAKE3 hash atomically (write temp + rename). Returns hex hash.
    pub fn put_bytes(&self, data: &[u8]) -> Result<String> {
        let hash = Self::hash_bytes(data);
        let path = self.blob_path(&hash)?;
        if path.exists() {
            return Ok(hash);
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, data)?;
        fs::rename(&tmp, &path)?;
        Ok(hash)
    }

    pub fn get_bytes(&self, hash: &str) -> Result<Vec<u8>> {
        let path = self.blob_path(hash)?;
        fs::read(&path).with_context(|| format!("blob missing: {hash}"))
    }

    pub fn exists(&self, hash: &str) -> bool {
        self.blob_path(hash).map(|p| p.exists()).unwrap_or(false)
    }

    pub fn delete(&self, hash: &str) -> Result<()> {
        let path = self.blob_path(hash)?;
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn list_hashes(&self) -> Result<Vec<String>> {
        let mut hashes = Vec::new();
        if !self.root.exists() {
            return Ok(hashes);
        }
        for shard in fs::read_dir(&self.root)? {
            let shard = shard?;
            if !shard.file_type()?.is_dir() {
                continue;
            }
            for entry in fs::read_dir(shard.path())? {
                let entry = entry?;
                if entry.file_type()?.is_file()
                    && let Some(name) = entry.file_name().to_str()
                    && !name.ends_with(".tmp")
                {
                    hashes.push(name.to_string());
                }
            }
        }
        Ok(hashes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blob_store_roundtrip_and_dedup() {
        let tmp = std::env::temp_dir().join(format!("beck-blob-test-{}", uuid::Uuid::new_v4()));
        let store = BlobStore::new(&tmp).unwrap();
        let data = b"hello local-first blob store";
        let h1 = store.put_bytes(data).unwrap();
        let h2 = store.put_bytes(data).unwrap();
        assert_eq!(h1, h2);
        assert!(store.exists(&h1));
        assert_eq!(store.get_bytes(&h1).unwrap(), data);
        assert_eq!(store.list_hashes().unwrap(), vec![h1.clone()]);
        store.delete(&h1).unwrap();
        assert!(!store.exists(&h1));
        let _ = fs::remove_dir_all(tmp);
    }
}
