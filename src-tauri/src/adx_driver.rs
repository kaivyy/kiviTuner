//! Live ADX serial protocol driver executing parsed `AdxDocument` commands,
//! byte framing, on-send / on-reply `ADXCScript`, and value channel decoding.

use async_trait::async_trait;
use kivi_protocol::driver::{DriverDescriptor, EcuDriver, TelemetrySource};
use kivi_protocol::errors::ProtocolError;
use kivi_protocol::model::{ConnectionState, EcuIdentity, TelemetryFrame, TelemetryStatusFlags};
use kivi_protocol::worker::create_telemetry_broadcast_channel;
use kivi_telemetry::adx::{
    AdxCommandKind, AdxDocument, AdxFramer, AdxScriptEngine, FrameChecksumType, FramingMode,
};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;
use tokio_serial::SerialPortBuilderExt;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Live hardware serial driver backed by an `.adx` acquisition definition.
pub struct AdxDriver {
    port_path: String,
    doc: AdxDocument,
    state: Arc<Mutex<ConnectionState>>,
    tx: broadcast::Sender<TelemetryFrame>,
    poll_task: Mutex<Option<JoinHandle<()>>>,
}

impl AdxDriver {
    pub fn new(port_path: impl Into<String>, doc: AdxDocument) -> Self {
        let (tx, _) = create_telemetry_broadcast_channel();
        Self {
            port_path: port_path.into(),
            doc,
            state: Arc::new(Mutex::new(ConnectionState::Disconnected)),
            tx,
            poll_task: Mutex::new(None),
        }
    }

    pub fn document(&self) -> &AdxDocument {
        &self.doc
    }

    /// Maps an extracted ADX packet payload to [`TelemetryFrame`] using all
    /// parsed `values` channels and `bitmasks` in `doc`.
    pub fn decode_packet_to_frame(
        doc: &AdxDocument,
        payload: &[u8],
        sequence: u64,
        timestamp_ms: u64,
    ) -> TelemetryFrame {
        let mut frame = TelemetryFrame {
            timestamp_ms,
            sequence,
            is_simulated: false,
            ..TelemetryFrame::default()
        };
        frame.status_flags = TelemetryStatusFlags::default();

        for ch in &doc.values {
            let Ok(val) = ch.extract_value(payload) else {
                continue;
            };
            let v = val as f32;
            let key = format!("{} {} {}", ch.id, ch.title, ch.units).to_ascii_lowercase();
            if key.contains("rpm") || key.contains("engine speed") {
                frame.rpm = v;
            } else if key.contains("tps") || key.contains("throttle") {
                frame.tps = v;
            } else if key.contains("map") || key.contains("manifold") || key.contains("boost") {
                frame.map_kpa = v;
            } else if key.contains("ect") || key.contains("coolant") {
                frame.ect_c = v;
            } else if key.contains("iat") || key.contains("intake") {
                frame.iat_c = v;
            } else if key.contains("batt") || key.contains("vbat") || key.contains("volt") {
                frame.battery_volts = v;
            } else if key.contains("ign") || key.contains("spark") || key.contains("timing") || key.contains("adv") {
                frame.ignition_advance_deg = v;
            } else if key.contains("inj") || key.contains("pw") || key.contains("pulse") {
                frame.injector_pulse_width_ms = v;
            } else if key.contains("afr") || key.contains("lambda") {
                frame.afr = v;
            } else if key.contains("vss") || key.contains("vehicle speed") || key.contains("kph") || key.contains("mph") {
                frame.speed_kph = v;
            } else if key.contains("gear") {
                frame.gear = val.round().clamp(0.0, 255.0) as u8;
            }
        }

        for bit in &doc.bitmasks {
            if !bit.is_active(payload) {
                continue;
            }
            let key = format!("{} {}", bit.id, bit.title).to_ascii_lowercase();
            if key.contains("cel") || key.contains("mil") || key.contains("check engine") {
                frame.status_flags.check_engine_light = true;
            } else if key.contains("limp") {
                frame.status_flags.limp_mode = true;
            } else if key.contains("volt") || key.contains("batt") {
                frame.status_flags.low_voltage = true;
            } else if key.contains("overheat") || key.contains("temp") {
                frame.status_flags.overheating = true;
            }
        }

        frame
    }
}

impl Drop for AdxDriver {
    fn drop(&mut self) {
        let mut g = self.poll_task.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(h) = g.take() {
            h.abort();
        }
    }
}

fn resolved_baud(doc: &AdxDocument) -> u32 {
    if let Some(ref pd) = doc.port_def {
        if pd.baud > 0 {
            return pd.baud;
        }
    }
    if doc.baud > 0 {
        doc.baud
    } else {
        38_400
    }
}

#[async_trait]
impl EcuDriver for AdxDriver {
    fn descriptor(&self) -> DriverDescriptor {
        DriverDescriptor {
            id: format!("adx_serial:{}", self.port_path),
            name: format!("ADX Serial - {} ({})", self.doc.title, self.port_path),
            is_simulator: false,
        }
    }

    async fn connect(&self) -> Result<EcuIdentity, ProtocolError> {
        if let Some(old) = self
            .poll_task
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            old.abort();
        }

        let baud = resolved_baud(&self.doc);
        let builder = tokio_serial::new(&self.port_path, baud)
            .data_bits(tokio_serial::DataBits::Eight)
            .parity(tokio_serial::Parity::None)
            .stop_bits(tokio_serial::StopBits::One)
            .flow_control(tokio_serial::FlowControl::None);
        let mut stream = builder
            .open_native_async()
            .map_err(|e| ProtocolError::DeviceNotFound(format!("{}: {e}", self.port_path)))?;

        if let Some(conn_id) = &self.doc.connect_cmd_id {
            if let Some(cmd) = self.doc.commands.iter().find(|c| &c.id == conn_id) {
                if !cmd.hex_payload.is_empty() {
                    stream
                        .write_all(&cmd.hex_payload)
                        .await
                        .map_err(|e| ProtocolError::Disconnected(e.to_string()))?;
                }
            }
        }

        let identity = EcuIdentity {
            ecu_id: format!("ADX:{}", self.doc.title),
            vin: None,
            software_version: self
                .doc
                .file_version
                .clone()
                .unwrap_or_else(|| self.doc.version.clone()),
            hardware_version: format!("Serial @ {baud} bps"),
            protocol_name: "ADX-Serial".to_string(),
            is_simulated: false,
        };
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = ConnectionState::Connected {
            identity: identity.clone(),
        };

        let monitor_cmd = self
            .doc
            .monitor_cmd_id
            .as_ref()
            .and_then(|id| self.doc.commands.iter().find(|c| &c.id == id))
            .or_else(|| {
                self.doc
                    .commands
                    .iter()
                    .find(|c| c.kind == AdxCommandKind::SendCommand && !c.hex_payload.is_empty())
            })
            .cloned();
        let listen_cmd = self
            .doc
            .commands
            .iter()
            .find(|c| c.kind == AdxCommandKind::ListenPacket)
            .cloned();

        let body_len = listen_cmd
            .as_ref()
            .map(|c| c.body_length.max(1))
            .unwrap_or(64);
        let doc_clone = self.doc.clone();
        let tx_clone = self.tx.clone();
        let state_arc = self.state.clone();

        let task = tokio::spawn(async move {
            let mut framer = AdxFramer::new(FramingMode::StaticLength(body_len), FrameChecksumType::None);
            let mut script_engine = AdxScriptEngine::default();
            let mut seq = 1u64;
            let mut buf = [0u8; 512];

            loop {
                if !matches!(
                    *state_arc.lock().unwrap_or_else(|e| e.into_inner()),
                    ConnectionState::Connected { .. }
                ) {
                    break;
                }
                if let Some(ref cmd) = monitor_cmd {
                    if let Some(ref on_send) = cmd.on_send_script {
                        let _ = script_engine.run(on_send);
                    }
                    if !cmd.hex_payload.is_empty() && stream.write_all(&cmd.hex_payload).await.is_err() {
                        *state_arc.lock().unwrap_or_else(|e| e.into_inner()) =
                            ConnectionState::Disconnected;
                        break;
                    }
                }

                match tokio::time::timeout(Duration::from_millis(200), stream.read(&mut buf)).await {
                    Ok(Ok(0)) => {
                        *state_arc.lock().unwrap_or_else(|e| e.into_inner()) =
                            ConnectionState::Disconnected;
                        break;
                    }
                    Ok(Ok(n)) => {
                        framer.push_bytes(&buf[..n]);
                        while let Some(pkt) = framer.poll_next_packet() {
                            if let Some(ref lc) = listen_cmd {
                                if let Some(ref on_reply) = lc.on_reply_script {
                                    script_engine.set_read_only_buffer("reply", pkt.clone());
                                    script_engine.set_context_var("replylen", pkt.len() as f64);
                                    let _ = script_engine.run(on_reply);
                                }
                            }
                            let frame =
                                AdxDriver::decode_packet_to_frame(&doc_clone, &pkt, seq, now_ms());
                            seq = seq.wrapping_add(1);
                            let _ = tx_clone.send(frame);
                        }
                    }
                    Ok(Err(_)) => {
                        *state_arc.lock().unwrap_or_else(|e| e.into_inner()) =
                            ConnectionState::Disconnected;
                        break;
                    }
                    Err(_) => {}
                }
            }
        });

        *self.poll_task.lock().unwrap_or_else(|e| e.into_inner()) = Some(task);
        Ok(identity)
    }

    async fn disconnect(&self) -> Result<(), ProtocolError> {
        if let Some(h) = self
            .poll_task
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            h.abort();
        }
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = ConnectionState::Disconnected;
        Ok(())
    }

    fn connection_state(&self) -> ConnectionState {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl TelemetrySource for AdxDriver {
    fn subscribe_telemetry(&self) -> broadcast::Receiver<TelemetryFrame> {
        self.tx.subscribe()
    }
}
