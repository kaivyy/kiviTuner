# Native design system

This pilot translates [the production design](../../DESIGN.md) and
[`globals.css`](../../src/styles/globals.css) into the public dev.6
`Theme`, `Palette`, `ButtonStyle`, and `CardStyle` contracts. The values live in
[`src/theme.rs`](../src/theme.rs). Native rendering never loads CSS.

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
[`32x32.png`](../../src-tauri/icons/32x32.png) decoded to 4096 bytes of row-major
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


## Phase 6B-0B workbench

The menu palette merges the resting trigger surface into the chrome.
The 44 px activity rail uses 16 px Lutara icons with accessible names.
The Map Explorer uses 264 px at desktop widths. The 280 px Inspector is
closed by default and can open from the rail or View menu on wide layouts.
Document tabs mount as views open. The toolbar uses the same compact
button tokens and separates view modes from document tabs.

The matrix maps the original classic blue/green/red ramp onto the theme's
surface, with amber for changed cells when Compare is active. Stock is
the default. Rows are 25 px and headers 26 px. Hex uses compact 20 px rows,
with ASCII gated by available width and pitch. Highlighting marks changed
bytes when Diff is enabled. The waveform uses the theme accent, muted axes
and the theme border for rulers. Fixture bytes and measurement ranges stay
independent from the theme. Liberation Sans remains the native test font.

## Phase 6B-0C full design tokens & font stack

The pilot embeds static OFL-1.1 fonts matching kiviTuner Tauri directly in
`assets/fonts/` (`include_bytes!` + `TextEngine::load_font`, zero system
`/usr/share/fonts` dependency, runtime override via `KIVITUNER_PILOT_FONT`):
- **Google Sans** (`GoogleSans-Regular.ttf` `68,640 B`, `GoogleSans-Bold.ttf` `68,688 B`), instantiated from `@fontsource-variable/google-sans` (`wght=400/700`).
- **JetBrains Mono** (`JetBrainsMono-Regular.ttf` `106,676 B`, `JetBrainsMono-Bold.ttf` `109,396 B`), subsetted from `fonts-jetbrains-mono` `2.304+ds-5`.
- License provenance is recorded in [`assets/fonts/OFL-NOTICES.txt`](../assets/fonts/OFL-NOTICES.txt).

Measured geometry follows [VISUAL_SPEC.md](VISUAL_SPEC.md): `32px` menubar,
`38px` ROM strip, `42px` tab bar (seamless unified `k.surface` top chrome
with zero inner horizontal dividers), `40px` viewbar, `26px` status bar,
`44px` activity rail, `46px` mobile bottom nav (`<768px`), `264px` Map
Explorer, and `280px` Inspector / Map Scanner right dock. Because `lutara-ui`
`0.1.0-dev.6` clamps `Card` `border_width` to `1..=6` and falls back to
`border_subtle` when `border` is `None`, borderless helpers (`panel`,
`badge_chip`, `modal_surface`, inactive tabs, and inactive guide chapters)
explicitly pass `border: Some(fill)` matching Tauri's flat border discipline.
Only 2 horizontal hairline `Separator`s appear on desktop (below `tab_bar`
and above `status_bar`; 3 on compact) plus single vertical dividers between
rail, explorer, workspace, and right dock. Active tab pills and selected
Explorer items use `ButtonVariant::Ghost` with explicit high-contrast
foreground tokens so both Carbon Dark and Lab Light maintain WCAG AA
(`>= 4.5:1`) contrast verified in `src/tests.rs`. `assets/kivi-mark-16.rgba`
(`1024 B`) supplies the `16x16` menubar brand mark. `src/icons.rs` caches `40`
`24x24` SVG stroke icons via `OnceLock`. Primary workspace views (`2D Table`,
`Split 3D`, `Split Wave`, `Full 3D`, `Full Waveform`, `Memory Map`) share one
framed `k.surface` card (`1px k.border`, `radius: 6`) with `#0A0D12` dark /
`#F4F6F9`–`#F8FAFC` light studio canvas backdrops for 3D and waveform plots.
