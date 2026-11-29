use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

/// Cold, hot, and derived cache directory layout per DESIGN.md Section 2.3.
#[derive(Debug, Clone)]
pub struct BeckPaths {
    /// Cold config layer: `~/.config/beck/`
    pub config_dir: PathBuf,
    /// Hot state layer: `~/Library/Application Support/beck/`
    pub state_dir: PathBuf,
    /// Derived cache layer: `~/Library/Caches/beck/`
    pub cache_dir: PathBuf,
}

impl BeckPaths {
    pub fn default_paths() -> Result<Self> {
        let home = dirs::home_dir().context("cannot determine home directory")?;
        let config_dir = home.join(".config").join("beck");
        #[cfg(target_os = "macos")]
        let state_dir = home
            .join("Library")
            .join("Application Support")
            .join("beck");
        #[cfg(not(target_os = "macos"))]
        let state_dir = dirs::data_local_dir()
            .unwrap_or_else(|| home.join(".local/share"))
            .join("beck");

        #[cfg(target_os = "macos")]
        let cache_dir = home.join("Library").join("Caches").join("beck");
        #[cfg(not(target_os = "macos"))]
        let cache_dir = dirs::cache_dir()
            .unwrap_or_else(|| home.join(".cache"))
            .join("beck");

        Ok(Self {
            config_dir,
            state_dir,
            cache_dir,
        })
    }

    pub fn from_roots(
        config_dir: impl Into<PathBuf>,
        state_dir: impl Into<PathBuf>,
        cache_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            config_dir: config_dir.into(),
            state_dir: state_dir.into(),
            cache_dir: cache_dir.into(),
        }
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    /// Optional machine-local override file (`~/.config/beck/local.toml`, gitignored).
    pub fn local_config_file(&self) -> PathBuf {
        self.config_dir.join("local.toml")
    }

    pub fn snippets_dir(&self) -> PathBuf {
        self.config_dir.join("snippets")
    }

    pub fn prompts_dir(&self) -> PathBuf {
        self.config_dir.join("prompts")
    }

    pub fn scripts_dir(&self) -> PathBuf {
        self.config_dir.join("scripts")
    }

    pub fn state_db(&self) -> PathBuf {
        self.state_dir.join("state.db")
    }

    pub fn blobs_dir(&self) -> PathBuf {
        self.state_dir.join("blobs")
    }

    pub fn icons_cache_dir(&self) -> PathBuf {
        self.cache_dir.join("icons")
    }

    pub fn rates_cache_file(&self) -> PathBuf {
        self.cache_dir.join("rates.json")
    }

    pub fn tmp_cache_dir(&self) -> PathBuf {
        self.cache_dir.join("tmp")
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [
            &self.config_dir,
            &self.snippets_dir(),
            &self.prompts_dir(),
            &self.scripts_dir(),
            &self.state_dir,
            &self.blobs_dir(),
            &self.cache_dir,
            &self.icons_cache_dir(),
            &self.tmp_cache_dir(),
        ] {
            fs::create_dir_all(dir)
                .with_context(|| format!("failed to create directory {}", dir.display()))?;
        }
        Ok(())
    }

    /// Seeds clean plain-text defaults on first launch without touching existing user files.
    pub fn seed_defaults_if_missing(&self) -> Result<()> {
        self.ensure_dirs()?;

        let config_path = self.config_file();
        if !config_path.exists() {
            fs::write(&config_path, DEFAULT_CONFIG_TOML)
                .with_context(|| format!("failed to write {}", config_path.display()))?;
        }

        // Seed one starter prompt if prompts/ is completely empty
        if is_dir_empty(&self.prompts_dir()) {
            let prompt_path = self.prompts_dir().join("translate.md");
            fs::write(&prompt_path, STARTER_TRANSLATE_PROMPT)?;
            let explain_path = self.prompts_dir().join("explain.md");
            fs::write(&explain_path, STARTER_EXPLAIN_PROMPT)?;
        }

        // Seed one starter snippet file if snippets/ is completely empty
        if is_dir_empty(&self.snippets_dir()) {
            let snippet_path = self.snippets_dir().join("defaults.toml");
            fs::write(&snippet_path, STARTER_SNIPPETS_TOML)?;
        }

        Ok(())
    }
}

fn is_dir_empty(path: &Path) -> bool {
    fs::read_dir(path)
        .map(|mut it| it.next().is_none())
        .unwrap_or(true)
}

const DEFAULT_CONFIG_TOML: &str = r#"# beck configuration — plain text, local-first.
# Secrets should reference environment variable names or macOS Keychain keys.

[general]
hotkey = "Option+Space"
theme = "system" # "system" | "dark" | "light"
interface_font = "SF Pro Text"
text_font = "JetBrains Mono"
search_engine_url = "https://www.google.com/search?q={{query}}"
default_ai_prompt = "explain"
shuangpin_scheme = "xiaohe" # "xiaohe" | "microsoft" | "none"

[clipboard]
retention_days = 30
max_items = 2000
enter_action = "copy" # "copy" | "paste"
blacklist_bundle_ids = [
  "com.agilebits.onepassword7",
  "com.1password.1password",
  "com.bitwarden.desktop",
  "com.apple.keychainaccess",
  "org.keepassxc.keepassxc",
  "com.lastpass.LastPass",
]

[ai.providers.openai]
kind = "openai"
endpoint = "https://api.openai.com/v1/chat/completions"
api_key_env = "OPENAI_API_KEY"
default_model = "gpt-4o-mini"
fallback_model = "gpt-4o"

[ai.providers.anthropic]
kind = "anthropic"
endpoint = "https://api.anthropic.com/v1/messages"
api_key_env = "ANTHROPIC_API_KEY"
default_model = "claude-3-5-haiku-latest"
fallback_model = "claude-3-7-sonnet-latest"

[ai.providers.ollama]
kind = "ollama"
endpoint = "http://127.0.0.1:11434/api/chat"
default_model = "qwen2.5:7b"

[ai.providers.claude-cli]
kind = "cli"
command = "claude"
args = ["-p"]

[[quicklinks]]
id = "gh"
title = "GitHub Repository"
alias = "gh"
url_template = "https://github.com/{{repo}}"

[[quicklinks]]
id = "mdn"
title = "MDN Web Docs"
alias = "mdn"
url_template = "https://developer.mozilla.org/en-US/search?q={{query}}"

[sync]
mode = "off" # "off" | "git" | "s3" (pick one; s3 syncs both config files and encrypted state)

[sync.git]
remote = "origin"
branch = "main"
debounce_secs = 5
pull_interval_secs = 300

[sync.s3]
endpoint = ""
region = "auto"
bucket = ""
prefix = "beck/"
access_key_keychain = "beck-s3-access-key"
secret_key_keychain = "beck-s3-secret-key"
access_key_env = "BECK_S3_ACCESS_KEY"
secret_key_env = "BECK_S3_SECRET_KEY"
keychain_master_key = "beck-sync-master-key"
push_debounce_secs = 5
pull_interval_secs = 300
max_blob_mb = 20
oplog_retention_days = 14
"#;

const STARTER_TRANSLATE_PROMPT: &str = r#"---
title: Translate
alias: tr
provider: openai
model: gpt-4o-mini
fallback_provider: ollama
input: selection_or_clipboard
output: canvas
system: You are a precise bilingual translator between English and Simplified Chinese. Output only the translation without commentary.
---
Translate the following text between English and Simplified Chinese (auto-detect source language):

{{input}}
"#;

const STARTER_EXPLAIN_PROMPT: &str = r#"---
title: Quick Ask
alias: ask
provider: openai
model: gpt-4o-mini
fallback_provider: ollama
input: args
output: canvas
system: Be concise, direct, and technical. Use Markdown formatting when helpful.
---
{{input}}
"#;

const STARTER_SNIPPETS_TOML: &str = r#"[[snippets]]
id = "today"
title = "Today ISO Date"
keyword = ";date"
alias = "dt"
content = "{{date:%Y-%m-%d}}"

[[snippets]]
id = "now"
title = "Current Timestamp"
keyword = ";now"
content = "{{date:%Y-%m-%d %H:%M:%S}}"

[[snippets]]
id = "code-fence"
title = "Markdown Code Block"
keyword = ";code"
content = "```{{lang}}\n{{cursor}}\n```"
"#;
