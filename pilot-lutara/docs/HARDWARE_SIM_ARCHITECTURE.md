# Phase 6B-6A Hardware Abstraction & Simulator Architecture (`pilot-lutara`)

This document defines the offline hardware-readiness architecture for native `kiviTuner` (`pilot-lutara`).
Physical ECU communication, J2534/CAN/serial/Bluetooth transports, security-access (`0x27`), actuator control (`0x2F`), and live flashing remain **STRICTLY BLOCKED** behind separate physical qualification gates.

## 1. Crate Isolation Decision

Production crates `kivi-protocol` and `kivi-flashing` depend on `tokio`, `tokio-serial`, `serialport`, `async-trait`, and optional `libloading`/`libc`/`winreg`.
To preserve the lightweight zero-`tokio`/zero-hardware native offline dependency graph (`257` packages, `5` shared libraries), `pilot-lutara/src/hw_sim.rs` implements a pure safe-Rust (`#![forbid(unsafe_code)]`, zero new dependencies) simulator mirroring the exact state-machine and safety contracts of:

- `kivi-protocol::session` (`ConnectionState`, `EcuIdentity`, `SimMode`, `SimFault`)
- `kivi-flashing::flash_safety` (`FlashSafetyPolicy`, `FlashSafetyError`, `DiagFirewallPolicy`)

## 2. State Machine & Fault Injection

`ConnectionState`:
`Disconnected -> Connecting { op_id } -> Connected(EcuIdentity) | Faulted(SimFault) | Cancelled`
`Connected -> Reading { op_id, progress_pct } -> Connected | Faulted(SimFault) | Cancelled`

Supported fault injection modes for recovery testing:
- `SimFault::None` (nominal)
- `SimFault::Timeout`
- `SimFault::UnexpectedDisconnect`
- `SimFault::TransportFailure`
- `SimFault::InvalidResponse`
- `SimFault::DeviceUnavailable`

The background `std::thread` simulator worker is **lazy-spawned ONLY when the user explicitly clicks Connect Simulator**. When disconnected, zero worker threads exist and zero idle redraws or timer wakeups occur. `Drop` signals cooperative cancellation, sends `Shutdown`, and joins the thread cleanly.

## 3. Enforced Runtime Safety Gates

1. **Physical Transport Block:** `FlashSafetyPolicy::authorize_transport` unconditionally returns `Err(FlashSafetyError::PhysicalHardwareDisabled)` for `PhysicalJ2534Blocked`, `PhysicalSerialBlocked`, `PhysicalCanBlocked`, and `PhysicalBleBlocked`.
2. **Write & Flash Block:** `FlashSafetyPolicy::authorize_write` and `DocumentSession::reject_hardware_write` unconditionally return `Err(...)`, regardless of UI button state or struct flags.
3. **Diagnostic Write Firewall:** `DiagFirewallPolicy::check_uds_sid` blocks UDS mutating/security/reset SIDs (`0x11`, `0x27`, `0x2E`, `0x2F`, `0x31`, `0x34`, `0x35`, `0x36`, `0x37`, `0x3D`) even against the offline simulator terminal.
4. **Pre-Flash Dry-Run Plan Only:** `check_dry_run_plan` validates connection state, battery voltage floor (`>= 12.2 V`), document/target size match, differential sector plan (`kivi_core::sector::plan_differential_flash`), and boot-block write safety (`kivi_core::flash_target::is_block_write_safe`) without issuing any write.
5. **Redacted Flight Recorder:** `FlightRecorder` uses a bounded `512`-frame ring buffer and runs `redact_sensitive_payload` on every TX/RX frame before recording or exporting atomically to `.ASC` or `.JSONL` (stripping 17-character VINs and `key=`/`token=`/`secret=`/`pass=`/`bearer` markers).

## 4. Physical Qualification Gates (NOT Executed Locally)

| Gate | Scope | Current Status |
| --- | --- | --- |
| Phase 6B-6A | Simulated transport, state transitions (`SIM BUS`/`REPLAY`/`"Disconnect"`), faults, cancel, dry-run, firewall, redacted flight recorder (`hw_sim_tests.rs`, `interaction_tests.rs`, `actual-interaction-trace.txt` step 12) | `COMPLETE` (local offline simulator) |
| Phase 6B-6B | Real physical adapter attachment & read-only ECU communication | `BLOCKED` (requires authorized hardware, bench power, and owner approval) |
| Phase 6B-6C | Controlled ECU write/flashing & recovery verification on dedicated bench ECU | `BLOCKED` (requires Phase 6B-6B pass, seed-key/checksum sign-off, and recovery fixture) |

## Pre-`0.1.0-dev.8` Sustained Tick & Safety Check (`a782d42`)

- All hardware-mutating paths remain blocked unconditionally (`Phase 6B-6B`/`6B-6C` still `BLOCKED`).
- Software-rendered `telemetry_sim_tick` sustained bench (`n=25`): P50 `18.54 ms`, P95 `19.16 ms`, P99 `19.41 ms` (slightly above `16.67 ms` 60 FPS frame budget under software CPU rendering; tracked honestly for future frame-cost optimization).

## `0.1.0-dev.8` Preflight `20 Hz` Cadence Breakdown (`087b368`)

- `modals/telemetry_canvas.rs` caches `build_trend_history` via `OnceLock`, eliminating redundant per-frame allocations while preserving `0`-pixel visual parity.
- Separated `n=50` 3-run medians: `telemetry_sim_poll_only` = `0 us` (P50/P95/P99/max); `telemetry_sim_render_20hz` = P50 `18,229 us` / P95 `18,782 us` / P99 `18,835 us` (**`37.6%`** of the `20 Hz` / `50 ms` replay frame budget, still above a hypothetical 60 Hz `16.67 ms` software render budget).

## Final Native Update (`383fa73`, `495d415`)

- `hw_sim.rs`: fixed `UnsafeBootBlock { index: i }` overlap check (`u64` bounds vs dirty sector ranges), neutralized hardcoded date in `to_asc` to `1970-01-01 00:00:00`, switched `to_jsonl` to `serde_json::to_string` escaping, and added `recent_lines(limit)`.
- `modals/telemetry.rs`: overlays live `hw_sim` tick (`ParityState::last_sim_tick`) when connected and wires bounded 512-frame offline datalogger `Record (F9)` / `Stop Log` / `Export CSV` (`write_bytes_atomic`).
- Optional `kivi-flashing` backend integration and Phase 6B-6C simulated workflow UI live in `hw_backend.rs` and `hw_workflow.rs` (see [HARDWARE_BACKEND_ARCHITECTURE.md](HARDWARE_BACKEND_ARCHITECTURE.md)).
