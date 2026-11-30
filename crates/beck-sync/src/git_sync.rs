use anyhow::{Result, anyhow};
use beck_core::config::GitSyncConfig;
use beck_core::debounce::wait_debounced_after_trigger;
use chrono::Utc;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, Notify};

const GIT_CMD_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone)]
pub struct GitSyncOutcome {
    pub committed: bool,
    pub pulled: bool,
    pub pushed: bool,
    pub summary: String,
}

/// Ensures machine-local `local.toml` is ignored by Git so per-Mac settings never conflict.
fn ensure_gitignore_has_local_toml(config_dir: &Path) {
    let gitignore = config_dir.join(".gitignore");
    let content = std::fs::read_to_string(&gitignore).unwrap_or_default();
    let already_ignored = content
        .lines()
        .any(|l| matches!(l.trim(), "local.toml" | "/local.toml"));
    if !already_ignored {
        let mut next = content;
        if !next.is_empty() && !next.ends_with('\n') {
            next.push('\n');
        }
        next.push_str("# Machine-local Beck overrides (never synced)\nlocal.toml\n");
        let _ = std::fs::write(&gitignore, next);
    }
}

fn is_rebase_in_progress(config_dir: &Path) -> bool {
    let git_dir = config_dir.join(".git");
    git_dir.join("rebase-merge").exists() || git_dir.join("rebase-apply").exists()
}

fn current_head(config_dir: &Path) -> Option<String> {
    run_git(config_dir, &["rev-parse", "--verify", "HEAD"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Track A: Plain-text config sync via `git add -A`, commit, `pull --rebase --autostash`, push (Section 4.4).
/// - Non-interactive (`GIT_TERMINAL_PROMPT=0`, SSH `BatchMode=yes`, 30s hard timeout).
/// - Automatically aborts broken rebase conflicts so `config.toml` is never left with conflict markers.
/// - Handles fresh/empty remote repositories cleanly without failing on first `pull --rebase`.
pub fn run_git_sync_once(
    config_dir: &Path,
    cfg: &GitSyncConfig,
    pull_only: bool,
) -> Result<GitSyncOutcome> {
    if !config_dir.join(".git").exists() {
        return Err(anyhow!(
            "{} is not a Git repository (run `git init` and add a remote first)",
            config_dir.display()
        ));
    }

    // Self-heal any interrupted rebase left from a prior crash or failed manual edit
    if is_rebase_in_progress(config_dir) {
        let _ = run_git(config_dir, &["rebase", "--abort"]);
    }

    let committed = if !pull_only {
        ensure_gitignore_has_local_toml(config_dir);

        // 1. Stage local plain-text changes
        run_git(config_dir, &["add", "-A"])?;

        // 2. Commit if working tree has staged changes
        let status = run_git(config_dir, &["status", "--porcelain"])?;
        if !status.trim().is_empty() {
            let msg = format!(
                "beck: sync config {}",
                Utc::now().format("%Y-%m-%dT%H:%M:%SZ")
            );
            run_git(config_dir, &["commit", "-m", &msg])?;
            true
        } else {
            false
        }
    } else {
        false
    };

    // 3. Check remote existence
    let remotes = run_git(config_dir, &["remote"])?;
    let has_remote = remotes.lines().any(|r| r.trim() == cfg.remote);
    if !has_remote {
        return Ok(GitSyncOutcome {
            committed,
            pulled: false,
            pushed: false,
            summary: if committed {
                "Git config committed locally (no remote)".into()
            } else {
                "Git config up to date".into()
            },
        });
    }

    // 4. Probe remote branch before pull so first push to an empty repo succeeds cleanly
    let remote_ref = run_git(
        config_dir,
        &["ls-remote", "--heads", &cfg.remote, &cfg.branch],
    )?;
    let remote_has_branch = !remote_ref.trim().is_empty();

    let head_before = current_head(config_dir);
    let mut pulled = false;

    if remote_has_branch {
        let pull_res = run_git(
            config_dir,
            &[
                "pull",
                "--rebase",
                "--autostash",
                &cfg.remote,
                &cfg.branch,
            ],
        );
        if let Err(err) = pull_res {
            if is_rebase_in_progress(config_dir) {
                let _ = run_git(config_dir, &["rebase", "--abort"]);
                return Err(anyhow!(
                    "Git rebase conflict (auto-aborted to keep config valid; resolve in {})",
                    config_dir.display()
                ));
            }
            return Err(err);
        }
        let head_after = current_head(config_dir);
        pulled = head_after != head_before;
    }

    if pull_only {
        return Ok(GitSyncOutcome {
            committed: false,
            pulled,
            pushed: false,
            summary: if pulled {
                "Git config updated from remote".into()
            } else {
                "Git config up to date".into()
            },
        });
    }

    // 5. Push only when there is a local HEAD to push
    if current_head(config_dir).is_none() {
        return Ok(GitSyncOutcome {
            committed,
            pulled,
            pushed: false,
            summary: "Git config up to date".into(),
        });
    }

    let push_args = if remote_has_branch {
        vec!["push", cfg.remote.as_str(), cfg.branch.as_str()]
    } else {
        vec!["push", "-u", cfg.remote.as_str(), cfg.branch.as_str()]
    };
    run_git(config_dir, &push_args)?;

    Ok(GitSyncOutcome {
        committed,
        pulled,
        pushed: true,
        summary: if pulled && committed {
            "Git config synced (pulled & pushed)".into()
        } else if pulled {
            "Git config pulled from remote".into()
        } else {
            "Git config synced".into()
        },
    })
}

fn run_git(dir: &Path, args: &[&str]) -> Result<String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if std::env::var_os("GIT_SSH_COMMAND").is_none() {
        cmd.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes -o ConnectTimeout=10");
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| anyhow!("git {} spawn failed: {e}", args.join(" ")))?;

    let deadline = Instant::now() + GIT_CMD_TIMEOUT;
    loop {
        if let Some(_status) = child.try_wait()? {
            let out = child.wait_with_output()?;
            if !out.status.success() {
                let stderr = String::from_utf8_lossy(&out.stderr);
                return Err(anyhow!(
                    "git {} failed (exit {:?}): {}",
                    args.join(" "),
                    out.status.code(),
                    stderr.trim()
                ));
            }
            return Ok(String::from_utf8_lossy(&out.stdout).to_string());
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(anyhow!(
                "git {} timed out after {}s",
                args.join(" "),
                GIT_CMD_TIMEOUT.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// Single-flight background Git sync coordinator supporting debounced local pushes,
/// startup/periodic remote pulls, and non-blocking manual syncs without `.git/index.lock` races.
pub struct GitSyncDebouncer {
    notify: Arc<Notify>,
    sync_lock: Arc<Mutex<()>>,
    config_dir: PathBuf,
    cfg_provider: Arc<dyn Fn() -> GitSyncConfig + Send + Sync>,
    on_before_sync: Arc<dyn Fn() + Send + Sync>,
    on_result: Arc<dyn Fn(Result<GitSyncOutcome>, bool) + Send + Sync>,
    runtime: tokio::runtime::Handle,
}

impl GitSyncDebouncer {
    pub fn spawn<B, F>(
        runtime: &tokio::runtime::Handle,
        config_dir: PathBuf,
        cfg_provider: Arc<dyn Fn() -> GitSyncConfig + Send + Sync>,
        on_before_sync: B,
        on_result: F,
    ) -> Self
    where
        B: Fn() + Send + Sync + 'static,
        F: Fn(Result<GitSyncOutcome>, bool) + Send + Sync + 'static,
    {
        let notify = Arc::new(Notify::new());
        let sync_lock = Arc::new(Mutex::new(()));
        let on_before_sync: Arc<dyn Fn() + Send + Sync> = Arc::new(on_before_sync);
        let on_result: Arc<dyn Fn(Result<GitSyncOutcome>, bool) + Send + Sync> =
            Arc::new(on_result);

        // 1. Debounced push worker for local file edits
        {
            let waiter = Arc::clone(&notify);
            let lock = Arc::clone(&sync_lock);
            let dir = config_dir.clone();
            let cfg_p = Arc::clone(&cfg_provider);
            let before = Arc::clone(&on_before_sync);
            let after = Arc::clone(&on_result);
            runtime.spawn(async move {
                loop {
                    waiter.notified().await;
                    let debounce = cfg_p().debounce_secs.max(1);
                    let quiet = Duration::from_secs(debounce);
                    let max_wait = Duration::from_secs(debounce.saturating_mul(6).max(30));
                    wait_debounced_after_trigger(&waiter, quiet, max_wait).await;
                    let cfg = cfg_p();
                    if !cfg.enabled {
                        continue;
                    }
                    let _guard = lock.lock().await;
                    before();
                    let d = dir.clone();
                    let res = tokio::task::spawn_blocking(move || run_git_sync_once(&d, &cfg, false))
                        .await
                        .unwrap_or_else(|e| Err(anyhow!("git sync join error: {e}")));
                    after(res, false);
                }
            });
        }

        // 2. Startup pull (after 3s) + periodic background pull so remote edits propagate automatically
        {
            let lock = Arc::clone(&sync_lock);
            let dir = config_dir.clone();
            let cfg_p = Arc::clone(&cfg_provider);
            let before = Arc::clone(&on_before_sync);
            let after = Arc::clone(&on_result);
            runtime.spawn(async move {
                tokio::time::sleep(Duration::from_secs(3)).await;
                loop {
                    let cfg = cfg_p();
                    let interval = cfg.pull_interval_secs.max(30);
                    if cfg.enabled {
                        let _guard = lock.lock().await;
                        before();
                        let d = dir.clone();
                        let c = cfg.clone();
                        let res =
                            tokio::task::spawn_blocking(move || run_git_sync_once(&d, &c, true))
                                .await
                                .unwrap_or_else(|e| Err(anyhow!("git pull join error: {e}")));
                        after(res, false);
                    }
                    tokio::time::sleep(Duration::from_secs(interval)).await;
                }
            });
        }

        Self {
            notify,
            sync_lock,
            config_dir,
            cfg_provider,
            on_before_sync,
            on_result,
            runtime: runtime.clone(),
        }
    }

    pub fn schedule_sync(&self) {
        self.notify.notify_one();
    }

    /// Triggers an immediate non-blocking single-flight Git sync (push + pull).
    pub fn trigger_now(&self) {
        let lock = Arc::clone(&self.sync_lock);
        let dir = self.config_dir.clone();
        let cfg = (self.cfg_provider)();
        let before = Arc::clone(&self.on_before_sync);
        let after = Arc::clone(&self.on_result);
        self.runtime.spawn(async move {
            let _guard = lock.lock().await;
            before();
            let res = tokio::task::spawn_blocking(move || run_git_sync_once(&dir, &cfg, false))
                .await
                .unwrap_or_else(|e| Err(anyhow!("git sync join error: {e}")));
            after(res, true);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git_ok(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .current_dir(dir)
            .args(args)
            .env("GIT_AUTHOR_NAME", "Beck Test")
            .env("GIT_AUTHOR_EMAIL", "test@beck.dev")
            .env("GIT_COMMITTER_NAME", "Beck Test")
            .env("GIT_COMMITTER_EMAIL", "test@beck.dev")
            .output()
            .unwrap();
        assert!(
            status.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&status.stderr)
        );
    }

    #[test]
    fn two_machines_git_sync_empty_remote_pull_only_and_local_toml_ignored() {
        let base = std::env::temp_dir().join(format!("beck-git-test-{}", uuid::Uuid::new_v4()));
        let bare = base.join("remote.git");
        let mac_a = base.join("mac-a");
        let mac_b = base.join("mac-b");
        std::fs::create_dir_all(&bare).unwrap();
        std::fs::create_dir_all(&mac_a).unwrap();

        git_ok(&bare, &["init", "--bare", "-b", "main"]);
        git_ok(&mac_a, &["init", "-b", "main"]);
        git_ok(&mac_a, &["config", "user.name", "Beck Test"]);
        git_ok(&mac_a, &["config", "user.email", "test@beck.dev"]);
        git_ok(
            &mac_a,
            &["remote", "add", "origin", bare.to_str().unwrap()],
        );

        std::fs::write(mac_a.join("config.toml"), "[general]\ntheme = \"dark\"\n").unwrap();
        std::fs::write(mac_a.join("local.toml"), "[general]\nhotkey = \"Command+Space\"\n").unwrap();

        let cfg = GitSyncConfig {
            enabled: true,
            remote: "origin".into(),
            branch: "main".into(),
            debounce_secs: 1,
            pull_interval_secs: 60,
        };

        // First push into completely empty bare remote succeeds and ignores local.toml
        let out_a = run_git_sync_once(&mac_a, &cfg, false).unwrap();
        assert!(out_a.committed);
        assert!(out_a.pushed);

        // Clone onto Mac B
        git_ok(
            &base,
            &["clone", bare.to_str().unwrap(), mac_b.to_str().unwrap()],
        );
        git_ok(&mac_b, &["config", "user.name", "Beck Test"]);
        git_ok(&mac_b, &["config", "user.email", "test@beck.dev"]);
        assert!(mac_b.join("config.toml").exists());
        assert!(!mac_b.join("local.toml").exists());

        // Mac A updates config, Mac B runs pull_only -> receives update cleanly
        std::fs::write(mac_a.join("config.toml"), "[general]\ntheme = \"light\"\n").unwrap();
        run_git_sync_once(&mac_a, &cfg, false).unwrap();

        let out_b = run_git_sync_once(&mac_b, &cfg, true).unwrap();
        assert!(out_b.pulled);
        assert!(!out_b.pushed);
        assert!(
            std::fs::read_to_string(mac_b.join("config.toml"))
                .unwrap()
                .contains("light")
        );

        let _ = std::fs::remove_dir_all(base);
    }
}
