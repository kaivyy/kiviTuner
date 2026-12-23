# kiviTuner Phase 6B-0C Visual & Geometry Specification

Derived from live Chromium headless measurements of `/root/kiviTuner/dist` (`v0.1.16`) paired with `/root/kiviTuner/DESIGN.md` and `src/styles/globals.css`. Full raw DOM output resides in `docs/migration/phase-6b-0c-evidence/react-geometry.json`.

## 1. Visual Dials & Identity

- **Dial:** `ENERGY 1 / RHYTHM 2 / MOTION 1` (calm technical calibration instrument, structured information density, instant crisp state feedback without bounce or decorative glow).
- **Core Palette:** Neutral slate surfaces + 1 functional accent (`#38BDF8` dark / `#0369A1` light) + 3 semantic status colors (`ok`, `warn`, `danger`).

## 2. Color Tokens (Carbon Dark & Lab Light)

| Token | Carbon Dark | Lab Light | Contrast vs Surface (WCAG) |
|---|---|---|---|
| `bg` (Workspace) | `#0A0D12` | `#F4F6F9` | n/a (base ground) |
| `surface` (Chrome/Panels) | `#11161F` | `#FFFFFF` | n/a (card ground) |
| `elevated` (Hover/Recessed) | `#181F2B` | `#E9EEF5` | n/a (control ground) |
| `border_subtle` | `#1B2433` | `#E2E8F0` | hairline separator |
| `border` | `#243044` | `#CBD5E1` | structural edge |
| `border_strong` | `#334155` | `#64748B` | emphasized edge |
| `ink` (Primary text) | `#F1F5F9` | `#0F172A` | `16.55:1` / `17.85:1` |
| `secondary` (Control labels) | `#B6C2D4` | `#334155` | `10.12:1` / `10.35:1` |
| `muted` (Captions/Meta) | `#94A3B8` | `#475569` | `7.07:1` / `7.58:1` |
| `accent` / `accent_fg` | `#38BDF8` / `#06131F` | `#0369A1` / `#FFFFFF` | `8.75:1` / `5.93:1` |
| `ok` | `#4ADE80` | `#166534` | `>= 6.47:1` |
| `warn` | `#FBBF24` | `#92400E` | `>= 6.47:1` |
| `danger` | `#F87171` | `#B91C1C` | `>= 6.47:1` |

*Exact token ratios are additionally enforced programmatically inside `pilot-lutara/src/tests.rs`.*

## 3. Heatmap Color Ramps (`src/lib/colorRamp.ts`)

| Palette | RGB Stops | Foreground Luminance Rule |
|---|---|---|
| `Classic` | `0.0`: `#1E40AF` · `0.5`: `#16A34A` · `1.0`: `#DC2626` | `0.299R + 0.587G + 0.114B > 135` -> `#090D16` else `#F8FAFC` |
| `Thermal` | `0.0`: `#020617` · `0.33`: `#06B6D4` · `0.67`: `#EAB308` · `1.0`: `#EF4444` | same |
| `Spectrum` | `0.0`: `#7C3AED` · `0.33`: `#2563EB` · `0.67`: `#10B981` · `1.0`: `#F59E0B` | same |
| `Monochrome` | `0.0`: `#0F172A` · `1.0`: `#F8FAFC` | same |

Changed cells under `Compare` mode blend `surface` with `warn` or apply crisp amber cell border/tint while preserving legible foreground contrast.

## 4. Measured Chrome & Layout Geometry (Logical Pixels @ `1.0x` DPR)

| Region | React Measured (`1440x900`) | Lutara Target Constant | Alignment & Notes |
|---|---|---|---|
| Top Menu Bar | `h=32`, `px=12`, `gap=8` | `MENU_HEIGHT = 32`, `CHROME_INSET = 12` | Left brand lockup + 7 flat menus (`11px`, `px=6, py=2`); right recessed pills (`h=22`). |
| ROM Document Strip | `h=38`, `px=8`, `gap=4` | `ROM_STRIP_HEIGHT = 38`, `TAB_INSET = 8` | `"ROMS"` `10px` muted + `h=24` chip (`2px` accent bottom line) + `+ Open ROM`. |
| Workspace Tab Bar | `h=44`, `px=8`, `gap=4` | `TAB_BAR_HEIGHT = 40`, `TAB_INSET = 8` | `h=28` content-sized tabs, `2px` accent bottom indicator, inline Pin/Close, right `Split` + `Ctrl+K`. |
| Activity Rail | `w=44`, `py=6`, btns `36x36` | `RAIL_WIDTH = 44` | Visible `>=768px`; replaced by `44px` `MobileBottomNav` below `768px`. |
| Map Explorer Drawer | `w=264`, titlebar `h=36` | `EXPLORER_WIDTH = 264`, `PANEL_TITLE_HEIGHT = 34` | Visible `>=900px` when open; search `h=28`, filter row `h=24`. |
| Inspector / Scanner Dock | `w=280`, titlebar `h=36` | `INSPECTOR_WIDTH = 280`, `PANEL_TITLE_HEIGHT = 34` | Mutually exclusive right dock; auto-open `>=1400px`, toggleable `>=1120px`. |
| Workspace Viewbar | `h=44`, `px=12`, `py=4` | `VIEWBAR_HEIGHT = 40` | Recessed segmented mode pills (`h=28`), active solid `accent` pill; right `Pop Out` + `Toolkit`. |
| Matrix DataGrid | `row=28`, `hdr=28`, cell `>=56` | `row=25`, `hdr=28`, cell `54..72` | Compact calibrated density; real X/Y breakpoints, never stretched arbitrarily. |
| HexView | `row=20`, compact mono | `row=20`, compact | Adaptive ASCII (`width >= 620` at 16 B/row); multi-type Data Inspector footer. |
| Status Bar | `h=26`, `px=12`, `fs=11` | `STATUS_HEIGHT = 26`, `CHROME_INSET = 12` | Left Ready/Map/ECU/ROM; right Undo/Redo/Mode/Diffs/Pitch/Read-only. |
| Dividers | `1px` subtle / `6px` resize hit | `WORKBENCH_GAP = 1` | Flat chrome (`elevation=0`), no thick card borders. |

## 5. Responsive Breakpoints

| Viewport Width | Behavior |
|---|---|
| `< 768px` (e.g. `640x480`) | Single `"Menu"` trigger replaces 7-menu bar; `ActivityRail` hidden, `MobileBottomNav` (`44px`) shown at bottom; Explorer & Inspector closed. |
| `768px .. 899px` | Full `ActivityRail` + 7 flat menus; Explorer & Inspector folded. |
| `900px .. 1119px` | Map Explorer (`264px`) available; Inspector folded; status pills compact. |
| `1120px .. 1399px` | Map Explorer + toggleable Right Dock (`Inspector` or `Scanner`); CRC/Deltas/ROM pills visible (`>=1080px`). |
| `>= 1400px` (e.g. `1440x900`, `1920x1080`) | Inspector defaults open alongside Map Explorer; full status pill bar visible. |

## 6. Typography & Radii

- **Sans Family:** `Liberation Sans` (`400` Regular, `700` Bold) — native TTF substitute for `Google Sans Variable` (WOFF2).
- **Mono Family:** `Liberation Mono` (`400` Regular, `700` Bold) — native TTF substitute for `JetBrains Mono` / `Fira Code`.
- **Scale (logical px):** `9` micro badge, `10` metadata/axis/ROM chip, `11` chrome/menu/controls/tables/hex inspector, `12` body/inspector values, `14` section/modal titles, `22` scalar readout.
- **Corner Radii:** `0` outer chrome bars/panels/rail, `4` chips/inputs/menu items, `5`–`6` buttons/tabs/cards/tables, `8`–`10` floating modal windows.

## 7. Known Renderer / Chrome Differences

1. **Frameless window chrome:** Tauri uses `decorations: false, transparent: true`; uncomposited Xvfb produces black windows under WebKitGTK. Lutara `dev.6` uses standard OS window decorations in live X11 windows to guarantee visible frames without compositor hacks.
2. **Font rasterization:** `Google Sans Variable` WOFF2 is not decoded by Lutara `dev.6` (`TextEngine::load_font` takes TTF/OTF). Native pilot uses crisp system `Liberation Sans` + `Liberation Mono`.
3. **HexView byte-grid font:** In published `0.1.0-dev.6`, `HexView` paints its internal grid with the engine's default family (`Liberation Sans`), while pilot toolbars/data inspector/ROM readouts explicitly use `Liberation Mono`. Generic `HexStyle::font_family` is prepared on isolated Lutara branch `feat/phase6b0c-ui-ergonomics`.
4. **Menubar chevrons:** Published `dev.6` `Overlay` paints a dropdown chevron on trigger buttons. The pilot uses clean flat `Button` triggers opening `Stack`-anchored flyout panels so top-level menus match React `v0.1.16` identically.
