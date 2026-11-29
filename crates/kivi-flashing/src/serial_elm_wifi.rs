use super::{
    normalize_elm_wifi_endpoint, ElmBridgeCore, ElmBusProfile, ElmCapabilityReport,
};
use crate::device::{Device, DeviceError, DeviceInfo, DeviceKind, TransportKind};
use crate::elm_device::{ElmResponse, ElmStatus};
use crate::j2534_types::{PassThruMsg, ProtocolId};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

/// Wireless Wi-Fi ELM327 / STN adapter over TCP socket (typically `192.168.0.10:35000`).
pub struct WifiElmDevice {
    endpoint: String,
    core: ElmBridgeCore,
}

impl Drop for WifiElmDevice {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

impl WifiElmDevice {
    pub fn new(endpoint: impl Into<String>) -> Self {
        let raw = endpoint.into();
        Self {
            endpoint: normalize_elm_wifi_endpoint(&raw),
            core: ElmBridgeCore::new(None),
        }
    }

    pub fn with_bus_profile(mut self, profile: ElmBusProfile) -> Self {
        self.core.bus_profile = Some(profile);
        self.core.can_baud_rate = profile.bus_baud_rate();
        self.core.can_is_29bit = profile.is_29bit();
        self
    }

    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    pub fn clone_warnings(&self) -> &[String] {
        &self.core.clone_warnings
    }
}

impl Device for WifiElmDevice {
    fn open(&mut self) -> Result<(), DeviceError> {
        if self.core.stream.is_some() {
            return Err(DeviceError::AlreadyOpen);
        }
        let addr = self
            .endpoint
            .to_socket_addrs()
            .map_err(|e| {
                DeviceError::NotFound(format!("invalid ELM327 Wi-Fi endpoint '{}': {e}", self.endpoint))
            })?
            .next()
            .ok_or_else(|| {
                DeviceError::NotFound(format!("ELM327 Wi-Fi endpoint '{}' resolved empty", self.endpoint))
            })?;
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(|e| {
            DeviceError::Transport(format!("ELM327 Wi-Fi TCP connect to {} failed: {e}", self.endpoint))
        })?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(1500)));
        self.core.initialize_stream(Box::new(stream), 2200, true)
    }

    fn close(&mut self) -> Result<(), DeviceError> {
        self.core.close()
    }

    fn connect(&mut self, protocol: ProtocolId, baud_rate: u32) -> Result<(), DeviceError> {
        self.core.connect(protocol, baud_rate)
    }

    fn disconnect(&mut self) -> Result<(), DeviceError> {
        self.core.disconnect()
    }

    fn send(&mut self, msg: &PassThruMsg) -> Result<(), DeviceError> {
        self.core.send(msg)
    }

    fn receive(&mut self) -> Result<PassThruMsg, DeviceError> {
        self.core.receive()
    }

    fn read_voltage_millivolts(&mut self) -> Result<u32, DeviceError> {
        self.core.read_voltage_millivolts()
    }

    fn info(&self) -> DeviceInfo {
        DeviceInfo {
            kind: DeviceKind::ElmWifi,
            name: format!("ELM327 Wi-Fi ({})", self.endpoint),
            transport: TransportKind::Wifi,
            firmware_version: self.core.adapter_id.clone(),
            dll_version: Some("elm327-wifi-tcp".to_string()),
        }
    }

    fn is_open(&self) -> bool {
        self.core.stream.is_some()
    }

    fn is_connected(&self) -> bool {
        self.core.protocol.is_some()
    }

    fn connected_protocol(&self) -> Option<ProtocolId> {
        self.core.protocol
    }

    fn is_mock(&self) -> bool {
        false
    }

    fn supports_flashing(&self) -> bool {
        false
    }

    fn configure_can_ids(&mut self, tx_id: u32, rx_id: u32) -> Result<(), DeviceError> {
        self.core.apply_can_ids(tx_id, rx_id)
    }

    fn kline_wakeup_pulse(&mut self, _low_ms: u64, _high_ms: u64) -> Result<(), DeviceError> {
        self.core.kline_wakeup()
    }

    fn send_raw_command(&mut self, cmd: &str) -> Result<String, DeviceError> {
        self.core.send_raw_command(cmd)
    }
}

fn raw_at_ok(dev: &mut dyn Device, cmd: &str) -> (bool, String) {
    match dev.send_raw_command(cmd) {
        Ok(raw) => {
            let rep = ElmResponse::parse(&raw);
            let ok = rep.status != ElmStatus::Error && !rep.text.contains('?');
            (ok, rep.text)
        }
        Err(e) => (false, e.to_string()),
    }
}

/// Probes an attached ELM327/STN adapter to detect clone firmware limitations (`ATSH`,
/// `ATCAF0`, K-Line `ATTP5`, `ATBI`, and STN `STDI` commands) while restoring prior state.
pub fn probe_elm_capabilities(dev: &mut dyn Device) -> Result<ElmCapabilityReport, DeviceError> {
    if !dev.is_open() {
        return Err(DeviceError::NotOpen);
    }
    let mut warnings = Vec::new();
    let ati_raw = dev.send_raw_command("ATI")?;
    let banner_text = ElmResponse::parse(&ati_raw).text;
    let (_, prev_dpn) = raw_at_ok(dev, "ATDPN");
    let prev_proto_char = prev_dpn
        .trim()
        .trim_start_matches('A')
        .chars()
        .next()
        .filter(|c| c.is_ascii_hexdigit());

    let (st_ok, st_text) = raw_at_ok(dev, "STDI");
    let supports_st_commands = st_ok && !st_text.is_empty() && !st_text.eq_ignore_ascii_case("?");

    let (supports_atsh, _) = raw_at_ok(dev, "ATSH 7E0");
    let (supports_atcaf0, _) = raw_at_ok(dev, "ATCAF0");
    let _ = raw_at_ok(dev, "ATCAF1");

    let (supports_kline_atsp5, _) = raw_at_ok(dev, "ATTP5");
    let (supports_atbi, _) = raw_at_ok(dev, "ATBI");

    if let Some(ch) = prev_proto_char {
        let _ = raw_at_ok(dev, &format!("ATTP{ch}"));
    } else {
        let _ = raw_at_ok(dev, "ATSP0");
    }

    let banner_upper = banner_text.to_ascii_uppercase();
    let chip_tier = if supports_st_commands || banner_upper.contains("STN") || banner_upper.contains("OBDLINK") {
        "stn_obdlink".to_string()
    } else if supports_atsh && supports_atcaf0 && supports_kline_atsp5 {
        "pic18_v15_compatible".to_string()
    } else {
        "limited_clone_v21".to_string()
    };

    if !supports_atsh || !supports_atcaf0 {
        warnings.push(
            "Clone rejected ATSH or ATCAF0: custom multi-ECU CAN IDs and motorcycle K-Line headers may fail."
                .to_string(),
        );
    }
    if !supports_kline_atsp5 {
        warnings.push(
            "Adapter rejected ISO 14230-4 KWP2000 (ATTP5); K-Line vehicles and motorcycles are unsupported on this clone."
                .to_string(),
        );
    }
    if !supports_atbi {
        warnings.push("Adapter rejected ATBI (bypass-init raw K-Line mode unsupported).".to_string());
    }

    Ok(ElmCapabilityReport {
        adapter_banner: if banner_text.is_empty() {
            "Unknown ELM adapter".to_string()
        } else {
            banner_text
        },
        chip_tier,
        active_protocol: prev_dpn,
        supports_atsh,
        supports_atcaf0,
        supports_kline_atsp5,
        supports_atbi,
        supports_st_commands,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serial_elm_device::{
        derive_elm_rx_can_id, elm_can_protocol_cmd, elm_header_commands, elm_rx_filter_command,
    };
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    fn read_cr_command<R: Read>(reader: &mut BufReader<R>) -> String {
        let mut out = Vec::new();
        let _ = reader.read_until(b'\r', &mut out);
        String::from_utf8_lossy(&out).trim().to_string()
    }

    #[test]
    fn elm_protocol_and_header_commands_handle_11bit_29bit_and_baud() {
        assert_eq!(elm_can_protocol_cmd(500_000, false), "ATSP6");
        assert_eq!(elm_can_protocol_cmd(500_000, true), "ATSP7");
        assert_eq!(elm_can_protocol_cmd(250_000, false), "ATSP8");
        assert_eq!(elm_can_protocol_cmd(250_000, true), "ATSP9");

        assert_eq!(elm_header_commands(0x7E0), vec!["ATSH 7E0"]);
        assert_eq!(
            elm_header_commands(0x18DA_10F1),
            vec!["ATCP 18", "ATSH DA10F1"]
        );
        assert_eq!(elm_rx_filter_command(0x7E8), "ATCRA 7E8");
        assert_eq!(elm_rx_filter_command(0x18DA_F110), "ATCRA 18DAF110");

        assert_eq!(derive_elm_rx_can_id(0x7E0), 0x7E8);
        assert_eq!(derive_elm_rx_can_id(0x7DF), 0x7E8);
        assert_eq!(derive_elm_rx_can_id(0x18DA_10F1), 0x18DA_F110);
    }

    #[test]
    fn normalize_wifi_endpoint_handles_defaults_ipv4_and_ipv6() {
        assert_eq!(normalize_elm_wifi_endpoint(""), "192.168.0.10:35000");
        assert_eq!(normalize_elm_wifi_endpoint("192.168.0.10"), "192.168.0.10:35000");
        assert_eq!(normalize_elm_wifi_endpoint("127.0.0.1:4123"), "127.0.0.1:4123");
        assert_eq!(normalize_elm_wifi_endpoint("::1"), "[::1]:35000");
        assert_eq!(normalize_elm_wifi_endpoint("[::1]:35000"), "[::1]:35000");
    }

    #[test]
    fn bus_profile_mappings_cover_can_kwp_kds_sds_and_honda_experimental() {
        assert_eq!(ElmBusProfile::Auto.atsp_command(), "ATSP0");
        assert_eq!(ElmBusProfile::Can29Bit500k.atsp_command(), "ATSP7");
        assert!(ElmBusProfile::Can29Bit500k.is_29bit());
        assert_eq!(ElmBusProfile::KawasakiKds.protocol_id(), ProtocolId::Iso14230);
        assert!(ElmBusProfile::KawasakiKds
            .custom_init_commands()
            .contains(&"ATSH 81 11 F1"));
        assert!(ElmBusProfile::SuzukiSds
            .custom_init_commands()
            .contains(&"ATSH 81 12 F1"));
        assert!(ElmBusProfile::HondaKLineExperimental
            .custom_init_commands()
            .contains(&"ATSH 72"));
    }

    #[test]
    fn wifi_elm_loopback_handles_quirky_v21_clone_nul_bytes_ats0_fallback_and_capability_probe() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().unwrap();

        let srv = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(sock.try_clone().unwrap());

            loop {
                let cmd = read_cr_command(&mut reader);
                if cmd.is_empty() {
                    continue;
                }
                let reply: &[u8] = match cmd.as_str() {
                    "ATZ" => b"\x00\x00ATZ\r\x00ELM327 v2.1\r\r>",
                    "ATE0" => b"ATE0\rOK\r\r>",
                    "ATL0" | "ATH0" | "ATSP0" | "ATSP6" | "ATCAF1" | "ATSH 7E0" | "ATCRA 7E8" => {
                        b"OK\r\r>"
                    }
                    "ATS0" | "ATAL" | "ATCAF0" | "ATBI" | "STDI" => b"?\r\r>",
                    "ATS1" => b"OK\r\r>",
                    "ATRV" => b"12.7V\r\r>",
                    "ATI" => b"ELM327 v2.1\r\r>",
                    "ATDPN" => b"A6\r\r>",
                    "ATTP5" | "ATTP6" => b"OK\r\r>",
                    "010C" => b"SEARCHING...\r41 0C 1A F8\r\r>",
                    "ATPC" => {
                        let _ = sock.write_all(b"OK\r\r>");
                        break;
                    }
                    _ => b"OK\r\r>",
                };
                if sock.write_all(reply).is_err() {
                    break;
                }
                let _ = sock.flush();
            }
        });

        let mut dev = WifiElmDevice::new(addr.to_string()).with_bus_profile(ElmBusProfile::Auto);
        assert!(!dev.supports_flashing(), "ELM Wi-Fi must never claim flash support");

        dev.open().expect("open loopback wifi elm");
        assert!(dev.is_open());
        assert!(
            dev.clone_warnings().iter().any(|w| w.contains("ATS0")),
            "expected ATS0 fallback warning, got {:?}",
            dev.clone_warnings()
        );

        dev.connect(ProtocolId::Iso15765, 500_000).expect("connect");
        assert_eq!(dev.read_voltage_millivolts().unwrap(), 12_700);

        let caps = probe_elm_capabilities(&mut dev).expect("capability probe");
        assert_eq!(caps.chip_tier, "limited_clone_v21");
        assert!(!caps.supports_atcaf0);
        assert!(!caps.supports_atbi);
        assert!(!caps.supports_st_commands);
        assert!(caps.supports_atsh);

        dev.send(&PassThruMsg::new(
            ProtocolId::Iso15765,
            vec![0x00, 0x00, 0x07, 0xE0, 0x01, 0x0C],
        ))
        .expect("send OBD RPM");
        let rx = dev.receive().expect("receive RPM");
        assert_eq!(rx.data, vec![0x00, 0x00, 0x07, 0xE8, 0x41, 0x0C, 0x1A, 0xF8]);

        dev.close().expect("close");
        srv.join().unwrap();
    }
}
