//! Telemetry session manager coordinating hardware ECU drivers and streaming for Tauri.
//!
//! Enumerates real serial ports for OBD-II (`obd2:<port>`), INI serial/Speeduino
//! (`ini_serial:<port>`), and ADX serial (`adx_serial:<port>`) drivers.
//! Uses non-blocking synchronous state swaps so `get_status()`, `subscribe()`,
//! and `disconnect()` never stall behind an in-flight `driver.connect().await`.

use crate::adx_driver::AdxDriver;
use kivi_flashing::passthru_discovery::list_serial_ports;
use kivi_protocol::driver::{DriverDescriptor, EcuDriver, TelemetrySource};
use kivi_protocol::model::{ConnectionState, EcuIdentity, TelemetryFrame};
use kivi_protocol::obd::driver::{Obd2Driver, Obd2DriverConfig};
use kivi_protocol::obd::framing::{ProtocolSelection, SerialBaudRate};
use kivi_protocol::obd::serial::SerialObdTransport;
use kivi_protocol::obd::wifi::{WifiObdTransport, DEFAULT_WIFI_OBD_ENDPOINT};
use kivi_protocol::simulator::{SimMode, VirtualEcuSimulator};
use kivi_protocol::IniSerialDriver;
use kivi_telemetry::adx::AdxDocument;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter};
use tokio::sync::{broadcast, Mutex};

#[derive(Default)]
struct TelemetrySessionState {
    active_driver: Option<Arc<dyn EcuDriver>>,
    telemetry_rx: Option<broadcast::Receiver<TelemetryFrame>>,
    connecting: bool,
    connecting_is_simulated: bool,
    active_adx: Option<AdxDocument>,
}

/// Manages live ECU protocol session and cached latest telemetry frame.
pub struct TelemetryManager {
    session: std::sync::Mutex<TelemetrySessionState>,
    latest_frame: Arc<std::sync::Mutex<Option<TelemetryFrame>>>,
    forward_task: Mutex<Option<JoinHandle<()>>>,
    connection_gen: Arc<AtomicU64>,
}

impl Default for TelemetryManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for TelemetryManager {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.forward_task.try_lock() {
            if let Some(handle) = guard.take() {
                handle.abort();
            }
        }
    }
}

fn parse_obd_protocol_suffix(spec: &str) -> (&str, ProtocolSelection) {
    let Some((head, tag)) = spec.rsplit_once('#') else {
        return (spec, ProtocolSelection::Auto);
    };
    let proto = match tag.trim().to_ascii_lowercase().as_str() {
        "can500" | "can11_500" => ProtocolSelection::Can11Bit500k,
        "can29_500" | "can29" => ProtocolSelection::Can29Bit500k,
        "can250" | "can11_250" => ProtocolSelection::Can11Bit250k,
        "can29_250" => ProtocolSelection::Can29Bit250k,
        "kwp" | "kwp_fast" => ProtocolSelection::KwpFastInit,
        "kwp5" => ProtocolSelection::Kwp5BaudInit,
        "iso9141" => ProtocolSelection::Iso9141,
        _ => ProtocolSelection::Auto,
    };
    (head, proto)
}

fn parse_serial_baud_token(val: u32) -> Option<SerialBaudRate> {
    match val {
        9_600 => Some(SerialBaudRate::Baud9600),
        38_400 => Some(SerialBaudRate::Baud38400),
        115_200 => Some(SerialBaudRate::Baud115200),
        230_400 => Some(SerialBaudRate::Baud230400),
        500_000 => Some(SerialBaudRate::Baud500000),
        _ => None,
    }
}

fn resolve_serial_port_arg(explicit: Option<&str>, context: &str) -> Result<String, String> {
    match explicit {
        Some(p) if !p.trim().is_empty() && !p.trim().eq_ignore_ascii_case("auto") => {
            Ok(p.trim().to_string())
        }
        _ => list_serial_ports()
            .into_iter()
            .next()
            .map(|p| p.port_name)
            .ok_or_else(|| format!("No physical serial port detected for {context}")),
    }
}

impl TelemetryManager {
    /// Creates a new idle [`TelemetryManager`].
    pub fn new() -> Self {
        Self {
            session: std::sync::Mutex::new(TelemetrySessionState::default()),
            latest_frame: Arc::new(std::sync::Mutex::new(None)),
            forward_task: Mutex::new(None),
            connection_gen: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Returns the current monotonic connection generation counter.
    pub fn current_connection_gen(&self) -> u64 {
        self.connection_gen.load(Ordering::Acquire)
    }

    /// Registers or clears the active parsed ADX acquisition document for live streaming.
    pub async fn set_active_adx(&self, doc: Option<AdxDocument>) {
        let mut g = self.session.lock().unwrap_or_else(|e| e.into_inner());
        g.active_adx = doc;
    }

    /// Returns a snapshot of the currently loaded ADX acquisition definition, if any.
    pub async fn get_active_adx(&self) -> Option<AdxDocument> {
        let g = self.session.lock().unwrap_or_else(|e| e.into_inner());
        g.active_adx.clone()
    }

    /// Returns `true` when telemetry is connected (or connecting) to an explicitly simulated source.
    pub fn is_simulated_active(&self) -> bool {
        let g = self.session.lock().unwrap_or_else(|e| e.into_inner());
        (g.connecting && g.connecting_is_simulated)
            || g.active_driver.as_ref().is_some_and(|driver| {
                driver.descriptor().is_simulator
                    || matches!(
                        driver.connection_state(),
                        ConnectionState::Connected { ref identity } if identity.is_simulated
                    )
            })
    }

    /// Returns `true` whenever any telemetry driver session is connecting or active on the bus.
    pub fn is_bus_active(&self) -> bool {
        let g = self.session.lock().unwrap_or_else(|e| e.into_inner());
        g.connecting || g.active_driver.is_some()
    }

    /// Enumerates real hardware serial ports, Wi-Fi ELM327 targets, active ADX ports,
    /// and the opt-in virtual ECU bench simulator (`virtual_simulator`).
    pub fn list_drivers(&self) -> Vec<DriverDescriptor> {
        let adx_title = {
            let g = self.session.lock().unwrap_or_else(|e| e.into_inner());
            g.active_adx.as_ref().map(|d| d.title.clone())
        };
        let mut drivers = Vec::new();
        for port in list_serial_ports() {
            let label_tag = if port.adapter_hint == "bluetooth_spp" {
                "OBD-II Bluetooth SPP"
            } else {
                "OBD-II ELM327/STN"
            };
            drivers.push(DriverDescriptor {
                id: format!("obd2:{}", port.port_name),
                name: format!("{label_tag} ({}, Auto Baud)", port.port_name),
                is_simulator: false,
            });
            drivers.push(DriverDescriptor {
                id: format!("ini_serial:{}", port.port_name),
                name: format!("INI / Speeduino Serial ({})", port.port_name),
                is_simulator: false,
            });
            if let Some(ref title) = adx_title {
                drivers.push(DriverDescriptor {
                    id: format!("adx_serial:{}", port.port_name),
                    name: format!("ADX Serial - {title} ({})", port.port_name),
                    is_simulator: false,
                });
            }
        }
        drivers.push(DriverDescriptor {
            id: format!("obd2_wifi:{DEFAULT_WIFI_OBD_ENDPOINT}"),
            name: format!("OBD-II ELM327 Wi-Fi ({DEFAULT_WIFI_OBD_ENDPOINT})"),
            is_simulator: false,
        });
        drivers.push(DriverDescriptor {
            id: "virtual_simulator".to_string(),
            name: "Virtual ECU Bench Simulator [SIMULATED — 20Hz]".to_string(),
            is_simulator: true,
        });
        drivers
    }

    /// Connects to `obd2:<port|auto>[@<baud>][#<proto>]`, `obd2_wifi[:<host:port>][#<proto>]`,
    /// `ini_serial[:<port>]`, or `adx_serial[:<port>]` (`j2534` returns explicit offline block).
    pub async fn connect(
        &self,
        driver_id: &str,
        app_handle: Option<AppHandle>,
    ) -> Result<EcuIdentity, String> {
        if driver_id == "j2534" || driver_id.starts_with("j2534:") {
            return Err(
                "SAE J2534 live telemetry streaming is blocked offline (no bench PassThru device attached)"
                    .to_string(),
            );
        }
        if let Some(rest) = driver_id.strip_prefix("obd2:") {
            let auto_port = if rest.eq_ignore_ascii_case("auto") {
                Some(resolve_serial_port_arg(None, "OBD-II")?)
            } else {
                None
            };
            let rest = auto_port.as_deref().unwrap_or(rest);
            let (port_and_baud, proto) = parse_obd_protocol_suffix(rest);
            let (port, explicit_baud) = if let Some((p, b_str)) = port_and_baud.rsplit_once('@') {
                if let Ok(b_num) = b_str.parse::<u32>() {
                    if let Some(b_enum) = parse_serial_baud_token(b_num) {
                        (p, Some(b_enum))
                    } else {
                        (port_and_baud, None)
                    }
                } else {
                    (port_and_baud, None)
                }
            } else {
                (port_and_baud, None)
            };
            let timeout = Duration::from_millis(if proto == ProtocolSelection::Auto {
                3500
            } else {
                2000
            });
            if let Some(baud) = explicit_baud {
                let cfg = Obd2DriverConfig {
                    protocol: proto,
                    baud_rate: baud,
                    command_timeout: timeout,
                    ..Obd2DriverConfig::default()
                };
                let transport = SerialObdTransport::new(port, baud);
                let driver = Arc::new(Obd2Driver::new(transport, cfg));
                return self.connect_driver(driver, app_handle).await;
            }
            let candidates = [
                SerialBaudRate::Baud38400,
                SerialBaudRate::Baud115200,
                SerialBaudRate::Baud9600,
            ];
            let mut last_err = String::from("OBD serial handshake failed");
            for baud in candidates {
                let cfg = Obd2DriverConfig {
                    protocol: proto,
                    baud_rate: baud,
                    command_timeout: timeout,
                    ..Obd2DriverConfig::default()
                };
                let transport = SerialObdTransport::new(port, baud);
                let driver = Arc::new(Obd2Driver::new(transport, cfg));
                match self.connect_driver(driver, app_handle.clone()).await {
                    Ok(id) => return Ok(id),
                    Err(e) => {
                        let lower = e.to_ascii_lowercase();
                        if lower.contains("failed to open serial port")
                            || lower.contains("no such file")
                            || lower.contains("not found")
                        {
                            return Err(e);
                        }
                        last_err = e;
                    }
                }
            }
            return Err(last_err);
        }
        if driver_id == "obd2_wifi" || driver_id.starts_with("obd2_wifi:") {
            let rest = driver_id
                .strip_prefix("obd2_wifi:")
                .unwrap_or(DEFAULT_WIFI_OBD_ENDPOINT);
            let (endpoint, proto) = parse_obd_protocol_suffix(rest);
            let cfg = Obd2DriverConfig {
                protocol: proto,
                command_timeout: Duration::from_millis(3500),
                ..Obd2DriverConfig::default()
            };
            let transport = WifiObdTransport::new(endpoint);
            let driver = Arc::new(Obd2Driver::new(transport, cfg));
            return self.connect_driver(driver, app_handle).await;
        }
        if driver_id == "ini_serial" || driver_id.starts_with("ini_serial:") {
            let port = resolve_serial_port_arg(
                driver_id.strip_prefix("ini_serial:"),
                "INI / Speeduino stream",
            )?;
            let driver = Arc::new(IniSerialDriver::new(&port, 115_200));
            return self.connect_driver(driver, app_handle).await;
        }
        if driver_id == "virtual_simulator" || driver_id.starts_with("virtual_simulator:") {
            let mode = match driver_id
                .strip_prefix("virtual_simulator:")
                .unwrap_or("street")
                .trim()
                .to_ascii_lowercase()
                .as_str()
            {
                "idle" | "idle_warmup" => SimMode::IdleWarmup,
                "dyno" | "dyno_pull" => SimMode::DynoPull,
                "low_battery" | "fault" => SimMode::LowBatteryFault,
                _ => SimMode::StreetTrack,
            };
            let driver = Arc::new(VirtualEcuSimulator::new(mode));
            return self.connect_driver(driver, app_handle).await;
        }
        if driver_id == "adx_serial" || driver_id.starts_with("adx_serial:") {
            let doc = self
                .get_active_adx()
                .await
                .ok_or_else(|| "Import an .adx definition before connecting adx_serial".to_string())?;
            let port = resolve_serial_port_arg(
                driver_id.strip_prefix("adx_serial:"),
                "ADX stream",
            )?;
            let driver = Arc::new(AdxDriver::new(&port, doc));
            return self.connect_driver(driver, app_handle).await;
        }
        Err(format!(
            "Unknown hardware telemetry driver '{driver_id}': use 'obd2:<port|auto>', 'obd2_wifi[:<host:port>]', 'ini_serial[:<port>]', or 'adx_serial[:<port>]'"
        ))
    }

    /// Connects any [`EcuDriver`] + [`TelemetrySource`] without holding locks across I/O `.await`.
    pub async fn connect_driver<D>(
        &self,
        driver: Arc<D>,
        app_handle: Option<AppHandle>,
    ) -> Result<EcuIdentity, String>
    where
        D: EcuDriver + TelemetrySource + 'static,
    {
        let my_gen = {
            let mut st = self.session.lock().unwrap_or_else(|e| e.into_inner());
            if st.connecting {
                return Err("Another driver connection attempt is currently in progress.".to_string());
            }
            if let Some(existing) = &st.active_driver {
                if matches!(
                    existing.connection_state(),
                    ConnectionState::Connected { .. }
                        | ConnectionState::Connecting { .. }
                        | ConnectionState::Reconnecting { .. }
                ) {
                    return Err("Another driver session is currently active. Disconnect first.".to_string());
                }
            }
            st.connecting = true;
            st.connecting_is_simulated = driver.descriptor().is_simulator;
            st.telemetry_rx = None;
            st.active_driver = None;
            self.connection_gen.fetch_add(1, Ordering::AcqRel) + 1
        };

        if let Some(prev_task) = self.forward_task.lock().await.take() {
            prev_task.abort();
        }
        *self.latest_frame.lock().unwrap_or_else(|e| e.into_inner()) = None;

        // Execute hardware/driver connect outside the session mutex so status/disconnect never deadlock.
        let connect_res = driver.connect().await;
        let identity = match connect_res {
            Ok(id) => id,
            Err(e) => {
                let mut st = self.session.lock().unwrap_or_else(|e| e.into_inner());
                if self.connection_gen.load(Ordering::Acquire) == my_gen {
                    st.connecting = false;
                    st.connecting_is_simulated = false;
                }
                return Err(e.to_string());
            }
        };

        let subscribe_res = {
            let mut st = self.session.lock().unwrap_or_else(|e| e.into_inner());
            if self.connection_gen.load(Ordering::Acquire) != my_gen {
                Err(())
            } else {
                st.connecting = false;
                st.connecting_is_simulated = false;
                let sub = driver.subscribe_telemetry();
                st.telemetry_rx = Some(sub.resubscribe());
                st.active_driver = Some(driver.clone());
                Ok(sub)
            }
        };
        let mut rx = match subscribe_res {
            Ok(sub) => sub,
            Err(()) => {
                let _ = driver.disconnect().await;
                return Err("Connection cancelled by concurrent disconnect".to_string());
            }
        };

        // Hold forward_task across generation check, Connected event, and handle store so disconnect()
        // either precedes this critical section or follows it and aborts the stored handle.
        let mut ft = self.forward_task.lock().await;
        if self.connection_gen.load(Ordering::Acquire) != my_gen {
            drop(ft);
            let _ = driver.disconnect().await;
            return Err("Connection superseded by newer request".to_string());
        }

        if let Some(ref app) = app_handle {
            let _ = app.emit(
                "kivi://ecu-status",
                &ConnectionState::Connected {
                    identity: identity.clone(),
                },
            );
        }

        let latest_frame = self.latest_frame.clone();
        let connection_gen = self.connection_gen.clone();
        let app = app_handle;
        let handle = tauri::async_runtime::spawn(async move {
            const MIN_EMIT_INTERVAL: Duration = Duration::from_millis(16);
            let mut last_emit: Option<tokio::time::Instant> = None;
            let mut pending: Option<TelemetryFrame> = None;
            let flush_timer = tokio::time::sleep(MIN_EMIT_INTERVAL);
            tokio::pin!(flush_timer);

            loop {
                if connection_gen.load(Ordering::Acquire) != my_gen {
                    return;
                }
                tokio::select! {
                    recv_res = rx.recv() => {
                        match recv_res {
                            Ok(frame) => {
                                if connection_gen.load(Ordering::Acquire) != my_gen {
                                    return;
                                }
                                {
                                    let mut lf = latest_frame.lock().unwrap_or_else(|e| e.into_inner());
                                    if connection_gen.load(Ordering::Acquire) != my_gen {
                                        return;
                                    }
                                    *lf = Some(frame);
                                }
                                let now = tokio::time::Instant::now();
                                if should_emit_coalesced(last_emit, now, MIN_EMIT_INTERVAL) {
                                    if let Some(ref a) = app {
                                        let _ = a.emit("kivi://telemetry", &frame);
                                    }
                                    last_emit = Some(now);
                                    pending = None;
                                } else {
                                    let had_pending = pending.is_some();
                                    pending = Some(frame);
                                    if !had_pending {
                                        if let Some(prev) = last_emit {
                                            flush_timer.as_mut().reset(prev + MIN_EMIT_INTERVAL);
                                        }
                                    }
                                }
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        }
                    }
                    _ = &mut flush_timer, if pending.is_some() => {
                        if connection_gen.load(Ordering::Acquire) != my_gen {
                            return;
                        }
                        if let Some(frame) = pending.take() {
                            if let Some(ref a) = app {
                                let _ = a.emit("kivi://telemetry", &frame);
                            }
                            last_emit = Some(tokio::time::Instant::now());
                        }
                    }
                }
            }
            if connection_gen.load(Ordering::Acquire) == my_gen {
                if let Some(frame) = pending.take() {
                    if let Some(ref a) = app {
                        let _ = a.emit("kivi://telemetry", &frame);
                    }
                }
                if let Some(ref a) = app {
                    let _ = a.emit("kivi://ecu-status", &ConnectionState::Disconnected);
                }
            }
        });
        if let Some(prev_task) = ft.take() {
            prev_task.abort();
        }
        *ft = Some(handle);
        drop(ft);

        Ok(identity)
    }

    /// Disconnects the active ECU telemetry session without waiting on blocked connect mutexes.
    pub async fn disconnect(&self, app_handle: Option<AppHandle>) -> Result<(), String> {
        self.connection_gen.fetch_add(1, Ordering::AcqRel);
        let prev_driver = {
            let mut st = self.session.lock().unwrap_or_else(|e| e.into_inner());
            st.connecting = false;
            st.telemetry_rx = None;
            st.active_driver.take()
        };
        if let Some(prev_task) = self.forward_task.lock().await.take() {
            prev_task.abort();
        }
        let disconnect_res = match prev_driver {
            Some(drv) => drv.disconnect().await.map_err(|e| e.to_string()),
            None => Ok(()),
        };
        *self.latest_frame.lock().unwrap_or_else(|e| e.into_inner()) = None;

        if let Some(ref app) = app_handle {
            let _ = app.emit("kivi://ecu-status", &ConnectionState::Disconnected);
        }
        disconnect_res
    }

    /// Returns the current connection state without waiting on I/O locks.
    pub async fn get_status(&self) -> ConnectionState {
        let st = self.session.lock().unwrap_or_else(|e| e.into_inner());
        if st.connecting {
            return ConnectionState::Connecting { attempt: 1 };
        }
        match &st.active_driver {
            Some(driver) => driver.connection_state(),
            None => ConnectionState::Disconnected,
        }
    }

    /// Returns a copy of the latest received telemetry frame, if any.
    pub async fn get_latest_frame(&self) -> Option<TelemetryFrame> {
        *self.latest_frame.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Subscribes to the active telemetry broadcast stream without blocking on connect I/O.
    pub async fn subscribe(&self) -> Result<broadcast::Receiver<TelemetryFrame>, String> {
        let st = self.session.lock().unwrap_or_else(|e| e.into_inner());
        match &st.telemetry_rx {
            Some(rx) => Ok(rx.resubscribe()),
            None => Err("No active session subscribed to telemetry".to_string()),
        }
    }

    /// Atomically subscribes to the broadcast stream and snapshots the matching ECU identity.
    pub async fn subscribe_with_identity(
        &self,
    ) -> Result<(broadcast::Receiver<TelemetryFrame>, Option<EcuIdentity>), String> {
        let st = self.session.lock().unwrap_or_else(|e| e.into_inner());
        let rx = match &st.telemetry_rx {
            Some(rx) => rx.resubscribe(),
            None => return Err("No active session subscribed to telemetry".to_string()),
        };
        let identity = st.active_driver.as_ref().and_then(|d| match d.connection_state() {
            ConnectionState::Connected { identity } => Some(identity),
            _ => None,
        });
        Ok((rx, identity))
    }

    /// Returns the connected ECU identity, if currently connected.
    pub async fn get_identity(&self) -> Option<EcuIdentity> {
        match self.get_status().await {
            ConnectionState::Connected { identity } => Some(identity),
            _ => None,
        }
    }

    /// Non-blocking check returning `true` when an ECU driver is attached/connecting or contended.
    pub fn is_session_active_nonblocking(&self) -> bool {
        match self.session.try_lock() {
            Ok(guard) => guard.active_driver.is_some() || guard.connecting,
            Err(_) => true,
        }
    }

    #[cfg(test)]
    pub(crate) fn set_connecting_for_test(&self, connecting: bool) {
        let mut guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        guard.connecting = connecting;
    }
}

/// Pure coalescing cadence predicate returning `true` when `elapsed >= min_interval`.
#[inline]
pub(crate) fn should_emit_coalesced(
    last_emit: Option<tokio::time::Instant>,
    now: tokio::time::Instant,
    min_interval: Duration,
) -> bool {
    last_emit.is_none_or(|prev| now.duration_since(prev) >= min_interval)
}

#[cfg(test)]
mod coalescing_tests {
    use super::*;

    #[test]
    fn coalescing_predicate_caps_high_rate_bursts_at_60hz_while_allowing_flushes() {
        let t0 = tokio::time::Instant::now();
        let interval = Duration::from_millis(16);
        assert!(should_emit_coalesced(None, t0, interval));
        assert!(!should_emit_coalesced(
            Some(t0),
            t0 + Duration::from_millis(4),
            interval
        ));
        assert!(!should_emit_coalesced(
            Some(t0),
            t0 + Duration::from_millis(15),
            interval
        ));
        assert!(should_emit_coalesced(Some(t0), t0 + interval, interval));
    }

    #[test]
    fn connecting_flag_makes_bus_active_before_device_attach() {
        let mgr = TelemetryManager::new();
        assert!(!mgr.is_bus_active());
        assert!(!mgr.is_simulated_active());
        mgr.set_connecting_for_test(true);
        assert!(mgr.is_bus_active());
        mgr.set_connecting_for_test(false);
        assert!(!mgr.is_bus_active());
    }
}
