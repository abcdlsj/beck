<p align="center">
  <img src="assets/icon/appicon.svg" width="112" alt="Beck icon">
</p>

<h1 align="center">Beck</h1>

<p align="center">
  <b>A local-first, plain-text, zero-noise keyboard command palette for macOS.</b><br>
  Built with Rust, native macOS frameworks, Tauri v2, and SolidJS.
</p>

<p align="center">
  <a href="README.md"><img src="https://img.shields.io/badge/English-141416?style=for-the-badge" alt="English"></a>
  <a href="README.zh-CN.md"><img src="https://img.shields.io/badge/%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87-52525b?style=for-the-badge" alt="简体中文"></a>
</p>

<p align="center">
  <a href="https://github.com/abcdlsj/beck/releases/latest">
    <img src="https://img.shields.io/github/v/release/abcdlsj/beck?style=flat-square&color=141416&labelColor=27272a" alt="Latest Release">
  </a>
  <a href="https://github.com/abcdlsj/beck/releases">
    <img src="https://img.shields.io/github/downloads/abcdlsj/beck/total?style=flat-square&color=141416&labelColor=27272a" alt="Downloads">
  </a>
  <img src="https://img.shields.io/badge/macOS-13%2B%20Apple%20Silicon-141416?style=flat-square&logo=apple&logoColor=white&labelColor=27272a" alt="macOS 13+ Apple Silicon">
  <img src="https://img.shields.io/badge/Rust-Tauri%20v2-141416?style=flat-square&logo=rust&logoColor=white&labelColor=27272a" alt="Rust + Tauri v2">
  <a href="https://github.com/abcdlsj/beck/actions/workflows/ci.yml">
    <img src="https://img.shields.io/github/actions/workflow/status/abcdlsj/beck/ci.yml?branch=main&style=flat-square&label=CI&labelColor=27272a" alt="CI">
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/github/license/abcdlsj/beck?style=flat-square&color=141416&labelColor=27272a" alt="MIT License">
  </a>
</p>

<p align="center">
  <a href="https://github.com/abcdlsj/beck/releases/latest">Download for macOS</a>
  &nbsp;·&nbsp;
  <a href="#features">Features</a>
  &nbsp;·&nbsp;
  <a href="#screenshots">Screenshots</a>
  &nbsp;·&nbsp;
  <a href="#configuration">Configuration</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/abcdlsj/beck/issues">Feedback</a>
</p>

<p align="center">
  <code>brew install --cask abcdlsj/tap/beck</code>
</p>

<p align="center">
  <img src="assets/social/social-preview-2400x1260.png" width="840" alt="Beck — Local-first command launcher for macOS">
</p>

<p align="center">
  <img src="assets/social/demo.webp" width="840" alt="Beck 15-second demo: launcher, inline dev calculator, clipboard inspector, Markdown AI pipes">
</p>

---

## Why Beck

*At one's beck and call* — a launcher should execute in milliseconds and get out of your way.

Modern commercial launchers keep drifting toward forced accounts, subscription upsells, bundled AI chat sidebars, and opaque plugin ecosystems. **Beck** takes the opposite path:

1. **Plain-text & local-first** — Every setting, AI prompt, snippet, and script lives as readable files in `~/.config/beck/`. Edit them in your favorite editor, version them with Git, or let coding agents maintain them.
2. **AI as a Unix pipe** — Zero AI clutter on the main screen. AI only wakes when you invoke an explicit `prompts/*.md` command or alias, streams output cleanly, copies or replaces your selection, and disappears.
3. **Zero commercial noise** — No accounts, no paywalls, no telemetry, no update red dots, and no promotional banners anywhere in the UI.

---

## Screenshots

<table>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/en/inline-calc-light.png" alt="Beck Inline Calculator and Light Mode"><br>
      <sub><b>Crisp Light &amp; Inline Dev Calculator</b> — Zero-prefix conversions, <code>:port</code> killer &amp; system commands</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/en/clipboard-inspector.png" alt="Beck Clipboard Split Inspector"><br>
      <sub><b>Split Inspector</b> — Privacy-aware clipboard history with syntax highlighting, images &amp; color swatches</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/en/stream-canvas.png" alt="Beck AI Stream Canvas"><br>
      <sub><b>AI Stream Canvas</b> — Markdown prompts as Unix pipes with follow-up &amp; in-place selection replacement</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/en/settings-sync.png" alt="Beck Inline Settings and Sync"><br>
      <sub><b>Inline Settings &amp; Sync</b> — Layout presets, Shuangpin, Git config sync &amp; E2EE S3 / Cloudflare R2</sub>
    </td>
  </tr>
</table>

---

## Features

### Millisecond Search, Bilingual Pinyin & Muscle Memory
- **Instant Wake (`< 15 ms`) & Zero Dropped First Keys**: A warm, non-activating `NSPanel` floats cleanly above fullscreen apps without triggering Space switches, backed by a `CGEventTap` ring pre-buffer that replays keystrokes typed while waking.
- **Sub-2 ms Bilingual Search**: In-memory Nucleo fuzzy matcher with English, localized Chinese names, Full Pinyin, Pinyin initials, and Shuangpin (`Xiaohe` / `Microsoft`).
- **Deterministic Pinned Aliases**: Pin short aliases (e.g. `c` for editor, `cb` for clipboard, `tr` for translate) that always rank `#0` regardless of frecency drift.
- **Quiet Precision UI**: Native Dark HUD and Crisp Light themes with optical font-rendering parity, 3 unified layout presets (`Compact`, `Default`, `Large`), and native 120 Hz ProMotion scrolling.

### Built-In macOS Power Toolkit (Zero Extensions Needed)
- **Zero-Prefix Inline Developer Calculator (`< 0.3 ms`)**: Arithmetic & bitwise ops, hex/binary conversions, offline currency & unit conversions, Unix timestamp ↔ date, Base64 / URL / JWT offline decoding (with expiry warnings), color (`HEX` / `RGB` / `HSL` / `OKLCH`), UUID, and hashes right in the search bar.
- **Privacy-Aware Clipboard History**: Tracks text, code, images, URLs, file lists, and colors with BLAKE3 content-addressed blobs. Automatically skips password managers (`ConcealedType` / `TransientType` + configurable app blacklist) and auto-prunes unpinned entries.
- **Snippets & Quicklinks**: Searchable in-panel or globally expanded silently via `;keyword` with dynamic placeholders (`{{clipboard}}`, `{{selection}}`, date offsets, inline parameter slots, and cursor placement).
- **Window Tiling & `:port` Process Killer**: Snap active windows (left/right/top/bottom halves, center 75%, maximize, move across displays) and type `:3000` to inspect listening TCP/UDP processes via `libproc` (`↵` graceful terminate, `⌘↵` force kill).
- **Native macOS System Commands**: Empty/open Trash, toggle hidden files, eject disks, relaunch Finder, lock/sleep/restart/shut down, toggle Dark Mode, mute audio, toggle desktop icons & Dock auto-hide — with in-panel two-step confirmation for destructive actions.
- **App Uninstaller & Local Stats**: Inspect an app's `~/Library` leftovers before moving them reversibly to Trash, and view local-only usage analytics (`Stats & Wrapped`) from `state.db`.

### AI Pipes & Language-Agnostic Scripts
- **Markdown Files as First-Class AI Commands**: Drop any `.md` file in `~/.config/beck/prompts/` with frontmatter declaring `title`, `alias`, `provider`, `input` (`selection_or_clipboard` / `selection` / `args`), and `output` (`canvas` / `replace_selection` / `copy_and_close`).
- **BYOK HTTP SSE + Local CLI Piping**: Mix OpenAI, Anthropic, Gemini, or Ollama endpoints with local authenticated CLI agents over `stdin` / `stdout`, complete with `⌘R` fallback retry and instant `Esc` cancellation.
- **Zero-Build Script Extensions**: Put any executable Shell, Python, Go, or Rust binary in `~/.config/beck/scripts/` and print JSONL lines to `stdout` to render native searchable lists, Markdown previews, and `⌘K` actions.

### Hot/Cold Storage & Unified Cloud Sync
- **Clean Local Separation**: Plain-text cold config in `~/.config/beck/` (with gitignored `local.toml` machine overrides) stays separate from SQLite WAL/FTS5 `state.db` + BLAKE3 `blobs/` in `~/Library/Application Support/beck/`.
- **Choose One Sync Track (`Off` / `Git` / `S3 & R2`)**:
  - **Git**: Debounced, non-interactive auto-rebase sync for your plain-text config, prompts, snippets, and scripts (zero secrets stored in Git).
  - **S3 / Cloudflare R2 (All-in-One E2EE)**: Client-side encrypted sync of both config and hot state (clipboard history, pins, tombstones, frecency, and lazy-loaded blobs) using `Argon2id` + `XChaCha20-Poly1305` + HLC per-device oplogs, with credentials stored in macOS Keychain.

---

## Install

1. Download the latest `Beck-vX.Y.Z-aarch64.dmg` from [GitHub Releases](https://github.com/abcdlsj/beck/releases/latest).
2. Drag **Beck.app** into **Applications** and launch it.
3. Press **`⌥ Space`** (customizable in Settings) from anywhere to wake Beck. Subsequent releases can be installed seamlessly via the built-in Ed25519-verified auto-updater.

> **macOS Gatekeeper note**: Releases are currently ad-hoc signed. If macOS warns that the app is from an unidentified developer on first launch, run:
> ```sh
> xattr -dr com.apple.quarantine /Applications/Beck.app
> ```

> **Permissions**: Grant **Accessibility** (for high-priority global hotkey over browsers, selection capture, cursor injection, and window tiling) and optionally **Input Monitoring** (for zero-drop pre-buffering and global `;keyword` snippet expansion) in *System Settings → Privacy & Security*.

---

## Keyboard Navigation

| Shortcut | Action |
| :-- | :-- |
| `⌥ Space` | Wake / hide Beck (configurable in Settings) |
| `↑` / `↓` · `Ctrl+N` / `Ctrl+P` · `Ctrl+J` / `Ctrl+K` | Move selection up / down |
| `⌘1` – `⌘8` | Hold `⌘` to preview indices, press `⌘1`–`⌘8` to execute directly |
| `↵` / `⌘↵` | Primary action / secondary action (e.g. Reveal in Finder, Replace Selection, Inject) |
| `⌘K` | Open bottom-right secondary action popover (pin alias, copy path, delete, etc.) |
| `Ctrl+U` / `Ctrl+D` · `⌥↑` / `⌥↓` | Scroll preview pane or AI Stream Canvas |
| `Esc` | Predictable single-step unwind (popover → active stream → subview → clear query → hide) |
| `⌘,` | Open / close inline Settings |

---

## Configuration

All user-editable configuration lives in `~/.config/beck/` and hot-reloads automatically on save:

```text
~/.config/beck/
├── config.toml       # Global settings (hotkey, theme, layout, AI providers, quicklinks, sync)
├── local.toml        # Optional machine-local override (gitignored)
├── prompts/*.md      # Markdown AI pipeline commands
├── snippets/         # TOML or Markdown snippet libraries
└── scripts/          # Executable JSONL extension scripts
```

Minimal `~/.config/beck/config.toml` example:

```toml
[general]
hotkey = "Option+Space"
language = "system"        # "system", "en", or "zh"
theme = "system"           # "system", "dark", or "light"
layout_size = "default"    # "compact", "default", or "large"
shuangpin_scheme = "xiaohe" # "xiaohe", "microsoft", or "none"

[clipboard]
retention_days = 30
enter_action = "copy"      # "copy" or "paste"

[sync]
mode = "off"               # "off", "git", or "s3"
```

---

## Development

Requires **macOS 13+**, **Rust (stable)**, **Node.js 22+**, and **pnpm 10+**.

```sh
pnpm install
pnpm build
cargo test --workspace
APPLE_SIGNING_IDENTITY="-" pnpm tauri build --bundles app,dmg
```

## Architecture

```text
beck/
├── crates/
│   ├── beck-core/        # Platform-agnostic catalog, Nucleo + Pinyin/Shuangpin, calc, SQLite/FTS5, blobs, HLC
│   ├── beck-platform/    # macOS NSPanel, CGEventTap, AXUIElement, NSPasteboard, libproc, Keychain, system commands
│   └── beck-sync/        # Git auto-rebase sync & E2EE S3 / R2 sync (Argon2id + XChaCha20-Poly1305)
├── src-tauri/            # Tauri v2 host, IPC commands, icon protocol & Ed25519 auto-updater
├── src/                  # SolidJS + TypeScript UI shell (Root List, Split Inspector, Stream Canvas, Settings)
├── assets/
│   ├── icon/             # Parametric SVG app icon generator
│   └── screenshots/      # EN & ZH documentation screenshots
└── docs/                 # Architecture & visual design specification (DESIGN.md)
```

---

## Feedback & License

Found a bug or have a feature suggestion? Open an issue on [GitHub Issues](https://github.com/abcdlsj/beck/issues).

Licensed under the [MIT License](LICENSE).
