use async_trait::async_trait;
use kivi_core::ingest::ingest_binary;
use kivi_core::types::{DType, Endian};
use kivi_defs::model::{AxisDef, AxisSource, MapDef, Scaling};
use kivi_protocol::datalogger::{DatalogSession, PlaybackState, SessionMetadata};
use kivi_protocol::driver::{DriverDescriptor, EcuDriver, TelemetrySource};
use kivi_protocol::errors::ProtocolError;
use kivi_protocol::model::{ConnectionState, EcuIdentity, TelemetryFrame};
use kivituner::commands::{
    get_workspace_safety_overview_inner, load_bin_data_inner, lock_or_err,
};
use kivituner::datalog_manager::DatalogManager;
use kivituner::telemetry_manager::TelemetryManager;
use kivituner::AppState;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{broadcast, Notify};

struct BarrierTestDriver {
    id: String,
    identity: EcuIdentity,
    state: Mutex<ConnectionState>,
    tx: broadcast::Sender<TelemetryFrame>,
    connect_entered: Arc<Notify>,
    allow_connect: Arc<Notify>,
    wait_on_connect: bool,
    disconnect_calls: AtomicUsize,
}

impl BarrierTestDriver {
    fn new(id: &str, wait_on_connect: bool) -> Self {
        let (tx, _) = broadcast::channel(64);
        Self {
            id: id.to_string(),
            identity: EcuIdentity {
                ecu_id: id.to_string(),
                vin: None,
                software_version: "1.0.0".to_string(),
                hardware_version: "BENCH".to_string(),
                protocol_name: "TEST".to_string(),
                is_simulated: true,
            },
            state: Mutex::new(ConnectionState::Disconnected),
            tx,
            connect_entered: Arc::new(Notify::new()),
            allow_connect: Arc::new(Notify::new()),
            wait_on_connect,
            disconnect_calls: AtomicUsize::new(0),
        }
    }

    fn send_frame(&self, seq: u64) {
        let frame = TelemetryFrame {
            timestamp_ms: seq * 20,
            sequence: seq,
            rpm: 3000.0,
            ..TelemetryFrame::default()
        };
        let _ = self.tx.send(frame);
    }

    fn disconnect_calls(&self) -> usize {
        self.disconnect_calls.load(Ordering::Acquire)
    }
}

#[async_trait]
impl EcuDriver for BarrierTestDriver {
    fn descriptor(&self) -> DriverDescriptor {
        DriverDescriptor {
            id: self.id.clone(),
            name: format!("Test Driver {}", self.id),
            is_simulator: true,
        }
    }

    async fn connect(&self) -> Result<EcuIdentity, ProtocolError> {
        *self.state.lock().unwrap() = ConnectionState::Connecting { attempt: 1 };
        if self.wait_on_connect {
            self.connect_entered.notify_waiters();
            self.allow_connect.notified().await;
        }
        *self.state.lock().unwrap() = ConnectionState::Connected {
            identity: self.identity.clone(),
        };
        Ok(self.identity.clone())
    }

    async fn disconnect(&self) -> Result<(), ProtocolError> {
        self.disconnect_calls.fetch_add(1, Ordering::AcqRel);
        *self.state.lock().unwrap() = ConnectionState::Disconnected;
        Ok(())
    }

    fn connection_state(&self) -> ConnectionState {
        self.state.lock().unwrap().clone()
    }
}

impl TelemetrySource for BarrierTestDriver {
    fn subscribe_telemetry(&self) -> broadcast::Receiver<TelemetryFrame> {
        self.tx.subscribe()
    }
}

fn sample_datalog_csv(rows: usize) -> String {
    let mut meta = SessionMetadata::new("race-test", "2026-01-01T00:00:00Z");
    meta.total_samples_recorded = rows;
    meta.notes = "concurrency test".to_string();
    let frames: Vec<TelemetryFrame> = (0..rows)
        .map(|i| TelemetryFrame {
            timestamp_ms: (i as u64) * 50,
            sequence: i as u64,
            rpm: 2500.0,
            tps: 30.0,
            map_kpa: 65.0,
            ect_c: 85.0,
            iat_c: 28.0,
            battery_volts: 13.9,
            ignition_advance_deg: 22.0,
            injector_pulse_width_ms: 4.2,
            afr: 14.2,
            speed_kph: 60.0,
            gear: 3,
            ..TelemetryFrame::default()
        })
        .collect();
    DatalogSession::new(meta, frames).to_csv().unwrap()
}

fn build_smooth_rom(size: usize, table_offset: usize, axis_offset: usize) -> Vec<u8> {
    let mut rom = vec![0x00u8; size];
    for t in 0..4usize {
        let base = table_offset + t * 0x100;
        for r in 0..8usize {
            for c in 0..8usize {
                let off = base + (r * 8 + c) * 2;
                let val = (800 + t * 120 + r * 90 + c * 65) as u16;
                rom[off..off + 2].copy_from_slice(&val.to_le_bytes());
            }
        }
    }
    for i in 0..8usize {
        let xoff = axis_offset + i * 2;
        let xval = (1000 + i * 500) as u16;
        rom[xoff..xoff + 2].copy_from_slice(&xval.to_le_bytes());

        let yoff = axis_offset + 16 + i * 2;
        let yval = (20 + i * 15) as u16;
        rom[yoff..yoff + 2].copy_from_slice(&yval.to_le_bytes());
    }
    rom
}

fn make_smooth_maps(table_offset: usize, axis_offset: usize) -> Vec<MapDef> {
    (0..4usize)
        .map(|t| MapDef {
            id: format!("tbl-{t}"),
            name: format!("Table {t}"),
            category: "Fuel".to_string(),
            address: table_offset + t * 0x100,
            rows: 8,
            cols: 8,
            dtype: DType::U16,
            endian: Endian::Little,
            scaling: Scaling {
                equation: "X * 0.1".to_string(),
                unit: "ms".to_string(),
                decimals: 1,
            },
            x_axis: Some(AxisDef {
                address: axis_offset,
                length: 8,
                dtype: DType::U16,
                endian: Endian::Little,
                source: AxisSource::InternalPure,
                ..Default::default()
            }),
            y_axis: Some(AxisDef {
                address: axis_offset + 16,
                length: 8,
                dtype: DType::U16,
                endian: Endian::Little,
                source: AxisSource::InternalPure,
                ..Default::default()
            }),
            ..Default::default()
        })
        .collect()
}

#[tokio::test]
async fn stale_playback_epoch_never_leaves_playing_task_after_unload() {
    let mgr = Arc::new(DatalogManager::new());
    let gen_before = mgr.playback_generation();
    let gen_bumped = mgr.bump_playback_generation();
    assert!(gen_bumped > gen_before);
    assert_eq!(mgr.playback_generation(), gen_bumped);

    let csv = sample_datalog_csv(25);
    for _ in 0..30 {
        mgr.load_playback(&csv, None).await.unwrap();
        let m_play = Arc::clone(&mgr);
        let m_unload = Arc::clone(&mgr);
        let h_play = tokio::spawn(async move {
            let _ = m_play.start_playback(None).await;
        });
        let h_unload = tokio::spawn(async move {
            tokio::task::yield_now().await;
            m_unload.unload_playback().await.unwrap();
        });
        h_play.await.unwrap();
        h_unload.await.unwrap();

        let status = mgr.get_playback_status().await;
        assert_eq!(status.state, PlaybackState::Stopped);
        assert_eq!(status.total_samples, 0);
        assert!(mgr.start_playback(None).await.is_err());
    }

    // Bumping generation externally while playing leaves no orphaned playing epoch after stop.
    mgr.load_playback(&csv, None).await.unwrap();
    mgr.start_playback(None).await.unwrap();
    let playing_gen = mgr.playback_generation();
    assert!(playing_gen > gen_bumped);
    mgr.bump_playback_generation();
    tokio::time::sleep(Duration::from_millis(65)).await;
    mgr.unload_playback().await.unwrap();
    assert_eq!(mgr.get_playback_status().await.state, PlaybackState::Stopped);
}

#[tokio::test]
async fn datalog_lock_hierarchy_concurrent_ops_never_deadlock() {
    let mgr = Arc::new(DatalogManager::new());
    let csv = sample_datalog_csv(15);
    mgr.import_csv(&csv, None).await.unwrap();
    mgr.load_playback(&csv, None).await.unwrap();

    let run = async {
        let mut handles = Vec::new();
        for i in 0..24 {
            let m = Arc::clone(&mgr);
            let c = csv.clone();
            handles.push(tokio::spawn(async move {
                for step in 0..8 {
                    match (i + step) % 6 {
                        0 => {
                            let _ = m.import_csv(&c, None).await;
                        }
                        1 => {
                            let _ = m.get_frames_snapshot().await;
                        }
                        2 => {
                            let _ = m.export_csv().await;
                        }
                        3 => {
                            let _ = m.export_xdl().await;
                        }
                        4 => {
                            let _ = m.get_recorder_status().await;
                        }
                        _ => {
                            let _ = m.load_playback(&c, None).await;
                        }
                    }
                    tokio::task::yield_now().await;
                }
            }));
        }
        for h in handles {
            h.await.unwrap();
        }
    };

    tokio::time::timeout(Duration::from_secs(5), run)
        .await
        .expect("DatalogManager concurrent operations timed out (possible lock inversion deadlock)");
}

#[tokio::test]
async fn telemetry_disconnect_bumps_generation_and_clears_forward_task() {
    let tm = TelemetryManager::new();
    let g1 = tm.current_connection_gen();
    tm.disconnect(None).await.unwrap();
    assert!(tm.current_connection_gen() > g1);
    assert_eq!(tm.get_status().await, ConnectionState::Disconnected);
    assert!(tm.get_latest_frame().await.is_none());
}

#[tokio::test]
async fn connect_driver_superseded_by_disconnect_never_connects_or_clobbers_next_session() {
    let tm = Arc::new(TelemetryManager::new());
    let drv1 = Arc::new(BarrierTestDriver::new("DRV-1", true));
    let entered1 = Arc::clone(&drv1.connect_entered);
    let allow1 = Arc::clone(&drv1.allow_connect);

    let tm1 = Arc::clone(&tm);
    let d1 = Arc::clone(&drv1);
    let handle1 = tokio::spawn(async move { tm1.connect_driver(d1, None).await });

    entered1.notified().await;
    let gen_during_connect1 = tm.current_connection_gen();
    assert!(matches!(
        tm.get_status().await,
        ConnectionState::Connecting { .. }
    ));

    // Supersede in-flight connection with disconnect.
    tm.disconnect(None).await.unwrap();
    assert!(tm.current_connection_gen() > gen_during_connect1);
    assert_eq!(tm.get_status().await, ConnectionState::Disconnected);

    // Start a second blocked connection BEFORE drv1 completes to ensure drv1 does not clobber connecting=true.
    let drv2 = Arc::new(BarrierTestDriver::new("DRV-2", true));
    let entered2 = Arc::clone(&drv2.connect_entered);
    let allow2 = Arc::clone(&drv2.allow_connect);
    let tm2 = Arc::clone(&tm);
    let d2 = Arc::clone(&drv2);
    let handle2 = tokio::spawn(async move { tm2.connect_driver(d2, None).await });

    entered2.notified().await;

    // Release drv1; it must abort as superseded and leave drv2's connecting state intact.
    allow1.notify_waiters();
    let res1 = handle1.await.unwrap();
    assert!(res1.is_err(), "superseded drv1 unexpectedly succeeded");
    assert!(drv1.disconnect_calls() >= 1);

    // A third concurrent connect attempt must still be rejected while drv2 is connecting.
    let drv3 = Arc::new(BarrierTestDriver::new("DRV-3", false));
    let res3 = tm.connect_driver(drv3, None).await;
    assert!(
        res3.is_err(),
        "stale drv1 must not clear connecting flag of active drv2 attempt"
    );

    allow2.notify_waiters();
    let res2 = handle2.await.unwrap().expect("drv2 should connect cleanly");
    assert_eq!(res2.ecu_id, "DRV-2");
    match tm.get_status().await {
        ConnectionState::Connected { identity } => assert_eq!(identity.ecu_id, "DRV-2"),
        other => panic!("expected DRV-2 connected, got {other:?}"),
    }

    tm.disconnect(None).await.unwrap();
    assert_eq!(tm.get_status().await, ConnectionState::Disconnected);
}

#[tokio::test]
async fn concurrent_connect_disconnect_storm_leaves_no_orphan_forward_task() {
    let tm = Arc::new(TelemetryManager::new());

    for iter in 0..40u64 {
        let drv = Arc::new(BarrierTestDriver::new(&format!("STORM-{iter}"), false));
        drv.send_frame(iter + 1);

        let tm_c = Arc::clone(&tm);
        let d_c = Arc::clone(&drv);
        let c_task = tokio::spawn(async move { tm_c.connect_driver(d_c, None).await });

        let tm_d = Arc::clone(&tm);
        let d_task = tokio::spawn(async move {
            if iter % 2 == 0 {
                tokio::task::yield_now().await;
            }
            tm_d.disconnect(None).await
        });

        let _ = c_task.await.unwrap();
        d_task.await.unwrap().unwrap();
        tm.disconnect(None).await.unwrap();

        assert_eq!(tm.get_status().await, ConnectionState::Disconnected);
        assert!(tm.get_latest_frame().await.is_none());

        // Emitting on the superseded driver after disconnect must never populate latest_frame.
        drv.send_frame(10_000 + iter);
        tokio::task::yield_now().await;
        assert!(
            tm.get_latest_frame().await.is_none(),
            "orphaned forward_task updated latest_frame after disconnect on iter {iter}"
        );
    }
}

#[tokio::test]
async fn safety_overview_snapshot_matches_revisions_and_evaluated_state_atomically() {
    let state = Arc::new(AppState::default());
    let rom_8k = build_smooth_rom(8192, 0x200, 0x1000);
    let maps_4 = make_smooth_maps(0x200, 0x1000);
    let rom_16k = vec![0xFFu8; 16384];

    load_bin_data_inner(&rom_8k, &state).unwrap();
    {
        let mut maps_guard = lock_or_err(&state.maps, "maps").unwrap();
        *maps_guard = maps_4.clone();
        state.bump_both();
    }

    let mem_8k = ingest_binary(&rom_8k).unwrap();
    let mem_16k = ingest_binary(&rom_16k).unwrap();

    let writer_state = Arc::clone(&state);
    let writer = tokio::spawn(async move {
        for step in 0..300usize {
            {
                let mut mem_guard = lock_or_err(&writer_state.memory, "memory").unwrap();
                let mut maps_guard = lock_or_err(&writer_state.maps, "maps").unwrap();
                let mut xdf_guard =
                    lock_or_err(&writer_state.xdf_definitions, "xdf_definitions").unwrap();
                let rev = writer_state.bump_both();
                if rev.rom_revision % 2 == 0 {
                    *mem_guard = Some(mem_16k.clone());
                    *maps_guard = Vec::new();
                } else {
                    *mem_guard = Some(mem_8k.clone());
                    *maps_guard = maps_4.clone();
                }
                *xdf_guard = None;
            }
            if step % 4 == 0 {
                tokio::task::yield_now().await;
            }
        }
    });

    let reader_state = Arc::clone(&state);
    let reader = tokio::spawn(async move {
        let mut last_ws_rev = 0u64;
        for _ in 0..300 {
            let overview = get_workspace_safety_overview_inner(&reader_state).unwrap();
            assert!(overview.revisions.workspace_revision >= last_ws_rev);
            last_ws_rev = overview.revisions.workspace_revision;

            let mem_map = overview
                .memory_map
                .expect("ROM is always loaded during test");
            let verdict = overview
                .verification
                .expect("verification must be present when ROM is loaded");

            if overview.revisions.rom_revision % 2 == 1 {
                assert_eq!(mem_map.rom_size, 8192);
                assert_eq!(verdict.tables_total, 4);
                assert!(mem_map.calibration_bytes > 0);
            } else {
                assert_eq!(mem_map.rom_size, 16384);
                assert_eq!(verdict.tables_total, 0);
                assert_eq!(mem_map.calibration_bytes, 0);
            }
            tokio::task::yield_now().await;
        }
    });

    writer.await.unwrap();
    reader.await.unwrap();
}
