# beck App Icon

Parametric vector source and reproducible generator for the `beck` macOS app icon.

## Design

Built in the shared family language of `kip`, `hark`, `gaze`, `zoet`, and `quiet`, lifted to a brighter anodized slate tone:

- **Plate**: 824×824 superellipse (`n = 5`) on a 1024×1024 canvas (100 px macOS safe margin), anodized **Horizon Slate** radial gradient (`#566E8C → #3E526A → #2D3D52`) with a subtle inner top-light rim highlight.
- **Mark**: A single ultra-slender calligraphic beckoning arc (`一撇 ⌄ 上挑`) sweeping smoothly into a suspended fingertip dot along its upward tangent — embodying *at one's beck and call* with restrained Quiet Precision.
- **Optical variants**:
  - `appicon.svg` (`> 32 px`): luminous porcelain-silver linear gradients (`#FFFFFF → #E8EDF4` arc, `#FFFFFF → #FAFBFD` fingertip dot) with subtle calligraphic taper (`22–38–26 px`) and a soft lift drop shadow.
  - `appicon-flat.svg` (`24–32 px`): flat `#FAF9F6` glyph on solid `#3E526A` with `1.5×` optical stroke weight for crisp small-size legibility.
  - `appicon-small.svg` (`16 px`): flat `#FAF9F6` glyph on `#3E526A` with `1.92×` optical stroke weight and an extra tangent air gap before the fingertip dot so the curve and dot stay cleanly separated on a 16×16 pixel grid.

## Regenerating

Requires Node.js, `rsvg-convert` (`brew install librsvg`), and macOS `iconutil` (for `.icns`).

```sh
# Regenerate source SVGs and render PNG/ICNS assets into src-tauri/icons/
node assets/icon/generate.mjs

# Regenerate source SVGs only
node assets/icon/generate.mjs --svg-only
```
