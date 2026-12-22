# Native design system

This pilot translates [the production design](../DESIGN.md) and
[`globals.css`](../src/styles/globals.css) into the public dev.6
`Theme`, `Palette`, `ButtonStyle`, and `CardStyle` contracts. The values live in
[`src/theme.rs`](src/theme.rs). Native rendering never loads CSS.

| Role | Carbon Dark | Lab Light |
| --- | --- | --- |
| Workspace | `#0A0D12` | `#F4F6F9` |
| Chrome and panels | `#11161F` | `#FFFFFF` |
| Elevated, secondary and hover surface | `#181F2B` | `#E9EEF5` |
| Ink / muted | `#F1F5F9` / `#94A3B8` | `#0F172A` / `#475569` |
| Accent and focus / accent ink | `#38BDF8` / `#06131F` | `#0369A1` / `#FFFFFF` |
| Border / subtle | `#243044` / `#1B2433` | `#CBD5E1` / `#E2E8F0` |
| Success / warning / danger | `#4ADE80` / `#FBBF24` / `#F87171` | `#166534` / `#92400E` / `#B91C1C` |

The production stylesheet also defines separate secondary ink, strong
borders, and shadow stacks. The native theme resolves secondary text and
borders through Lutara's existing palette roles. It uses flat chrome and
standard overlay elevation. Both themes use a 32 px menubar, 32 px ROM
document strip, 36 px workspace tabs, 26 px status bar and the production 44/264/280 px activity rail,
Map Explorer and Inspector widths. The Inspector folds away below 1180 px
and the Explorer below 900 px. The seven menus collapse into one below
860 px. The ROM views remain available through the menus at 640 × 480.
The native path keeps compact density throughout. Production Simple/Adv
changes Explorer filtering and stays outside this iteration.

Body, small, subheading and heading tokens are 12, 11, 14 and 21 logical
pixels. Native tests use the existing local Liberation Sans configuration.
Production uses OFL Google Sans Variable WOFF2 and a system monospace stack.
The pilot does not add a WOFF2 decoder or bundle a font. Chrome icons are
limited to the existing project mark and text affordances with semantic
labels. `assets/kivi-mark.rgba` is the application-owned
[`32x32.png`](../src-tauri/icons/32x32.png) decoded to 4096 bytes of row-major
RGBA without resizing. It shares the parent project's asset provenance and
is retained as one immutable `RgbaImage` per application instance.

Chrome has square edges. Local buttons and cards have a 6 px radius, and
overlays use 8 px. DataGrid rows and headers are 22/26 px, HexView rows are
20 px. Selection and focus use Lutara's normal event and paint paths. The
production CSS specifies 140–150 ms state transitions. The native shell
uses static hover and focus feedback and avoids decorative motion.

At the token level, relative-luminance contrast for ink/panel,
muted/panel and accent/accent ink is **16.55:1, 7.07:1, 8.75:1** in
Carbon Dark and **17.85:1, 7.58:1, 5.93:1** in Lab Light. These values
cover the listed token pairs. They do not qualify every rendered state
or assistive-technology transport.
