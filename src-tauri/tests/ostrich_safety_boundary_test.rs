use async_trait::async_trait;
use kivi_protocol::ostrich::{
    MockOstrichEmulator, OstrichError, OstrichTransport, OSTRICH_ACK_BYTE,
};
use kivituner::commands::{
    ostrich_probe_with_transport, ostrich_verify_range_with_transport,
    ostrich_write_range_with_transport, validate_ostrich_connection_params,
};
use kivituner::flash_commands::{flash_ecu_inner, FlashEngineState};
use std::sync::{Arc, Mutex};

struct SharedMockEmulator(Arc<tokio::sync::Mutex<MockOstrichEmulator>>);

#[async_trait]
impl OstrichTransport for SharedMockEmulator {
    async fn write_all(&mut self, data: &[u8]) -> Result<(), OstrichError> {
        self.0.lock().await.write_all(data).await
    }

    async fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), OstrichError> {
        self.0.lock().await.read_exact(buf).await
    }

    async fn flush(&mut self) -> Result<(), OstrichError> {
        self.0.lock().await.flush().await
    }
}

struct SpyState {
    probe_reply: [u8; 3],
    fail_after_writes: Option<usize>,
    tx_frames: Vec<Vec<u8>>,
    probe_rx_pos: usize,
    bad_crc_on_read: bool,
}

struct SharedSpyTransport(Arc<Mutex<SpyState>>);

#[async_trait]
impl OstrichTransport for SharedSpyTransport {
    async fn write_all(&mut self, data: &[u8]) -> Result<(), OstrichError> {
        let mut s = self.0.lock().unwrap();
        if let Some(limit) = s.fail_after_writes {
            if s.tx_frames.len() >= limit {
                return Err(OstrichError::Transport(
                    "simulated serial disconnect".into(),
                ));
            }
        }
        s.tx_frames.push(data.to_vec());
        Ok(())
    }

    async fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), OstrichError> {
        let mut s = self.0.lock().unwrap();
        if s.tx_frames.last().map(|p| p.as_slice()) == Some(b"V") {
            for (i, slot) in buf.iter_mut().enumerate() {
                *slot = s.probe_reply.get(s.probe_rx_pos + i).copied().unwrap_or(0);
            }
            s.probe_rx_pos += buf.len();
            return Ok(());
        }
        if s.tx_frames.last().map(|p| p[0]) == Some(b'R') && s.bad_crc_on_read {
            buf.fill(0xAA);
            return Ok(());
        }
        buf.fill(OSTRICH_ACK_BYTE);
        Ok(())
    }

    async fn flush(&mut self) -> Result<(), OstrichError> {
        Ok(())
    }
}

#[tokio::test]
async fn arch_f03_ostrich_commands_accept_valid_emulator_and_verify_sram_roundtrip() {
    let shared_emu = Arc::new(tokio::sync::Mutex::new(MockOstrichEmulator::new()));

    let ver = ostrich_probe_with_transport(SharedMockEmulator(shared_emu.clone()))
        .await
        .expect("valid Moates Ostrich 2.0 emulator probe succeeds");
    assert_eq!(ver.hardware_type, 20);
    assert_eq!(ver.hardware_id_char, "O");

    let payload: Vec<u8> = (0..512usize).map(|i| ((i * 7 + 3) & 0xFF) as u8).collect();
    let summary = ostrich_write_range_with_transport(
        SharedMockEmulator(shared_emu.clone()),
        2,
        0x0100,
        &payload,
    )
    .await
    .expect("SRAM upload across valid bank/range succeeds");
    assert_eq!(summary.bank, 2);
    assert_eq!(summary.start_addr, 0x0100);
    assert_eq!(summary.bytes_written, 512);
    assert_eq!(summary.chunks, 2);

    let verify = ostrich_verify_range_with_transport(
        SharedMockEmulator(shared_emu.clone()),
        2,
        0x0100,
        &payload,
    )
    .await
    .expect("verify succeeds against uploaded bank");
    assert!(verify.verified);
    assert_eq!(verify.first_mismatch_offset, None);
}

#[tokio::test]
async fn arch_f03_ostrich_commands_reject_wrong_target_empty_payload_bad_port_and_overflow() {
    // 1. Port & baud validation reject non-Ostrich / empty serial targets before hardware open
    assert!(validate_ostrich_connection_params("", None).is_err());
    assert!(validate_ostrich_connection_params("   ", None).is_err());
    assert!(validate_ostrich_connection_params("/dev/ttyUSB0", Some(115_200)).is_err());
    assert!(validate_ostrich_connection_params("/dev/ttyUSB0", Some(0)).is_err());
    assert_eq!(
        validate_ostrich_connection_params(" COM3 ", None).unwrap(),
        ("COM3", 921_600)
    );

    // 2. Non-Ostrich serial device response must fail closed BEFORE any 'Z' or 'W' frame
    let spy_elm = Arc::new(Mutex::new(SpyState {
        probe_reply: *b"ELM",
        fail_after_writes: None,
        tx_frames: Vec::new(),
        probe_rx_pos: 0,
        bad_crc_on_read: false,
    }));
    let err_write = ostrich_write_range_with_transport(
        SharedSpyTransport(spy_elm.clone()),
        0,
        0x0000,
        &[0x12, 0x34],
    )
    .await
    .expect_err("non-Ostrich reply must fail closed before bank write");
    assert!(err_write.contains("Moates Ostrich"));
    assert_eq!(spy_elm.lock().unwrap().tx_frames, vec![b"V".to_vec()]);

    let spy_verify_elm = Arc::new(Mutex::new(SpyState {
        probe_reply: *b"OK\r",
        fail_after_writes: None,
        tx_frames: Vec::new(),
        probe_rx_pos: 0,
        bad_crc_on_read: false,
    }));
    let err_verify = ostrich_verify_range_with_transport(
        SharedSpyTransport(spy_verify_elm.clone()),
        0,
        0x0000,
        &[0x12],
    )
    .await
    .expect_err("non-Ostrich reply must fail closed before read");
    assert!(err_verify.contains("Moates Ostrich"));
    assert_eq!(
        spy_verify_elm.lock().unwrap().tx_frames,
        vec![b"V".to_vec()]
    );

    // 3. Invalid bank, empty payload, and out-of-range writes transmit zero serial frames
    let spy_idle = Arc::new(Mutex::new(SpyState {
        probe_reply: [20, 4, b'O'],
        fail_after_writes: None,
        tx_frames: Vec::new(),
        probe_rx_pos: 0,
        bad_crc_on_read: false,
    }));
    assert!(ostrich_write_range_with_transport(
        SharedSpyTransport(spy_idle.clone()),
        0,
        0x0000,
        &[]
    )
    .await
    .is_err());
    assert!(ostrich_write_range_with_transport(
        SharedSpyTransport(spy_idle.clone()),
        8,
        0x0000,
        &[1]
    )
    .await
    .is_err());
    assert!(ostrich_write_range_with_transport(
        SharedSpyTransport(spy_idle.clone()),
        0,
        0xFFFF,
        &[1, 2]
    )
    .await
    .is_err());
    assert!(
        spy_idle.lock().unwrap().tx_frames.is_empty(),
        "empty payload / invalid bank / overflow must reject before transmitting serial frames"
    );

    // 4. Disconnect mid-write and bad read checksum both fail closed
    let spy_disconnect = Arc::new(Mutex::new(SpyState {
        probe_reply: [20, 4, b'O'],
        fail_after_writes: Some(2),
        tx_frames: Vec::new(),
        probe_rx_pos: 0,
        bad_crc_on_read: false,
    }));
    let err_disc = ostrich_write_range_with_transport(
        SharedSpyTransport(spy_disconnect),
        0,
        0x0000,
        &[0x11, 0x22],
    )
    .await
    .expect_err("disconnect must fail closed");
    assert!(err_disc.contains("disconnect"));

    let spy_bad_crc = Arc::new(Mutex::new(SpyState {
        probe_reply: [20, 4, b'O'],
        fail_after_writes: None,
        tx_frames: Vec::new(),
        probe_rx_pos: 0,
        bad_crc_on_read: true,
    }));
    let err_crc = ostrich_verify_range_with_transport(
        SharedSpyTransport(spy_bad_crc),
        0,
        0x0000,
        &[0x11, 0x22],
    )
    .await
    .expect_err("corrupted read reply checksum must fail closed");
    assert!(err_crc.contains("Checksum mismatch"));

    // 5. Ostrich path never attaches or bypasses FlashEngineState live ECU flash lock
    let flash_state = FlashEngineState::default();
    let flash_err = flash_ecu_inner(0x0000, &[0x11, 0x22], 64, &flash_state)
        .expect_err("live flash engine remains isolated and unattached");
    assert!(flash_err.contains("No flash device attached"));
}
