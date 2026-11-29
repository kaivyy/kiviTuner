use kivi_flashing::ecu_capabilities::{
    build_ecu_capability_matrix, CapabilityState, ECU_CAPABILITY_DOMAIN_COUNT,
};

#[test]
fn capability_matrix_covers_all_12_domains_without_fake_claims() {
    let matrix = build_ecu_capability_matrix();
    assert!(!matrix.profiles.is_empty());
    for profile in &matrix.profiles {
        assert_eq!(
            profile.domains.len(),
            ECU_CAPABILITY_DOMAIN_COUNT,
            "profile {} must declare all 12 compatibility domains",
            profile.family
        );
        // Hardware flashing domains must NEVER claim verified real-hardware readiness offline
        let flash_dom = profile
            .domains
            .iter()
            .find(|d| d.domain == "flash_read_write")
            .expect("flash_read_write domain");
        assert!(
            matches!(
                flash_dom.state,
                CapabilityState::BlockedHardwareUnavailable
                    | CapabilityState::SimulatedOnly
                    | CapabilityState::Unsupported
            ),
            "flash domain on {} must honestly report hardware block or simulation",
            profile.family
        );
    }
}
