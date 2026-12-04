# Seed-Key End-to-End Call Graph & Trust Boundary Map

**Target Repository:** `kiviTuner` (`HEAD: 3ed1c8dc75b0f6a34435d1c91f1a6d9291b3bf31`)  
**Scope:** Exact runtime paths across React UI -> TypeScript Bridge -> Tauri IPC -> Rust Application Commands -> `kivi-flashing` Registry/Session/VM -> Device Transport (`is_mock()` vs Production Hardware Drivers).

---

## 1. Architectural Control Flows

```mermaid
flowchart TD
    subgraph UI["Frontend React UI (src/)"]
        ET["EcuToolsTab.tsx<br/>(Seed/Key Calculator UI)"]
        FP["FlashPanel.tsx & FlashReadWriteTab.tsx<br/>(Protocol select: hardcoded uds_standard / keihin / shindengen / ram_kernel)"]
        FSC["FlashSafetyFlightCard.tsx<br/>(Bench / Expert Write Unlock toggle + Matrix)"]
    end

    subgraph TS["TypeScript Bridges (src/lib/)"]
        ETB["ecuToolsBridge.ts<br/>bridgeListSeedKeyAlgorithms()<br/>bridgeComputeOemSeedKey(algo, seed, idx, extra)"]
        FB["flashBridge.ts<br/>configureFlashSession() / flashEcu() / dumpEcu()"]
        FDB["flashDiagBridge.ts<br/>bridgeSetExperimentalWriteUnlock(enabled)"]
    end

    subgraph IPC["Tauri IPC Commands (src-tauri/src/)"]
        CMD_LIST["commands/ecu_tools.rs<br/>list_seed_key_algorithms_cmd()"]
        CMD_COMP["commands/ecu_tools.rs<br/>compute_oem_seed_key_cmd(..., extra_hex)"]
        CMD_CFG["flash_commands/mod.rs -> attach.rs<br/>configure_flash_session()"]
        CMD_UNLOCK["flash_commands/mod.rs -> ops.rs<br/>set_experimental_write_unlock()"]
        CMD_FLASH["flash_commands/ops.rs & flash_stream.rs<br/>flash_ecu() / flash_ecu_workspace_stream()"]
        CMD_DUMP["flash_commands/ops.rs<br/>dump_ecu()"]
    end

    subgraph GATE["Fail-Closed Security & Safety Gates"]
        G_CFG{"attach.rs:171<br/>UdsStandard & !is_mock()<br/>& algo present?"}
        G_EXP{"ops.rs:251<br/>!is_mock() -> allow_experimental_write?"}
        G_SEL{"ops.rs:257<br/>!is_mock() -> selected_seed_key_algo == Some(a)<br/>&& is_seed_key_verified_for_live(a)?"}
    end

    subgraph RUST["Authoritative Domain Engines (crates/kivi-flashing/src/)"]
        REG["seed_key_registry.rs<br/>compute_oem_seed_key(id, seed, param, extra_hex, extra_bytes)<br/>12 engines: 12/12 verified_for_live_hardware = false"]
        UDS_S["hardware_kernel_session.rs<br/>UdsHardwareKernelSession<br/>(defaults seed_key_algo_id='bosch_me7', security_level=0x01)"]
        HK_S["specialized_kernel_sessions.rs<br/>HondaKLineKernelSession (Shindengen)<br/>calls ShindengenSeedKeyEngine::compute_write_key"]
        RAM_S["specialized_kernel_sessions.rs<br/>RamKernelHardwareSession"]
    end

    subgraph TRANSPORTS["Device Trait Implementations"]
        MOCK["MockDevice / VirtualUdsEcuDevice<br/>(tests & unit doubles ONLY: is_mock() == true)"]
        REAL["Production Drivers (OpenPort2 / J2534 / SocketCAN / DoIP / RawKLine / SerialElm / WifiElm)<br/>ALL report is_mock() == false"]
    end

    ET --> ETB
    ETB --> CMD_LIST
    ETB --> CMD_COMP
    CMD_LIST --> REG
    CMD_COMP -->|"FAIL-CLOSED GAP: passes extra_bytes = None"| REG

    FSC --> FDB --> CMD_UNLOCK -->|"sets AtomicBool allow_experimental_write"| G_EXP
    FP --> FB
    FB -->|"hardcodes { kind: 'uds_standard' } with no algo/level picker"| CMD_CFG
    CMD_CFG --> G_CFG
    G_CFG -->|"rejects unverified algo on real device"| CMD_CFG
    G_CFG -->|"mock device or None"| UDS_S
    CMD_CFG -->|"HondaShindengenKLine: NO upfront registry check!"| HK_S
    CMD_CFG --> RAM_S

    FP --> FB --> CMD_FLASH --> G_EXP
    G_EXP -->|"false on default state"| BLOCK1["BLOCKED: Requires Bench/Expert Write Unlock"]
    G_EXP -->|"true (user opt-in)"| G_SEL
    G_SEL -->|"None OR is_seed_key_verified_for_live == false"| BLOCK2["BLOCKED: Missing/Unverified Seed-Key (0/12 verified)"]
    G_SEL -->|"ONLY on is_mock() OR future verified algo"| UDS_S
    UDS_S -->|"start(Write) -> UDS 0x27 -> compute_oem_seed_key"| REG
    HK_S -->|"start(Write) -> ShindengenSeedKeyEngine::compute_write_key"| REAL

    UDS_S --> MOCK
    UDS_S --> REAL
    FP --> FB --> CMD_DUMP -->|"bypass Seed-Key for Read (0x23/K-Line)"| UDS_S
```

---

## 2. Detailed Call-Path Traces

### Path A: Read-Only Offline Calculator (`EcuToolsTab` -> `compute_oem_seed_key`)
1. `EcuToolsTab.tsx:116` calls `bridgeListSeedKeyAlgorithms()` -> IPC `list_seed_key_algorithms_cmd` (`ecu_tools.rs:473`) -> `seed_key_registry::list_seed_key_algorithms()`.
2. Renders all `12` algorithms with `[Bench/Simulated Only - Blocked on Live ECU]` badge whenever `verified_for_live_hardware === false` (`EcuToolsTab.tsx:530-532`).
3. User clicks **Compute Key** -> `handleSolveSeedKey` (`EcuToolsTab.tsx:216-224`) parses `algoIndex` via `Number.parseInt(algoIndex, 10) || 0` *(invalid text coerces silently to `0`)* and calls `bridgeComputeOemSeedKey(selectedAlgo, seedHex, idx, extraHex)`.
4. `compute_oem_seed_key_cmd` (`ecu_tools.rs:478-491`) invokes `compute_oem_seed_key(&algorithm_id, &seed_hex, algo_param, extra_hex.as_deref(), None)`.
   - **Critical Defect (`P1`):** `extra_bytes` is hardcoded to `None`, and the command does **not** take `State<'_, AppState>` to read the active loaded ROM bytes from `AppState.memory`. Consequently, **`honda_shindengen_rom` and `honda_shindengen_recovery` fail 100% of UI calls** with `"requires loaded ROM bytes"`.

### Path B: Session Configuration (`FlashPanel` -> `configure_flash_session`)
1. `FlashReadWriteTab.tsx:357-367` lets the user select only `uds_standard`, `honda_keihin_k_line`, `honda_shindengen_k_line`, or `ram_kernel`.
2. `FlashPanel.tsx:373-381` builds `SessionProtocolChoice`:
   - `uds_standard` is emitted as `{ kind: 'uds_standard' }` (omitting `tx_can_id`, `seed_key_algo_id`, `seed_key_param`, and `security_level`).
   - `ram_kernel` reads active ROM bytes only inside UI check? No, `FlashPanel.tsx:378-379` sets `ram_load_address: 0xffff8000` with `kernel_payload: []`.
3. `configure_flash_session_inner` (`attach.rs:152-235`):
   - **Branch `UdsStandard`** (`attach.rs:158-179`): If `seed_key_algo_id` is `Some(algo)` and `!bench.device.is_mock()` and `!is_seed_key_verified_for_live(&algo)`, immediately returns `Err`. Otherwise defaults inside `UdsHardwareKernelSession::new` to `seed_key_algo_id = "bosch_me7"`, `seed_key_param = 0`, `security_level = 0x01`, while leaving `guard.selected_seed_key_algo = None` (or `Some(algo)` if provided by IPC caller).
   - **Branch `HondaShindengenKLine`** (`attach.rs:189-197`): Creates `HondaKLineKernelSession::new(..., HondaEcuVendor::Shindengen, ...)` with **no upfront `is_seed_key_verified_for_live` check** at session-configure time and leaves `selected_seed_key_algo = None`. Live writes are later blocked by `ops.rs:257`, but UX surfaces failure only at flash time rather than configuration time.

### Path C: Live Flashing & Read Path (`ops.rs` / `flash_stream.rs` / `kivi-flashing`)
1. **Read Path (`dump_ecu_inner` / `dump_ecu_uds23_inner`):**
   - `UdsHardwareKernelSession::start(KernelOperation::Read)` (`hardware_kernel_session.rs:241-265`) runs `0x10 0x01`/`0x03` session control and skips `0x27` SecurityAccess.
   - **Notable Edge Case:** `RamKernelHardwareSession::start` (`specialized_kernel_sessions.rs:425-445`) uploads `kernel_payload` via `0x34/0x36/0x37` whenever `kernel_payload` is non-empty, regardless of `KernelOperation::Read` vs `Write` (safe by default in `FlashPanel.tsx` since UI passes `kernel_payload: []`, yet lacks `KernelOperation::Write` guard if called with payload on Read).
2. **Live Write Path (`flash_ecu_inner`, `ops.rs:277` & `flash_ecu_workspace_stream`, `flash_stream.rs:64`):**
   - Both invoke `validate_flash_preconditions` (`ops.rs:235-275`).
   - Wait-before-I/O ordering on **`!is_mock` (`real hardware`)**:
     1. Rejects non-writable transports (`Serial`, `ElmWifi`) unconditionally (`ops.rs:242-249`).
     2. Requires `state.is_experimental_write_unlocked()` (`allow_experimental_write == true`, set only by `set_experimental_write_unlock` from `FlashSafetyFlightCard.tsx`) (`ops.rs:251-256`).
     3. Requires `s.selected_seed_key_algo` to be `Some(algo)` **AND** `is_seed_key_verified_for_live(algo) == true` (`ops.rs:257-266`).
     4. Checks ECU voltage (`12_000..=15_000` mV), safety context (`expected_rom_size`, `is_known_ecu`, `has_stock_backup`, `stock_written_first`), non-blank image, and checksum policy (`verify_and_prepare_checksums`).
   - Only then enters `session.start(KernelOperation::Write)`:
     - `UdsHardwareKernelSession::start(Write)` (`hardware_kernel_session.rs:245-263`) sends `0x10 0x02`, sends `0x27 security_level`, receives seed, calls `compute_oem_seed_key(&self.seed_key_algo_id, &seed_hex, self.seed_key_param, None, None)`, and sends `0x27 (security_level + 1) + key`.
     - **Defense-in-Depth Gap at Crate Layer (`P2`):** `UdsHardwareKernelSession` and `HondaKLineKernelSession` (`specialized_kernel_sessions.rs:170`) invoke `compute_oem_seed_key` / `ShindengenSeedKeyEngine::compute_write_key` **without** themselves enforcing `!self.device.is_mock() => is_seed_key_verified_for_live(...)`. Security currently relies strictly on `src-tauri/src/flash_commands/{attach.rs,ops.rs}` rejecting unverified live sessions before `start()` is ever reached.

---

## 3. Transport `is_mock()` & Bypass Audit

Verified across all `Device` implementations in `crates/kivi-flashing/src/` and `src-tauri/src/flash_commands/`:

| Device / Session Double | Source Location | `is_mock()` Return Value | Reachable from Tauri IPC? | Write Precondition Effect |
|---|---|---|---|---|
| `MockDevice` | `crates/kivi-flashing/src/device.rs` | `true` | **No** (no command constructs it) | Allowed in Rust tests only |
| `VirtualUdsEcuDevice` | `src-tauri/tests/e2e_ecu_flash_lifecycle_test.rs:309` | `true` | **No** (test binary only) | Allowed in E2E test only (`bosch_me7`) |
| `attach_custom_transport` / `attach_shared_transport` | `src-tauri/src/flash_commands/attach.rs:78,108` | Preserves injected `Device::is_mock()` | **No** (`pub fn`, NOT `#[tauri::command]`) | Unit/integration test injection seam |
| `LiveOpenPort2Device` | `crates/kivi-flashing/src/openport2_serial.rs` | `false` (`default` trait impl) | Yes (`attach_openport2_transport`) | Enforces full live gates (`0/12` pass today) |
| `J2534Device` / `Bridge` | `crates/kivi-flashing/src/j2534_{device,bridge}.rs` | `false` | Yes (`attach_j2534_transport`) | Enforces full live gates (`0/12` pass today) |
| `SocketCanDevice` | `crates/kivi-flashing/src/socketcan_device.rs` | `false` | Yes (`attach_socketcan_transport`) | Enforces full live gates (`0/12` pass today) |
| `DoIpDevice` | `crates/kivi-flashing/src/doip_device.rs` | `false` | Yes (`attach_doip_transport`) | Enforces full live gates (`0/12` pass today) |
| `RawKLineDevice` | `crates/kivi-flashing/src/kline_serial_device.rs` | `false` | Yes (`attach_kline_serial_transport`) | Enforces full live gates (`0/12` pass today) |
| `SerialElmDevice` / `WifiElmDevice` | `crates/kivi-flashing/src/serial_elm_device.rs` | `false` | Yes (`attach_serial*`, `attach_elm_wifi*`) | **Permanently write-blocked** (`ops.rs:242-249`) |

**Result:** **Zero runtime bypasses** exist from the desktop frontend or Tauri IPC commands into live ECU Seed-Key execution or flashing (`Ostrich 2.0` uses an isolated serial emulator command module verified in `ostrich_safety_boundary_test.rs` never to touch `FlashEngineState`).

---

## 4. Dormant / Unexposed / Dead Seed-Key Paths

1. `crates/kivi-flashing/src/uds.rs::UdsFlashingSession` — complete UDS state machine embedding hardcoded `SeedKeyAlgorithm::default()`; unused by `src-tauri/src/flash_commands/`.
2. `crates/kivi-flashing/src/bytecode_security_vm.rs::VagSa2BytecodeVm` — divergent duplicate of `sa2_seed_key.rs::Sa2SeedKey`; unreferenced by production `seed_key_registry.rs`.
3. `crates/kivi-flashing/src/bytecode_security_vm.rs::GmSeedKeyBytecodeVm` — standalone strict GM CAN bytecode VM; unreferenced by `gm_seed_key_tables::gm_can_key` (which runs permissive `run_can_key_program`).
4. `crates/kivi-flashing/src/specialized_flasher.rs::Trionic8SecurityAccess` — duplicate missing level `0x01` compared to `legacy_misc::SaabTrionicSecurityAndChecksum::calculate_trionic8_access_key`.
5. `crates/kivi-flashing/src/specialized_flasher.rs::KawasakiKdsProtocol::calculate_kds_key` — synthetic/simulated routine; unregistered, unexposed.
6. `crates/kivi-flashing/src/nissan_hitachi.rs::NissanHitachiSeedKey::compute_key2` & `crates/kivi-flashing/src/bench_protocol.rs::UniversalSecurityAccess` — standalone unregistered solvers; zero IPC/UI exposure.
7. `crates/kivi-flashing/src/uds.rs::SecurityLockoutWatchdog` — tracks 3 failed `0x27` attempts / `600_000` ms lockout timer in unit tests (`protocol_uds_canfd_test.rs`), but is **not instantiated or enforced** inside `UdsHardwareKernelSession` or `FlashEngineState`.
