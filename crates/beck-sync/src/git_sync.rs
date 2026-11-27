use anyhow::{Result, anyhow};
use beck_core::config::GitSyncConfig;
use chrono::Utc;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;

#[derive(Debug, Clone)]
pub struct GitSyncOutcome {
    pub committed: bool,
    pub pushed: bool,
    pub summary: String,
}

/// Track A: Plain-text config sync via `git add -A`, commit, `pull --rebase --autostash`, push (Section 4.4).
pub fn run_git_sync_once(config_dir: &Path, cfg: &GitSyncConfig) -> Result<GitSyncOutcome> {
    if !config_dir.join(".git").exists() {
        return Err(anyhow!(
            "{} is not a Git repository (run `git init` and add a remote first)",
            config_dir.display()
        ));
    }

    // 1. Stage local plain-text changes
    run_git(config_dir, &["add", "-A"])?;

    // 2. Commit if working tree has staged changes
    let status = run_git(config_dir, &["status", "--porcelain"])?;
    let committed = if !status.trim().is_empty() {
        let msg = format!("beck: sync config {}", Utc::now().format("%Y-%m-%dT%H:%M:%SZ"));
        run_git(config_dir, &["commit", "-m", &msg])?;
        true
    } else {
        false
    };

    // 3. Rebase onto remote if remote is configured
    let remotes = run_git(config_dir, &["remote"])?;
    let has_remote = remotes.lines().any(|r| r.trim() == cfg.remote);
    if !has_remote {
        return Ok(GitSyncOutcome {
            committed,
            pushed: false,
            summary: if committed {
                "Git config committed locally (no remote)".into()
            } else {
                "Git config up to date".into()
            },
        });
    }

    let _ = run_git(
        config_dir,
        &[
            "pull",
            "--rebase",
            "--autostash",
            &cfg.remote,
            &cfg.branch,
        ],
    )?;

    run_git(config_dir, &["push", &cfg.remote, &cfg.branch])?;

    Ok(GitSyncOutcome {
        committed,
        pushed: true,
        summary: "Git config synced".into(),
    })
}

fn run_git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .map_err(|e| anyhow!("git {} spawn failed: {e}", args.join(" ")))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(anyhow!(
            "git {} failed (exit {:?}): {}",
            args.join(" "),
            out.status.code(),
            stderr.trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// 5-second debounced background Git auto-sync worker (Section 4.4).
pub struct GitSyncDebouncer {
    notify: Arc<Notify>,
}

impl GitSyncDebouncer {
    pub fn spawn<F>(
        runtime: &tokio::runtime::Handle,
        config_dir: PathBuf,
        cfg_provider: Arc<dyn Fn() -> GitSyncConfig + Send + Sync>,
        on_status: F,
    ) -> Self
    where
        F: Fn(Result<GitSyncOutcome>) + Send + Sync + 'static,
    {
        let notify = Arc::new(Notify::new());
        let waiter = Arc::clone(&notify);
        runtime.spawn(async move {
            loop {
                waiter.notified().await;
                let debounce = cfg_provider().debounce_secs.max(1);
                // Coalesce rapid edits within the debounce window
                loop {
                    tokio::select! {
                        _ = waiter.notified() => continue,
                        _ = tokio::time::sleep(Duration::from_secs(debounce)) => break,
                    }
                }
                let cfg = cfg_provider();
                if !cfg.enabled {
                    continue;
                }
                let dir = config_dir.clone();
                let res = tokio::task::spawn_blocking(move || run_git_sync_once(&dir, &cfg))
                    .await
                    .unwrap_or_else(|e| Err(anyhow!("git sync join error: {e}")));
                on_status(res);
            }
        });
        Self { notify }
    }

    pub fn schedule_sync(&self) {
        self.notify.notify_one();
    }
}
