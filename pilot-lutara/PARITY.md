# Tauri to Lutara parity inventory

Reference UI is the v0.1.16 React source at `f255118` plus the
[production user guide](../docs/guides/how-to-use-id/README.md).
The 6B-0 evidence distinguishes a fresh Chromium capture of that frontend,
retained guide captures, and new native Lutara captures. Browser mode and
the native fixture have different data and desktop capabilities.

| Production owner | Native strategy | 6B-0 coverage and remaining work |
| --- | --- | --- |
| `KiviMenuBar`, `WindowTrafficLights`, native menu bridge | Styled `Row::menu_bar` + `Overlay` and native OS window frame | Seven groups and compact nested menu. Read-only commands, keyboard routing and Escape. Global macOS menus, traffic lights and native frame behavior remain platform gates. |
| `WorkspaceTabBar`, `useWorkspaceTabsStore` | Composed `Row::tabs` + application enum | One known synthetic ROM. Overview, Maps, Hex and Replay are tabbed. Pinning, detachable tabs, user files and multidocument restore remain open. |
| `ActivityRail`, `AppWorkspaceDrawers` | Compact buttons + responsive panel composition | Explorer, Hex, Replay and Inspector. Native rail uses labeled text. Dragging, separate Scanner/Workbench drawers and a command palette remain application work. |
| `MapTreeSidebar`, `MapExplorerFiltersPopover` | Composed explorer and keyed definition metadata | Real synthetic definitions, offsets and navigation. Search, tree expansion, filters, definition import and candidate workflows are deferred. |
| `InspectorSidebar`, `StatusBar` | Composed inspection panel + `Row::status_bar` | ROM size, computed CRC, fixture differences and disconnected read-only state. Versioning, checksum repair, live connection and undo/redo remain gated. |
| `WorkspaceViewport`, `HeatmapTable`, `Surface3DView` | Styled `DataGrid` with existing pull adapter | Read-only cell data and deltas, selectable virtualized grid. The existing flattened map-cell representation does not match the browser's full matrix editor, split modes or 3D view. |
| `HexdumpView` | Styled `HexView` | Aligned bounded hex/ASCII, address, highlights and selection. At narrow widths ASCII can fold away. Data Inspector formats, search, cross-navigation and byte editing remain open. |
| `KiviWaveform`, Telemetry modal and telemetry store | Lutara line and heatmap views | Existing deterministic replay and cell activity. No live acquisition or calibration write proposals. |
| `AppSecondaryModals`, `CommandPalette`, status banners | Native `Overlay::dialog`, dropdowns and existing status tokens | Read-only scope dialog, close/Escape, disabled unavailable commands. Production command search, workflow dialogs, notifications, loading and errors remain open where the underlying native workflow is absent. |
| File/project/definition workflows and hardware tools | Deferred domain workflows | Real production Tauri remains the operational entry point. Native makes no file import, repair, device, or flash operations available. |
| Theme store and CSS | Typed kiviTuner theme | Dark/light toggle, retained for the process. Persisted theme and matching font/label styles remain to qualify. |
| Contextual menus and tooltips | Existing Lutara components | The production view-specific actions and keyboard shortcuts require app wiring. The pilot only exposes actions it implements. |

Source paths are under [`src/components`](../src/components),
[`src/App.tsx`](../src/App.tsx), [`src/stores`](../src/stores) and
[`src/styles`](../src/styles). Component colors and optical rendering stay
behind the published Lutara facade.
