<p align="center">
  <img src="assets/icon/appicon.svg" width="112" alt="Beck 图标">
</p>

<h1 align="center">Beck</h1>

<p align="center">
  <b>面向 macOS 的本地优先、纯文本驱动、零商业噪音键盘命令中枢。</b><br>
  基于 Rust、macOS 原生框架、Tauri v2 与 SolidJS 构建。
</p>

<p align="center">
  <a href="README.md"><img src="https://img.shields.io/badge/English-52525b?style=for-the-badge" alt="English"></a>
  <a href="README.zh-CN.md"><img src="https://img.shields.io/badge/%E7%AE%80%E4%BD%93%E4%B8%AD%E6%96%87-141416?style=for-the-badge" alt="简体中文"></a>
</p>

<p align="center">
  <a href="https://github.com/abcdlsj/beck/releases/latest">
    <img src="https://img.shields.io/github/v/release/abcdlsj/beck?style=flat-square&color=141416&labelColor=27272a" alt="最新版本">
  </a>
  <a href="https://github.com/abcdlsj/beck/releases">
    <img src="https://img.shields.io/github/downloads/abcdlsj/beck/total?style=flat-square&color=141416&labelColor=27272a" alt="总下载量">
  </a>
  <img src="https://img.shields.io/badge/macOS-13%2B%20Apple%20Silicon-141416?style=flat-square&logo=apple&logoColor=white&labelColor=27272a" alt="macOS 13+ Apple Silicon">
  <img src="https://img.shields.io/badge/Rust-Tauri%20v2-141416?style=flat-square&logo=rust&logoColor=white&labelColor=27272a" alt="Rust + Tauri v2">
  <a href="https://github.com/abcdlsj/beck/actions/workflows/ci.yml">
    <img src="https://img.shields.io/github/actions/workflow/status/abcdlsj/beck/ci.yml?branch=main&style=flat-square&label=CI&labelColor=27272a" alt="CI 状态">
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/github/license/abcdlsj/beck?style=flat-square&color=141416&labelColor=27272a" alt="MIT 协议">
  </a>
</p>

<p align="center">
  <a href="https://github.com/abcdlsj/beck/releases/latest">下载 macOS 安装包</a>
  &nbsp;·&nbsp;
  <a href="#核心特性">核心特性</a>
  &nbsp;·&nbsp;
  <a href="#界面预览">界面预览</a>
  &nbsp;·&nbsp;
  <a href="#配置文件">配置文件</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/abcdlsj/beck/issues">问题反馈</a>
</p>

<p align="center">
  <code>brew install --cask abcdlsj/tap/beck</code>
</p>

<p align="center">
  <img src="assets/social/social-preview-2400x1260.png" width="840" alt="Beck — 面向 macOS 的本地优先键盘命令中枢">
</p>

<p align="center">
  <img src="assets/social/demo.webp" width="840" alt="Beck 15 秒功能演示：主检索、内联开发计算器、剪贴板检视、Markdown AI 管道">
</p>

---

## 为什么做 Beck

取意 *at one's beck and call* —— 随召即应的启动器应当在毫秒间完成指令，然后立刻隐退。

如今主流商业启动器越来越臃肿，充斥着账号绑定、付费订阅弹窗、常驻 AI 聊天入口和封闭黑盒格式。**Beck** 选择回归克制与透明：

1. **纯文本与本地优先**：所有配置、AI Prompt 模板、Snippets 与扩展脚本均以人类可读的纯文本存放在 `~/.config/beck/`，天然适配你的编辑器、Git 版本管理与 Coding Agent 维护。
2. **AI 退化为 Unix 管道**：默认主面板零 AI 干扰，仅在触发你显式定义的 `prompts/*.md` 命令或别名时按需唤醒，流式输出结果、复制或原地替换选区后即退出。
3. **零商业噪音契约**：无账号体系、无订阅引导、无遥测上报、无红点推广，始终保持干净锋利的精密工具感。

---

## 界面预览

<table>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/zh/inline-calc-light.png" alt="Beck 浅色外观与内联计算台"><br>
      <sub><b>浅色外观与内联开发者计算台</b> — 零前缀汇率/单位换算、<code>:port</code> 端口清理与系统指令</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/zh/clipboard-inspector.png" alt="Beck 剪贴板双栏检视器"><br>
      <sub><b>双栏检视器</b> — 隐私感知剪贴板历史，支持代码高亮、透明图片与多格式色板预览</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="assets/screenshots/zh/stream-canvas.png" alt="Beck AI 流式画布"><br>
      <sub><b>AI 流式画布</b> — Markdown 文件即管道命令，支持追问、备用模型重试与 <code>⌘↵</code> 原地替换选区</sub>
    </td>
    <td width="50%" align="center">
      <img src="assets/screenshots/zh/settings-sync.png" alt="Beck 偏好设置与云同步"><br>
      <sub><b>内联偏好设置与跨设备同步</b> — 三档布局、双拼方案、Git 纯文本同步与 S3 / R2 端到端加密同步</sub>
    </td>
  </tr>
</table>

---

## 核心特性

### 毫秒级响应、双语拼音与肌肉记忆保护
- **瞬时唤醒（`< 15 ms`）不吞首字**：预热常驻的非激活悬浮面板（`NSPanel`）可直接浮于全屏应用之上且不触发桌面 Space 切换；底层 `CGEventTap` 环形预缓冲区确保盲打首字符零丢失。
- **亚 2 ms 双语模糊检索**：纯内存 Nucleo 检索引擎，同步索引应用英文原名、中文本地化名称、全拼、拼音首字母及双拼（支持小鹤双拼与微软双拼）。
- **显式钉死别名（Pinned Alias）**：为高频应用、命令、Snippet 或 Prompt 钉死短别名（如 `c`、`cb`、`tr`），精确命中时无条件排在第 0 位，杜绝频次漂移破坏肌肉记忆。
- **Quiet Precision 视觉系统**：原生深色 HUD 与浅色外观（针对亮暗模式独立优化字体抗锯齿与字距平衡），内置 `紧凑 / 默认 / 宽松` 三档布局与 120 Hz ProMotion 流畅滚动。

### 开箱即用的 macOS 高频工具集（零插件依赖）
- **零前缀内联开发者计算台（`< 0.3 ms`）**：直接在搜索框输入即可完成四则与位运算、十六进制/二进制互转、离线汇率与物理单位换算、Unix 秒/毫秒时间戳双向解析、Base64 / URL / JWT 离线解码（高亮过期状态）、`HEX / RGB / HSL / OKLCH` 色值转换、UUID 与哈希生成。
- **隐私感知剪贴板历史**：支持文本、代码、图片、链接、文件列表与色值识别去重，大对象按 BLAKE3 内容寻址落盘。自动跳过 1Password / Bitwarden 等密码管理器的 `ConcealedType` / `TransientType` 敏感数据，支持来源应用黑名单与未置顶条目自动过期清理。
- **参数化 Snippets 与 Quicklinks**：支持面板内检索插入及全局 `;keyword` 静默缩写展开，内置 `{{clipboard}}`、`{{selection}}`、动态日期偏移、顶栏内联参数槽与展开后自动光标归位。
- **窗口分屏与 `:port` 端口快杀**：内置无拖影窗口分屏（左右/上下半屏、居中 75%、最大化、跨屏移窗）；输入 `:3000` 通过原生 `libproc` 即时列出监听进程，回车温和终止，`⌘↵` 强制结束。
- **macOS 原生系统指令**：内置清空/打开废纸篓、切换隐藏文件、推出全部磁盘、重启访达、锁屏、睡眠、重启、关机、退出登录、切换深浅色、静音、桌面图标与程序坞自动隐藏；高风险操作强制在面板内执行无弹窗两步按键确认。
- **应用彻底卸载与本地统计**：扫描应用本体及 `~/Library` 残留文件并可逆移至废纸篓；支持纯本地 `state.db` 驱动的年度使用统计（`Stats & Wrapped`）。

### AI Unix 管道与语言无关脚本协议
- **Markdown 文件即一级 AI 命令**：在 `~/.config/beck/prompts/` 放入 `.md` 文件，通过顶部 frontmatter 声明标题、别名、模型提供方、输入源（优先选区回退剪贴板 / 仅选区 / 参数）及输出模式（流式画布 / 原地替换选区 / 静默复制并关窗）。
- **BYOK HTTP SSE + 本地 CLI 混编**：既可直连 OpenAI、Anthropic、Gemini 或本地 Ollama 流式接口，也可通过 `stdin / stdout` 管道调用本机已登录的命令行 Agent 工具，支持 `⌘R` 备用模型重试与 `Esc` 毫秒级取消。
- **零构建脚本扩展协议**：在 `~/.config/beck/scripts/` 放入任意可执行 Shell、Python、Go 或编译产物，向标准输出打印 JSONL 行对象即可原生渲染为可检索列表、右侧 Markdown 预览与 `⌘K` 二级动作。

### 冷热分层存储与统一双轨云同步
- **清晰冷热分离**：纯文本冷配置集中在 `~/.config/beck/`（支持被 `.gitignore` 忽略的本机覆盖文件 `local.toml`），与位于 `~/Library/Application Support/beck/` 的 SQLite WAL/FTS5 `state.db` 及 BLAKE3 `blobs/` 彻底分离。
- **统一单选云同步（`关闭` / `Git` / `S3 & R2`）**：
  - **Git 纯文本同步**：防抖非交互自动变基同步配置、Prompts、Snippets 与 Scripts，仓库不含任何明文密钥。
  - **S3 / Cloudflare R2 全量端到端加密同步**：通过 `Argon2id` + `XChaCha20-Poly1305` 客户端加密与 HLC 按设备分片日志，全量同步配置、剪贴板历史、置顶/删除墓碑、Frecency 权重及按需懒加载 Blob，凭证托管于 macOS Keychain。

---

## 安装方式

1. 前往 [GitHub Releases](https://github.com/abcdlsj/beck/releases/latest) 下载最新的 `Beck-vX.Y.Z-aarch64.dmg`。
2. 将 **Beck.app** 拖入 **Applications（应用程序）** 文件夹并打开。
3. 在任意应用按下 **`⌥ Space`**（可在设置中修改）即可唤醒 Beck。后续版本支持通过内置 Ed25519 签名校验实现应用内平滑更新。

> **macOS 首次打开提示**：目前安装包为自签名，若系统提示「无法验证开发者 / 已损坏」，在终端执行以下命令即可正常打开：
> ```sh
> xattr -dr com.apple.quarantine /Applications/Beck.app
> ```

> **系统权限说明**：建议在 *系统设置 → 隐私与安全性* 中授予 **辅助功能**（用于浏览器等场景下的高优先级全局热键、选区读取、光标注入与窗口分屏），以及按需授予 **输入监控**（用于零吞字预缓冲与全局 `;keyword` 静默片段展开）。

---

## 键盘导航速查

| 快捷键 | 功能说明 |
| :-- | :-- |
| `⌥ Space` | 全局唤醒 / 隐藏 Beck（可在偏好设置中自定义） |
| `↑` / `↓` · `Ctrl+N` / `Ctrl+P` · `Ctrl+J` / `Ctrl+K` | 上下移动列表选中项 |
| `⌘1` – `⌘8` | 按住 `⌘` 显示序号，直接按 `⌘1`–`⌘8` 直达执行 |
| `↵` / `⌘↵` | 执行主动作 / 次动作（如在访达中显示、原地替换选区、直接注入） |
| `⌘K` | 打开右下角二级动作浮层（钉死别名、复制路径、删除等） |
| `Ctrl+U` / `Ctrl+D` · `⌥↑` / `⌥↓` | 滚动双栏预览区或 AI 流式画布 |
| `Esc` | 可预测单步回退（二级浮层 → 中断流式 → 退出子视图 → 清空输入 → 隐藏面板） |
| `⌘,` | 打开 / 返回内联偏好设置 |

---

## 配置文件

所有用户配置保存在 `~/.config/beck/`，修改保存后自动热加载生效：

```text
~/.config/beck/
├── config.toml       # 全局配置（热键、外观、布局、AI 提供方、Quicklinks、同步）
├── local.toml        # 可选本机专属覆盖配置（已被 .gitignore 忽略）
├── prompts/*.md      # Markdown 格式 AI 管道命令
├── snippets/         # TOML 或 Markdown 文本片段库
└── scripts/          # 可执行 JSONL 扩展脚本
```

`~/.config/beck/config.toml` 核心配置示例：

```toml
[general]
hotkey = "Option+Space"
language = "system"         # "system"、"zh" 或 "en"
theme = "system"            # "system"、"dark" 或 "light"
layout_size = "default"     # "compact"、"default" 或 "large"
shuangpin_scheme = "xiaohe" # "xiaohe"、"microsoft" 或 "none"

[clipboard]
retention_days = 30
enter_action = "copy"       # "copy" 或 "paste"

[sync]
mode = "off"                # "off"、"git" 或 "s3"
```

---

## 本地开发与构建

需要 **macOS 13+**、**Rust (stable)**、**Node.js 22+** 与 **pnpm 10+**。

```sh
pnpm install
pnpm build
cargo test --workspace
APPLE_SIGNING_IDENTITY="-" pnpm tauri build --bundles app,dmg
```

## 项目结构

```text
beck/
├── crates/
│   ├── beck-core/        # 平台无关内核：目录索引、Nucleo + 拼音/双拼、计算台、SQLite/FTS5、Blobs、HLC
│   ├── beck-platform/    # macOS 原生层：NSPanel、CGEventTap、AXUIElement、剪贴板、libproc、Keychain、系统指令
│   └── beck-sync/        # Git 自动变基同步与 S3 / R2 端到端加密同步（Argon2id + XChaCha20-Poly1305）
├── src-tauri/            # Tauri v2 宿主、IPC 指令、图标协议与 Ed25519 自动更新器
├── src/                  # SolidJS + TypeScript 视图壳（根列表、双栏检视、流式画布、内联设置）
├── assets/
│   ├── icon/             # 参数化 SVG 应用图标生成脚本
│   └── screenshots/      # 中英文文档截图
└── docs/                 # 架构与视觉设计规范（DESIGN.md）
```

---

## 反馈与开源协议

如果遇到 Bug 或有任何功能建议，欢迎提交 [GitHub Issue](https://github.com/abcdlsj/beck/issues)。

本项目基于 [MIT License](LICENSE) 开源。
