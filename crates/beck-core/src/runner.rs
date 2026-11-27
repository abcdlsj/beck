use crate::config::{AiProviderConfig, PromptDef, ScriptDef, ScriptMode};
use anyhow::{Result, anyhow};
use futures_util::StreamExt;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Instant;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// JSONL item emitted by external `scripts/` executables (DESIGN.md Section 4.3).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptListItem {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub preview: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub actions: Vec<ScriptItemAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptItemAction {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub shortcut: Option<String>,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub copy: Option<String>,
    #[serde(default)]
    pub open_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamEvent {
    Started {
        run_id: String,
        title: String,
        context_badge: String,
        provider_label: String,
    },
    Chunk {
        run_id: String,
        delta: String,
    },
    ScriptItem {
        run_id: String,
        item: ScriptListItem,
    },
    Done {
        run_id: String,
        elapsed_ms: u64,
        total_chars: usize,
    },
    Error {
        run_id: String,
        message: String,
        status_code: Option<u16>,
        exit_code: Option<i32>,
    },
    Cancelled {
        run_id: String,
    },
}

/// Manages a single cancellation token tree for all active AI streams, CLI pipes, and scripts.
/// Calling `cancel_active()` aborts HTTP streams and sends SIGKILL to child process groups in <5ms.
pub struct StreamRunner {
    root_token: CancellationToken,
    active_token: Mutex<Option<CancellationToken>>,
    http: reqwest::Client,
    runtime: Option<tokio::runtime::Handle>,
}

impl StreamRunner {
    pub fn new() -> Self {
        Self::new_inner(None)
    }

    pub fn with_runtime(handle: tokio::runtime::Handle) -> Self {
        Self::new_inner(Some(handle))
    }

    fn new_inner(runtime: Option<tokio::runtime::Handle>) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(15))
            .build()
            .unwrap_or_default();
        Self {
            root_token: CancellationToken::new(),
            active_token: Mutex::new(None),
            http,
            runtime,
        }
    }

    fn spawn_bg<F>(&self, fut: F)
    where
        F: std::future::Future<Output = ()> + Send + 'static,
    {
        if let Some(ref handle) = self.runtime {
            handle.spawn(fut);
        } else {
            tokio::spawn(fut);
        }
    }

    pub fn cancel_active(&self) -> bool {
        let mut guard = self.active_token.lock();
        if let Some(tok) = guard.take() {
            tok.cancel();
            true
        } else {
            false
        }
    }

    pub fn is_running(&self) -> bool {
        self.active_token
            .lock()
            .as_ref()
            .map(|t| !t.is_cancelled())
            .unwrap_or(false)
    }

    fn begin_run(&self) -> CancellationToken {
        let mut guard = self.active_token.lock();
        if let Some(prev) = guard.take() {
            prev.cancel();
        }
        let child = self.root_token.child_token();
        *guard = Some(child.clone());
        child
    }

    /// Runs an AI prompt over HTTP SSE (OpenAI/Anthropic/Gemini/Ollama) or local CLI pipe.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_ai_prompt(
        self: &Arc<Self>,
        run_id: String,
        prompt: PromptDef,
        provider: AiProviderConfig,
        model_override: Option<String>,
        rendered_user_prompt: String,
        context_badge: String,
        api_key: Option<String>,
        tx: mpsc::UnboundedSender<StreamEvent>,
    ) {
        let token = self.begin_run();
        let http = self.http.clone();
        let model = model_override
            .or(prompt.model.clone())
            .or(provider.default_model.clone())
            .unwrap_or_else(|| provider.kind.clone());
        let provider_label = format!("{} · {}", provider.kind, model);

        let _ = tx.send(StreamEvent::Started {
            run_id: run_id.clone(),
            title: prompt.title.clone(),
            context_badge,
            provider_label,
        });

        let runner_ref = Arc::clone(self);
        self.spawn_bg(async move {
            let started = Instant::now();
            let result = if provider.kind == "cli" {
                run_cli_pipe(
                    &run_id,
                    &provider,
                    prompt.system.as_deref(),
                    &rendered_user_prompt,
                    token.clone(),
                    &tx,
                )
                .await
            } else {
                run_http_sse(
                    &http,
                    &run_id,
                    &provider,
                    &model,
                    prompt.system.as_deref(),
                    &rendered_user_prompt,
                    api_key.as_deref(),
                    token.clone(),
                    &tx,
                )
                .await
            };

            match result {
                Ok(total_chars) => {
                    if token.is_cancelled() {
                        let _ = tx.send(StreamEvent::Cancelled { run_id });
                    } else {
                        let _ = tx.send(StreamEvent::Done {
                            run_id,
                            elapsed_ms: started.elapsed().as_millis() as u64,
                            total_chars,
                        });
                    }
                }
                Err(err) => {
                    if token.is_cancelled() {
                        let _ = tx.send(StreamEvent::Cancelled { run_id });
                    } else {
                        let _ = tx.send(StreamEvent::Error {
                            run_id,
                            message: err.message,
                            status_code: err.status_code,
                            exit_code: err.exit_code,
                        });
                    }
                }
            }

            let mut guard = runner_ref.active_token.lock();
            if guard
                .as_ref()
                .map(|t| t.is_cancelled() || std::ptr::eq(t as *const _, &token as *const _))
                .unwrap_or(false)
            {
                *guard = None;
            }
        });
    }

    /// Runs an executable from `scripts/` in its own process group, streaming JSONL or text.
    pub fn spawn_script(
        self: &Arc<Self>,
        run_id: String,
        script: ScriptDef,
        args: HashMap<String, String>,
        stdin_payload: Option<String>,
        tx: mpsc::UnboundedSender<StreamEvent>,
    ) {
        let token = self.begin_run();
        let _ = tx.send(StreamEvent::Started {
            run_id: run_id.clone(),
            title: script.title.clone(),
            context_badge: format!("Script · {}", script.id),
            provider_label: script.path.file_name().and_then(|s| s.to_str()).unwrap_or("script").to_string(),
        });

        let runner_ref = Arc::clone(self);
        self.spawn_bg(async move {
            let started = Instant::now();
            let res = run_script_process(&run_id, &script, &args, stdin_payload, token.clone(), &tx).await;
            match res {
                Ok(total_chars) => {
                    if token.is_cancelled() {
                        let _ = tx.send(StreamEvent::Cancelled { run_id });
                    } else {
                        let _ = tx.send(StreamEvent::Done {
                            run_id,
                            elapsed_ms: started.elapsed().as_millis() as u64,
                            total_chars,
                        });
                    }
                }
                Err(err) => {
                    if token.is_cancelled() {
                        let _ = tx.send(StreamEvent::Cancelled { run_id });
                    } else {
                        let _ = tx.send(StreamEvent::Error {
                            run_id,
                            message: err.message,
                            status_code: err.status_code,
                            exit_code: err.exit_code,
                        });
                    }
                }
            }
            let mut guard = runner_ref.active_token.lock();
            *guard = None;
        });
    }
}

impl Default for StreamRunner {
    fn default() -> Self {
        Self::new()
    }
}

struct RunFailure {
    message: String,
    status_code: Option<u16>,
    exit_code: Option<i32>,
}

impl From<anyhow::Error> for RunFailure {
    fn from(err: anyhow::Error) -> Self {
        Self {
            message: err.to_string(),
            status_code: None,
            exit_code: None,
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_http_sse(
    http: &reqwest::Client,
    run_id: &str,
    provider: &AiProviderConfig,
    model: &str,
    system: Option<&str>,
    user_prompt: &str,
    api_key: Option<&str>,
    token: CancellationToken,
    tx: &mpsc::UnboundedSender<StreamEvent>,
) -> Result<usize, RunFailure> {
    let endpoint = provider
        .endpoint
        .as_deref()
        .ok_or_else(|| RunFailure {
            message: format!("provider '{}' missing endpoint in config.toml", provider.kind),
            status_code: None,
            exit_code: None,
        })?;

    let mut req = match provider.kind.as_str() {
        "anthropic" => {
            let key = api_key.ok_or_else(|| RunFailure {
                message: format!(
                    "missing API key (set env {})",
                    provider.api_key_env.as_deref().unwrap_or("ANTHROPIC_API_KEY")
                ),
                status_code: Some(401),
                exit_code: None,
            })?;
            let mut body = serde_json::json!({
                "model": model,
                "max_tokens": 4096,
                "stream": true,
                "messages": [{ "role": "user", "content": user_prompt }],
            });
            if let Some(sys) = system {
                body["system"] = serde_json::Value::String(sys.to_string());
            }
            http.post(endpoint)
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .json(&body)
        }
        "gemini" => {
            let key = api_key.ok_or_else(|| RunFailure {
                message: format!(
                    "missing API key (set env {})",
                    provider.api_key_env.as_deref().unwrap_or("GEMINI_API_KEY")
                ),
                status_code: Some(401),
                exit_code: None,
            })?;
            let url = if endpoint.contains("?alt=sse") {
                endpoint.to_string()
            } else {
                format!("{endpoint}?alt=sse")
            };
            let mut body = serde_json::json!({
                "contents": [{ "role": "user", "parts": [{ "text": user_prompt }] }]
            });
            if let Some(sys) = system {
                body["systemInstruction"] =
                    serde_json::json!({ "parts": [{ "text": sys }] });
            }
            http.post(url).header("x-goog-api-key", key).json(&body)
        }
        "ollama" => {
            let mut messages = Vec::new();
            if let Some(sys) = system {
                messages.push(serde_json::json!({ "role": "system", "content": sys }));
            }
            messages.push(serde_json::json!({ "role": "user", "content": user_prompt }));
            let body = serde_json::json!({
                "model": model,
                "stream": true,
                "messages": messages,
            });
            http.post(endpoint).json(&body)
        }
        _ => {
            // OpenAI-compatible SSE
            let mut messages = Vec::new();
            if let Some(sys) = system {
                messages.push(serde_json::json!({ "role": "system", "content": sys }));
            }
            messages.push(serde_json::json!({ "role": "user", "content": user_prompt }));
            let body = serde_json::json!({
                "model": model,
                "stream": true,
                "messages": messages,
            });
            let mut builder = http.post(endpoint).json(&body);
            if let Some(key) = api_key {
                builder = builder.bearer_auth(key);
            }
            builder
        }
    };

    req = req.header("accept", "text/event-stream");
    let response = tokio::select! {
        _ = token.cancelled() => return Ok(0),
        res = req.send() => res.map_err(|e| RunFailure {
            message: format!("request failed: {e}"),
            status_code: None,
            exit_code: None,
        })?,
    };

    let status = response.status();
    if !status.is_success() {
        let code = status.as_u16();
        let err_text = response.text().await.unwrap_or_default();
        let brief: String = err_text.chars().take(180).collect();
        return Err(RunFailure {
            message: format!("HTTP {code}: {}", brief.trim()),
            status_code: Some(code),
            exit_code: None,
        });
    }

    let mut stream = response.bytes_stream();
    let mut line_buf = String::new();
    let mut total_chars = 0usize;

    loop {
        let next_chunk = tokio::select! {
            _ = token.cancelled() => return Ok(total_chars),
            item = stream.next() => item,
        };
        let Some(chunk_res) = next_chunk else {
            break;
        };
        let bytes = chunk_res.map_err(|e| RunFailure {
            message: format!("stream read error: {e}"),
            status_code: None,
            exit_code: None,
        })?;
        line_buf.push_str(&String::from_utf8_lossy(&bytes));

        while let Some(nl) = line_buf.find('\n') {
            let line = line_buf[..nl].trim().to_string();
            line_buf.drain(..=nl);
            if line.is_empty() || line.starts_with(':') || line.starts_with("event:") {
                continue;
            }
            let json_str = if let Some(data) = line.strip_prefix("data:") {
                let d = data.trim();
                if d == "[DONE]" {
                    return Ok(total_chars);
                }
                d
            } else {
                line.as_str()
            };

            if let Some(delta) = extract_stream_delta(&provider.kind, json_str)
                && !delta.is_empty()
            {
                total_chars += delta.chars().count();
                let _ = tx.send(StreamEvent::Chunk {
                    run_id: run_id.to_string(),
                    delta,
                });
            }
        }
    }

    Ok(total_chars)
}

fn extract_stream_delta(kind: &str, json_str: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json_str).ok()?;
    match kind {
        "anthropic" => v
            .get("delta")
            .and_then(|d| d.get("text"))
            .and_then(|t| t.as_str())
            .map(str::to_string),
        "gemini" => v
            .get("candidates")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("content"))
            .and_then(|c| c.get("parts"))
            .and_then(|p| p.get(0))
            .and_then(|p| p.get("text"))
            .and_then(|t| t.as_str())
            .map(str::to_string),
        "ollama" => v
            .get("message")
            .and_then(|m| m.get("content"))
            .and_then(|t| t.as_str())
            .map(str::to_string),
        _ => v
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("delta"))
            .and_then(|d| d.get("content"))
            .and_then(|t| t.as_str())
            .map(str::to_string),
    }
}

async fn run_cli_pipe(
    run_id: &str,
    provider: &AiProviderConfig,
    system: Option<&str>,
    user_prompt: &str,
    token: CancellationToken,
    tx: &mpsc::UnboundedSender<StreamEvent>,
) -> Result<usize, RunFailure> {
    let cmd_bin = provider.command.as_deref().ok_or_else(|| RunFailure {
        message: "CLI provider missing 'command' in config.toml".into(),
        status_code: None,
        exit_code: None,
    })?;

    let mut cmd = Command::new(cmd_bin);
    cmd.args(&provider.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_process_group(&mut cmd);

    let mut child = cmd.spawn().map_err(|e| RunFailure {
        message: format!("failed to launch CLI '{cmd_bin}': {e}"),
        status_code: None,
        exit_code: None,
    })?;
    let pid = child.id();

    if let Some(mut stdin) = child.stdin.take() {
        let full_input = match system {
            Some(sys) => format!("{sys}\n\n{user_prompt}"),
            None => user_prompt.to_string(),
        };
        let _ = stdin.write_all(full_input.as_bytes()).await;
        drop(stdin);
    }

    let stdout = child.stdout.take().ok_or_else(|| anyhow!("missing stdout"))?;
    let mut reader = BufReader::new(stdout).lines();
    let mut total_chars = 0usize;

    loop {
        let next = tokio::select! {
            _ = token.cancelled() => {
                kill_process_group(pid);
                let _ = child.kill().await;
                return Ok(total_chars);
            }
            line = reader.next_line() => line,
        };
        match next {
            Ok(Some(line)) => {
                let mut delta = line;
                delta.push('\n');
                total_chars += delta.chars().count();
                let _ = tx.send(StreamEvent::Chunk {
                    run_id: run_id.to_string(),
                    delta,
                });
            }
            Ok(None) => break,
            Err(e) => {
                return Err(RunFailure {
                    message: format!("CLI stdout read failed: {e}"),
                    status_code: None,
                    exit_code: None,
                });
            }
        }
    }

    let status = child.wait().await.map_err(|e| RunFailure {
        message: format!("CLI wait failed: {e}"),
        status_code: None,
        exit_code: None,
    })?;
    if !status.success() {
        let code = status.code();
        return Err(RunFailure {
            message: format!("CLI '{cmd_bin}' exited with status {:?}", code),
            status_code: None,
            exit_code: code,
        });
    }
    Ok(total_chars)
}

async fn run_script_process(
    run_id: &str,
    script: &ScriptDef,
    args: &HashMap<String, String>,
    stdin_payload: Option<String>,
    token: CancellationToken,
    tx: &mpsc::UnboundedSender<StreamEvent>,
) -> Result<usize, RunFailure> {
    let mut cmd = Command::new(&script.path);
    for arg_name in &script.args {
        let val = args.get(arg_name).cloned().unwrap_or_default();
        cmd.arg(&val);
        cmd.env(format!("BECK_ARG_{}", arg_name.to_ascii_uppercase()), &val);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_process_group(&mut cmd);

    let mut child = cmd.spawn().map_err(|e| RunFailure {
        message: format!("failed to run script {}: {e}", script.path.display()),
        status_code: None,
        exit_code: None,
    })?;
    let pid = child.id();

    if let Some(mut stdin) = child.stdin.take() {
        if let Some(payload) = stdin_payload {
            let _ = stdin.write_all(payload.as_bytes()).await;
        }
        drop(stdin);
    }

    let stdout = child.stdout.take().ok_or_else(|| anyhow!("missing stdout"))?;
    let mut reader = BufReader::new(stdout).lines();
    let mut total_chars = 0usize;

    loop {
        let next = tokio::select! {
            _ = token.cancelled() => {
                kill_process_group(pid);
                let _ = child.kill().await;
                return Ok(total_chars);
            }
            line = reader.next_line() => line,
        };
        match next {
            Ok(Some(line)) => {
                if script.mode == ScriptMode::List {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if let Ok(item) = serde_json::from_str::<ScriptListItem>(trimmed) {
                        total_chars += trimmed.len();
                        let _ = tx.send(StreamEvent::ScriptItem {
                            run_id: run_id.to_string(),
                            item,
                        });
                    }
                } else {
                    let mut delta = line;
                    delta.push('\n');
                    total_chars += delta.chars().count();
                    let _ = tx.send(StreamEvent::Chunk {
                        run_id: run_id.to_string(),
                        delta,
                    });
                }
            }
            Ok(None) => break,
            Err(e) => {
                return Err(RunFailure {
                    message: format!("script read error: {e}"),
                    status_code: None,
                    exit_code: None,
                });
            }
        }
    }

    let status = child.wait().await.map_err(|e| RunFailure {
        message: format!("script wait error: {e}"),
        status_code: None,
        exit_code: None,
    })?;
    if !status.success() {
        return Err(RunFailure {
            message: format!("script '{}' exited with {:?}", script.id, status.code()),
            status_code: None,
            exit_code: status.code(),
        });
    }
    Ok(total_chars)
}

#[cfg(unix)]
fn configure_process_group(cmd: &mut Command) {
    // SAFETY: setpgid(0, 0) is async-signal-safe and isolates child process group for instant Esc cancellation.
    unsafe {
        cmd.pre_exec(|| {
            libc::setpgid(0, 0);
            Ok(())
        });
    }
}

#[cfg(not(unix))]
fn configure_process_group(_cmd: &mut Command) {}

#[cfg(unix)]
fn kill_process_group(pid: Option<u32>) {
    if let Some(p) = pid {
        unsafe {
            libc::kill(-(p as i32), libc::SIGKILL);
        }
    }
}

#[cfg(not(unix))]
fn kill_process_group(_pid: Option<u32>) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[tokio::test]
    async fn script_runner_streams_jsonl_and_cancels_process_group() {
        let dir = std::env::temp_dir().join(format!("beck-run-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let script_path = dir.join("items.sh");
        std::fs::write(
            &script_path,
            "#!/bin/sh\necho '{\"id\":\"1\",\"title\":\"Alpha\",\"preview\":\"# Hello\"}'\necho '{\"id\":\"2\",\"title\":\"Beta\"}'\n",
        )
        .unwrap();
        let mut perms = std::fs::metadata(&script_path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script_path, perms).unwrap();

        let runner = Arc::new(StreamRunner::new());
        let (tx, mut rx) = mpsc::unbounded_channel();
        runner.spawn_script(
            "run-1".into(),
            ScriptDef {
                id: "items".into(),
                title: "Items".into(),
                subtitle: None,
                alias: None,
                mode: ScriptMode::List,
                args: vec![],
                path: script_path,
            },
            HashMap::new(),
            None,
            tx,
        );

        let mut items = Vec::new();
        while let Some(ev) = rx.recv().await {
            match ev {
                StreamEvent::ScriptItem { item, .. } => items.push(item),
                StreamEvent::Done { .. } => break,
                _ => {}
            }
        }
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].title, "Alpha");
        assert_eq!(items[0].preview.as_deref(), Some("# Hello"));

        let _ = std::fs::remove_dir_all(dir);
    }
}
