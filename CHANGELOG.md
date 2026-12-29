# Changelog

All notable changes to Beck are documented in this file.

Format: a `## [<version>] - <date>` heading per release. The release workflow reads the section
matching the tag and uses it both as the GitHub Release body and as the in-app update prompt
(`latest.json` → `notes`). Keep the first ~500 characters user-facing and self-contained — that is
what the update prompt shows.

If a tag has no matching section here, the workflow falls back to GitHub's generated release
notes, so a release never ships with an empty body. Adding the section is still preferred.

How to write the next entry — copy the shape below, replace the version and date, and describe
only what users will notice (no internal refactors, no commit hashes):

    ## [0.4.8] - YYYY-MM-DD

    One sentence that stands on its own — this is what the in-app update prompt shows.

    ### Added
    - ...

    ### Fixed
    - ...

Keep that template indented by four spaces. The workflow extracts a section by literal `## ` heading
match and does not strip HTML comments, so an unindented example heading here would be published as
release notes for a future tag.

## [0.4.10] - 2026-12-07

Beck 0.4.10 refreshes the app icon to the unified family design; nothing else changes.

### Changed
- App icon updated to the unified family design.
## [0.4.8] - 2026-12-04

Beck can now kill a running process straight from the palette, and can start itself at login.

### Added
- **Kill Process** — type a process name, pick the live match from the list, and confirm to terminate it. The picker refreshes from the running system, so what you see is what gets killed.
- **Launch at Login** — new toggle in Settings that registers Beck as a login item via `SMAppService`, so the palette is there right after you log in.

## [0.4.9] - 2026-12-04

The palette now opens while you are in a fullscreen app — full-screen Chrome, a full-screen video, or a modal sheet no longer swallow ⌘K.

### Fixed
- **Palette in fullscreen** — Beck's window is now a true non-activating panel, so it appears over the current Space instead of pulling you out of a fullscreen app, and it no longer steals frontmost focus from the app you were in.
- Typing works immediately on open, and the standard editing shortcuts (⌘A / ⌘C / ⌘V / ⌘X / ⌘Z) plus input methods keep working while Beck is not the active app.

## [0.4.11] - 2026-12-09

Beck 0.4.11 refines the palette's visual polish with tighter typography, translucent borders, rim highlights, and crisp SVG icons, and fixes opening the palette reliably across desktop Spaces.

### Changed
- **Visual polish** — refined typography, translucent borders, top rim highlights, concentric radii, and smoother press motion across the palette and settings.
- **Crisp SVG icons** — replaced remaining Unicode glyphs in the update pill and streaming jump button with vector SVG icons.

### Fixed
- **Active Space rebinding** — Beck now rebinds its panel Space membership when summoned on a different desktop Space, so ⌘K consistently opens on the Space you are looking at.
- **macOS install script** — updated `install-macos.sh` to locate the app bundle under the workspace `target/release` path.

## [0.4.12] - 2026-12-10

Beck 0.4.12 fixes summoning the palette over fullscreen macOS apps like Chrome, so pressing ⌘K reliably opens Beck right over your current fullscreen Space without pulling you back to the desktop.

### Fixed
- **Fullscreen palette summon** — pressing ⌘K while inside a native fullscreen app (such as fullscreen Chrome) now consistently displays the palette above the active fullscreen Space instead of failing to appear or switching Spaces.
- **Focus and Space stability** — opening and dismissing Beck over fullscreen apps and across desktop Spaces no longer steals app focus or leaves the palette stranded on another Space.

## [0.4.13] - 2026-12-14

Beck 0.4.13 fixes CJK text sizing inside AI response inline code, aligns quick-slot shortcut badges with system keycap symbols, and falls back gracefully to default settings when `config.toml` has syntax errors.

### Fixed
- **Inline code CJK sizing:** AI response inline code now uses a `size-adjust` monospace alias at `1em` so CJK characters stay full-sized with surrounding prose while Latin monospace stays visually balanced.
- **Shortcut keycap alignment:** slot badges (`⇥ N`) and keycap tokens now consistently use the system sans-serif stack (`SF Pro Text` / `-apple-system`) to avoid monospace symbol fallback misalignment.
- **Resilient config reload:** malformed `config.toml` files now fall back cleanly to defaults and emit a reload error instead of breaking startup or settings reloads.

## [0.4.14] - 2026-12-18

Beck 0.4.14 adds the Beck 2026 Wrapped telemetry poster with PNG export and hardens macOS panel Space recovery so summoning Beck after long uptime or sleep/wake always lands on your active Space.

### Added
- **Beck 2026 Wrapped:** obsidian-satin bento telemetry poster covering shortcuts, summon flow, keystroke cadence, late-night & peak day stats, and one-click PNG export.

### Fixed
- **Stale Space panel recovery:** self-heals SkyLight stale-Space bindings when presenting the palette after sleep/wake or Space churn so the panel never gets stranded off-Space.


## [0.4.15] - 2026-12-26

Beck 0.4.15 keeps the highlight on the same item when the list reorders, and stops the update pill from being pulled back to 0% after an update starts.

### Fixed
- **Selection after list refresh:** pinning an item with `⌘P` in the clipboard view (or a new copy arriving) no longer leaves the highlight on the old row; the selection follows the item, falling back to the row only when the item is gone (for example a process that exited).
- **Update progress:** the download command's reply arriving late no longer resets the progress bar to 0%.

## [0.4.16] - 2026-12-29

### Added
- **Optional ID Account & Encrypted Sync (`beck/default`):** added reusable `crates/id-client`, `beck://` custom URL scheme callback handling (`Info.plist`, Windows `HKCU` registration, startup & `RunEvent::Opened`), LWW end-to-end encrypted sync for portable `config.toml` sections (`general`, `clipboard`, `ai`, `quicklinks`) and custom workspace files under `snippets/`, `prompts/`, and `scripts/` (explicitly excluding `local.toml`, `state.db`, `blobs/`, and caches), plus a pure-local default monochrome Account UI triggered via the Settings footer (`Connect server…`).
