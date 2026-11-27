//! beck-sync: dual-track transparent cloud synchronization.
//! - Track A (`git_sync`): plain-text `~/.config/beck/` with 5s debounced `git pull --rebase --autostash`.
//! - Track B (`s3_sync` + `crypto`): Argon2id + XChaCha20-Poly1305 E2EE S3/R2 HLC oplog & lazy blob sync.

pub mod crypto;
pub mod git_sync;
pub mod s3_sync;
