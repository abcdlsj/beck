# Beck App Icon

Parametric vector source and reproducible generator for the `Beck` macOS app icon.

## Design

Fuses the machined architectural slab language of `kip`, `hark`, `gaze`, `zoet`, and `quiet` with Beck's beckoning flick + fingertip dot motif on a radiant Raycast-inspired coral plate:

- **Plate**: 824×824 superellipse (`n = 5`) on a 1024×1024 canvas (100 px macOS safe margin), radiant **Brighter Coral-Crimson** radial gradient (`#FF786E → #FA4A52 → #D62439`) with a crisp top-light inner rim highlight.
- **Mark**: Two interlocking precision-milled blades cleaved by a crisp diagonal negative-space crease (`42 px`) forming a poised beckon flick (`一撇 ⌄ 上挑`), crowned by a luminous circular fingertip dot aligned along the soaring blade's centerline — embodying *at one's beck and call* with industrial-design precision.
- **Optical variants**:
  - `appicon.svg` (`> 32 px`): top-left lit porcelain-white linear gradients (`#FFFFFF → #EDD8D9` trailing heel blade, `#FFFFFF → #FFF8F8` soaring flick blade and fingertip dot) with circular corner fillets (`24 / 20 / 28 px`) and a soft crimson lift drop shadow.
  - `appicon-flat.svg` (`24–32 px`): pure white `#FFFFFF` on solid `#F44650` with a wider `54 px` crease for crisp small-size legibility.
  - `appicon-small.svg` (`16 px`): pure white `#FFFFFF` on `#F44650` with a `70 px` crease and extra tangent spacing before the fingertip dot so every piece remains distinct on a 16×16 pixel grid.

## Regenerating

Requires Node.js, `rsvg-convert` (`brew install librsvg`), and macOS `iconutil` (for `.icns`).

```sh
# Regenerate source SVGs and render PNG/ICNS assets into src-tauri/icons/
node assets/icon/generate.mjs

# Regenerate source SVGs only
node assets/icon/generate.mjs --svg-only
```
