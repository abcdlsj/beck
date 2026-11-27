# beck App Icon

Parametric vector source and reproducible generator for the `beck` macOS app icon.

## Design

Built in the shared family language of `kip`, `hark`, `gaze`, `zoet`, and `quiet`:

- **Plate**: 824×824 superellipse (`n = 5`) on a 1024×1024 canvas (100 px macOS safe margin), solid obsidian `#141416`.
- **Mark**: A single horizontal command bar (`4:3`, the landscape counterpart to `quiet`'s `3:4` page) cleanly cleaved by a right-pointing prompt chevron (`>`) at the golden-ratio area split (`1 - 1/φ : 1/φ`), canted `-8°` into two interlocking machined slabs — leading trigger wedge and command body.
- **Optical variants**:
  - `appicon.svg` (`> 32 px`): warm-silver linear gradients with top-left lighting (`#FFFFFF → #EFECE5` / `#FFFFFF → #B0ABA1`) and a soft lift drop shadow.
  - `appicon-flat.svg` (`24–32 px`): flat `#FAF9F6` with a wider `58 px` prompt chevron slit for small-size legibility.
  - `appicon-small.svg` (`16 px`): upright, slightly bolder (`1.06×`) flat `#FAF9F6` bar with an `82 px` chevron slit for crisp rendering on a 16×16 pixel grid.

## Regenerating

Requires Node.js, `rsvg-convert` (`brew install librsvg`), and macOS `iconutil` (for `.icns`).

```sh
# Regenerate source SVGs and render PNG/ICNS assets into src-tauri/icons/
node assets/icon/generate.mjs

# Regenerate source SVGs only
node assets/icon/generate.mjs --svg-only
```
