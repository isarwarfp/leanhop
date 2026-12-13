//! One trusted folder per run. Keys stay outside both the checkout and the vault.
use anyhow::{bail, ensure, Context, Result};
use chacha20poly1305::{
    aead::{Aead, AeadCore, OsRng, Payload},
    KeyInit, XChaCha20Poly1305, XNonce,
};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use uuid::Uuid;

const LIMIT: usize = 32 * 1024 * 1024;
pub(super) struct Vault {
    pub root: PathBuf,
    cipher: XChaCha20Poly1305,
    names: [u8; 32],
    _lock: File,
}
impl Vault {
    /// Acquire a single-writer lease and derive independent object and identity keys.
    pub fn open(root: &Path, create: bool) -> Result<Self> {
        let secret = std::env::var("LEANHOP_KEY")
            .context("provide a private LEANHOP_KEY (32 random bytes in hex)")?;
        let key =
            blake3::Hash::from_hex(secret).map_err(|_| anyhow::anyhow!("invalid LEANHOP_KEY"))?;
        if create {
            let mut dir = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                dir.mode(0o700);
            }
            dir.create(root)
                .context("use a new vault directory outside the checkout")?;
            fs::create_dir(root.join("objects"))?;
        }
        let root = root.canonicalize()?;
        ensure!(
            root.join("objects").symlink_metadata()?.is_dir(),
            "invalid vault"
        );
        let lock = File::open(&root)?;
        #[cfg(unix)]
        fs2::FileExt::try_lock_exclusive(&lock).context("vault already open")?;
        Ok(Self {
            root,
            cipher: XChaCha20Poly1305::new(
                &blake3::derive_key("LeanHop vault encryption 1", key.as_bytes()).into(),
            ),
            names: blake3::derive_key("LeanHop vault identifiers 1", key.as_bytes()),
            _lock: lock,
        })
    }
    /// Use keyed content IDs so a stored name cannot be looked up by plaintext alone.
    pub fn id(&self, data: &[u8]) -> String {
        blake3::keyed_hash(&self.names, data).to_hex().to_string()
    }

    /// Store an authenticated compressed object once. Check any existing copy before reuse.
    pub fn put(&self, data: &[u8]) -> Result<String> {
        let id = self.id(data);
        let path = self.root.join("objects").join(&id);
        if path.try_exists()? {
            ensure!(self.get(&id)? == data, "damaged object");
        } else {
            self.seal(&path, &id, data)?;
        }
        Ok(id)
    }
    /// Never resolve an arbitrary path supplied in a manifest.
    pub fn get(&self, id: &str) -> Result<Vec<u8>> {
        ensure!(
            id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid object reference"
        );
        self.read(&self.root.join("objects").join(id), id)
    }
    /// Commit the encrypted index only after all referenced objects are durable.
    pub fn save(&self, data: &[u8]) -> Result<()> {
        self.seal(&self.root.join("index.lh"), "index-v1", data)
    }
    /// Load the authenticated event index without opening any source artifacts.
    pub fn load(&self) -> Result<Vec<u8>> {
        self.read(&self.root.join("index.lh"), "index-v1")
    }

    /// Authenticate object identity and use a fresh nonce even for rewritten indexes.
    fn seal(&self, path: &Path, id: &str, data: &[u8]) -> Result<()> {
        ensure!(data.len() <= LIMIT, "vault object exceeds 32 MiB");
        let compressed = zstd::bulk::compress(data, 3)?;
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
        let body = self
            .cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: &compressed,
                    aad: id.as_bytes(),
                },
            )
            .map_err(|_| anyhow::anyhow!("encryption failed"))?;
        let tmp = path.with_extension(Uuid::new_v4().to_string());
        let mut opts = OpenOptions::new();
        opts.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp)?;
        file.write_all(&nonce)?;
        file.write_all(&body)?;
        file.sync_all()?;
        fs::rename(tmp, path)?;
        #[cfg(unix)]
        File::open(path.parent().unwrap())?.sync_all()?;
        Ok(())
    }
    /// Verify the tag before bounded decompression and fail closed on a wrong key.
    fn read(&self, path: &Path, id: &str) -> Result<Vec<u8>> {
        ensure!(path.symlink_metadata()?.is_file(), "invalid object");
        let mut bytes = Vec::new();
        File::open(path)?
            .take((LIMIT + 1024 * 1024) as u64)
            .read_to_end(&mut bytes)?;
        if bytes.len() < 40 {
            bail!("truncated vault object");
        }
        let (n, c) = bytes.split_at(24);
        let msg = self
            .cipher
            .decrypt(
                XNonce::from_slice(n),
                Payload {
                    msg: c,
                    aad: id.as_bytes(),
                },
            )
            .map_err(|_| anyhow::anyhow!("vault authentication failed"))?;
        Ok(zstd::bulk::decompress(&msg, LIMIT)?)
    }
}
