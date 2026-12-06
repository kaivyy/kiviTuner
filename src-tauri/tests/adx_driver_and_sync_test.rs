use kivi_protocol::driver::{DriverDescriptor, EcuDriver, TelemetrySource};
use kivi_protocol::errors::ProtocolError;
use kivi_protocol::model::{ConnectionState, EcuIdentity, TelemetryFrame};
use kivi_telemetry::adx::parse_adx_xml;
use kivituner::adx_driver::AdxDriver;
use kivituner::commands::smart_import::{import_files_batch_smart_inner, SmartImportFileInput};
use kivituner::commands::AppState;
use kivituner::telemetry_manager::TelemetryManager;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, Notify};

#[test]
fn adx_driver_decodes_adx_packet_channels_into_telemetry_frame() {
    let adx_xml = r#"
    <ADXFORMAT version="2.10">
      <ADXHEADER>
        <title>Test ADX Stream</title>
        <baud>38400</baud>
      </ADXHEADER>
      <ADXVALUE id="VAL_RPM" title="Engine RPM" packetoffset="0" datasizeinbits="16" flags="0x02" equation="X" units="RPM" />
      <ADXVALUE id="VAL_TPS" title="Throttle Position" packetoffset="2" datasizeinbits="8" equation="X * 0.5" units="%" />
      <ADXVALUE id="VAL_MAP" title="Manifold MAP" packetoffset="3" datasizeinbits="8" equation="X" units="kPa" />
    </ADXFORMAT>"#;
    let doc = parse_adx_xml(adx_xml).expect("parse adx");
    // RPM=2500 LE (0xC4, 0x09), TPS raw 100 => 50%, MAP=98 kPa
    let frame = AdxDriver::decode_packet_to_frame(&doc, &[0xC4, 0x09, 100, 98], 7, 1234);
    assert_eq!(frame.sequence, 7);
    assert_eq!(frame.timestamp_ms, 1234);
    assert!(!frame.is_simulated);
    assert!((frame.rpm - 2500.0).abs() < 1e-3);
    assert!((frame.tps - 50.0).abs() < 1e-3);
    assert!((frame.map_kpa - 98.0).abs() < 1e-3);
}

#[tokio::test]
async fn smart_import_registers_adx_driver_and_exposes_adx_links() {
    let state = AppState::default();
    let rom = vec![0x11u8; 0x200];
    let xdf = r#"<XDFFORMAT version="1.80">
      <XDFHEADER><deftitle>Linked Pack</deftitle></XDFHEADER>
      <XDFTABLE uniqueid="0x1">
        <title>Fuel Main</title>
        <DALINK objid="VAL_RPM" />
        <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x10" mmedelementsizebits="8" /><indexcount>4</indexcount></XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>"#;
    let adx = r#"<ADXFORMAT version="2.10">
      <ADXHEADER><title>Live ADX</title><baud>38400</baud></ADXHEADER>
      <ADXVALUE id="VAL_RPM" title="Engine RPM" packetoffset="0" datasizeinbits="16" equation="X" units="RPM" />
    </ADXFORMAT>"#;

    let outcome = import_files_batch_smart_inner(
        &[
            SmartImportFileInput {
                file_name: "rom.bin".into(),
                path: None,
                bytes: Some(rom),
                bytes_b64: None,
                force_apply: true,
                base_address: None,
                decryption_key_hex: None,
                password: None,
            },
            SmartImportFileInput {
                file_name: "defs.xdf".into(),
                path: None,
                bytes: Some(xdf.as_bytes().to_vec()),
                bytes_b64: None,
                force_apply: true,
                base_address: None,
                decryption_key_hex: None,
                password: None,
            },
            SmartImportFileInput {
                file_name: "stream.adx".into(),
                path: None,
                bytes: Some(adx.as_bytes().to_vec()),
                bytes_b64: None,
                force_apply: true,
                base_address: None,
                decryption_key_hex: None,
                password: None,
            },
        ],
        None,
        &state,
    )
    .await
    .expect("batch smart import");

    assert!(!outcome.adx_links.is_empty(), "expected XDF->ADX auto links");
    assert!(outcome.adx_document.is_some());
    assert!(state.telemetry.get_active_adx().await.is_some());
}

struct BlockingConnectDriver {
    entered: Arc<Notify>,
    release: Arc<Notify>,
    tx: broadcast::Sender<TelemetryFrame>,
}

#[async_trait::async_trait]
impl EcuDriver for BlockingConnectDriver {
    fn descriptor(&self) -> DriverDescriptor {
        DriverDescriptor {
            id: "mock:slow".to_string(),
            name: "Slow Mock".to_string(),
            is_simulator: true,
        }
    }

    async fn connect(&self) -> Result<EcuIdentity, ProtocolError> {
        self.entered.notify_one();
        self.release.notified().await;
        Ok(EcuIdentity {
            ecu_id: "MOCK".to_string(),
            vin: None,
            software_version: "1.0".to_string(),
            hardware_version: "Sim".to_string(),
            protocol_name: "Mock".to_string(),
            is_simulated: true,
        })
    }

    async fn disconnect(&self) -> Result<(), ProtocolError> {
        Ok(())
    }

    fn connection_state(&self) -> ConnectionState {
        ConnectionState::Disconnected
    }
}

impl TelemetrySource for BlockingConnectDriver {
    fn subscribe_telemetry(&self) -> broadcast::Receiver<TelemetryFrame> {
        self.tx.subscribe()
    }
}

#[tokio::test]
async fn telemetry_manager_status_subscribe_and_disconnect_do_not_deadlock_while_connecting() {
    let mgr = Arc::new(TelemetryManager::new());
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let (tx, _) = broadcast::channel(8);
    let drv = Arc::new(BlockingConnectDriver {
        entered: entered.clone(),
        release: release.clone(),
        tx,
    });

    let mgr_c = mgr.clone();
    let connect_task = tokio::spawn(async move { mgr_c.connect_driver(drv, None).await });

    // Await explicit signal confirming connect_driver has transitioned to Connecting and entered driver.connect()
    tokio::time::timeout(Duration::from_secs(2), entered.notified())
        .await
        .expect("timed out waiting for BlockingConnectDriver::connect entry");

    let status = tokio::time::timeout(Duration::from_millis(100), mgr.get_status())
        .await
        .expect("get_status must not deadlock while connect awaits");
    assert!(matches!(status, ConnectionState::Connecting { .. }));

    let sub_res = tokio::time::timeout(Duration::from_millis(100), mgr.subscribe())
        .await
        .expect("subscribe must not deadlock while connect awaits");
    assert!(sub_res.is_err());

    let disc_res = tokio::time::timeout(Duration::from_millis(100), mgr.disconnect(None))
        .await
        .expect("disconnect must cancel without deadlock");
    assert!(disc_res.is_ok());

    release.notify_one();
    let connect_outcome = tokio::time::timeout(Duration::from_millis(200), connect_task)
        .await
        .expect("connect task exits")
        .expect("join ok");
    assert!(connect_outcome.is_err(), "concurrent disconnect must cancel in-flight connect");
}

#[tokio::test]
async fn telemetry_manager_connect_handles_aligned_menu_driver_ids() {
    let mgr = TelemetryManager::new();

    let j2534_err = mgr
        .connect("j2534", None)
        .await
        .expect_err("j2534 must return explicit offline error");
    assert!(
        j2534_err.contains("offline") || j2534_err.contains("PassThru"),
        "unexpected j2534 error: {j2534_err}"
    );

    let adx_err = mgr
        .connect("adx_serial", None)
        .await
        .expect_err("adx_serial without loaded ADX must report missing definition");
    assert!(
        adx_err.contains(".adx"),
        "unexpected adx_serial error: {adx_err}"
    );

    let unknown_err = mgr
        .connect("unknown_proto", None)
        .await
        .expect_err("unknown driver must error");
    assert!(unknown_err.contains("Unknown hardware telemetry driver"));

    for known in ["obd2:auto", "ini_serial"] {
        if let Err(err) = mgr.connect(known, None).await {
            assert!(
                !err.contains("Unknown hardware telemetry driver"),
                "driver '{known}' should be recognized, got: {err}"
            );
        }
    }
}
