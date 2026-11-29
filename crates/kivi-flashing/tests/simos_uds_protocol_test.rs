use kivi_flashing::module_registry::{
    FlashOperationRequest, ModuleValidationStatus, UnifiedFlashModuleRegistry,
};
use kivi_flashing::simos_uds_protocol::{
    build_simos_transfer_sequence, simulate_simos_virtual_session, SimosVariant,
};

#[test]
fn registry_covers_expanded_powertrain_tcu_and_simos_flow_builds_valid_blocks() {
    let reg = UnifiedFlashModuleRegistry::new_standard_catalog();
    assert!(
        reg.module_count() >= 45,
        "expected >= 45 documented modules, got {}",
        reg.module_count()
    );

    let mg1 = reg
        .get_module_by_kivi_id("kivi_bosch_mg1_md1_service")
        .expect("expected Bosch MG1/MD1 service module");
    assert_eq!(mg1.module_id, 92);
    assert_eq!(
        mg1.validation_status,
        ModuleValidationStatus::BlockedHardwareUnavailable
    );
    assert!(reg
        .validate_operation(92, FlashOperationRequest::DirectRead)
        .is_ok());

    let ford = reg
        .get_module_by_kivi_id("kivi_ford_eecv_pwm")
        .expect("expected Ford EEC-V PWM module");
    assert_eq!(ford.pin11_feps_mv, Some(18_000));

    let payload = vec![0xAAu8; 512];
    let seq = build_simos_transfer_sequence(SimosVariant::Simos18, 0x02, &payload)
        .expect("simos sequence");
    assert!(!seq.frames.is_empty());
    assert_eq!(seq.frames[0], vec![0x10, 0x02]);
    let transferred = simulate_simos_virtual_session(SimosVariant::Simos18, 0x02, &payload)
        .expect("virtual simos session");
    assert!(transferred > 0);
}
