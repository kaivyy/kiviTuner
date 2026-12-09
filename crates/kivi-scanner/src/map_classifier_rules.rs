use super::{
    AxisSelector, ClassificationProposal, ConditionGroup, IdentityRequirement, MapClassifierDb,
    MapCondition, MapRule, RuleGroup, SignatureMatchMode, SignatureSpec, SpecificityTier,
};
use crate::mcu_arch::McuArch as HardwareMcuArch;

impl MapClassifierDb {
    /// Returns a curated starter set of transparent `"Suspected ..."` heuristic rules.
    pub fn builtin_starter_db() -> Self {
        let not_solely_bottom_left = [true, true, true, true, true, true, false, true, true];
        Self {
            schema_version: 1,
            groups: vec![RuleGroup {
                name: "Builtin Generic ECU Heuristics".to_string(),
                preconditions: Vec::new(),
                identity_requirement: IdentityRequirement::StructuralOnly,
                specificity_tier: Some(SpecificityTier::GenericFallback),
                exclusions: Vec::new(),
                rules: vec![
                    MapRule {
                        id: "fuel_pulse_16bit".to_string(),
                        description: "16-bit >=6x6 table with pulse-width magnitude >2000 and >=1000 span".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup { any_of: vec![MapCondition::CellBits(vec![16])] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(6),
                                    max_rows: None,
                                    min_cols: Some(6),
                                    max_cols: None,
                                }],
                            },
                            ConditionGroup {
                                any_of: vec![MapCondition::RawRange {
                                    min_lo: Some(50.0),
                                    min_hi: Some(4000.0),
                                    max_lo: Some(2001.0),
                                    max_hi: Some(12000.0),
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected Fuel / Injection Map".to_string(),
                            category: "Fuel & Injection".to_string(),
                            unit: "ms".to_string(),
                            factor: 0.001,
                            offset: 0.0,
                            decimals: 3,
                            priority: 90,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "throttle_or_high_range_16bit".to_string(),
                        description: "16-bit >=6x6 high-range surface >16000 (throttle target, torque, or 16-bit ratio)".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup { any_of: vec![MapCondition::CellBits(vec![16])] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(6),
                                    max_rows: None,
                                    min_cols: Some(6),
                                    max_cols: None,
                                }],
                            },
                            ConditionGroup {
                                any_of: vec![MapCondition::RawRange {
                                    min_lo: None,
                                    min_hi: Some(2500.0),
                                    max_lo: Some(16001.0),
                                    max_hi: None,
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected Throttle / Torque / Ratio Map".to_string(),
                            category: "Throttle & Torque".to_string(),
                            unit: "raw".to_string(),
                            factor: 1.0,
                            offset: 0.0,
                            decimals: 0,
                            priority: 80,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "ignition_timing_8bit".to_string(),
                        description: "8-bit >=6x6 spark/advance surface excluding bottom-left peak".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup { any_of: vec![MapCondition::CellBits(vec![8])] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(6),
                                    max_rows: None,
                                    min_cols: Some(6),
                                    max_cols: None,
                                }],
                            },
                            ConditionGroup {
                                any_of: vec![MapCondition::RawRange {
                                    min_lo: Some(0.0),
                                    min_hi: Some(80.0),
                                    max_lo: Some(80.0),
                                    max_hi: Some(255.0),
                                }],
                            },
                            ConditionGroup {
                                any_of: vec![MapCondition::MaxPositionMask(not_solely_bottom_left)],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected Ignition / Spark Map".to_string(),
                            category: "Ignition & Timing".to_string(),
                            unit: "deg".to_string(),
                            factor: 0.75,
                            offset: 0.0,
                            decimals: 1,
                            priority: 85,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "rpm_indexed_2d_map".to_string(),
                        description: "2-D calibration table indexed by an attached RPM-scale axis".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup {
                                any_of: vec![
                                    MapCondition::AxisBounds {
                                        axis: AxisSelector::X,
                                        first_min: None,
                                        first_max: None,
                                        last_min: Some(4000.0),
                                        last_max: Some(20000.0),
                                    },
                                    MapCondition::AxisBounds {
                                        axis: AxisSelector::Y,
                                        first_min: None,
                                        first_max: None,
                                        last_min: Some(4000.0),
                                        last_max: Some(20000.0),
                                    },
                                ],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected RPM-Indexed Calibration Map".to_string(),
                            category: "Engine Calibration".to_string(),
                            unit: String::new(),
                            factor: 1.0,
                            offset: 0.0,
                            decimals: 1,
                            priority: 75,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "ve_or_load_surface_16bit".to_string(),
                        description: "16-bit >=8x8 surface in moderate range 300..=2000".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup { any_of: vec![MapCondition::CellBits(vec![16])] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(8),
                                    max_rows: None,
                                    min_cols: Some(8),
                                    max_cols: None,
                                }],
                            },
                            ConditionGroup {
                                any_of: vec![MapCondition::RawRange {
                                    min_lo: None,
                                    min_hi: None,
                                    max_lo: Some(300.0),
                                    max_hi: Some(2000.0),
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected VE / Load / Lambda Surface".to_string(),
                            category: "Airflow & Load".to_string(),
                            unit: "raw".to_string(),
                            factor: 1.0,
                            offset: 0.0,
                            decimals: 1,
                            priority: 65,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "compact_limiter_or_correction_2d".to_string(),
                        description: "Compact 4..6 x 4..8 2-D correction or limiter map".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(4),
                                    max_rows: Some(6),
                                    min_cols: Some(4),
                                    max_cols: Some(8),
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected Correction / Limiter Map".to_string(),
                            category: "Limiters & Corrections".to_string(),
                            unit: String::new(),
                            factor: 1.0,
                            offset: 0.0,
                            decimals: 1,
                            priority: 55,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "calibration_curve_1d".to_string(),
                        description: "1-D lookup curve with at least 8 points".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(true)] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(1),
                                    max_rows: Some(1),
                                    min_cols: Some(8),
                                    max_cols: None,
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected 1-D Calibration / Compensation Curve".to_string(),
                            category: "Curves & Compensation".to_string(),
                            unit: String::new(),
                            factor: 1.0,
                            offset: 0.0,
                            decimals: 1,
                            priority: 50,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "calibration_curve_short_1d".to_string(),
                        description: "Short 3..7 point 1-D compensation or axis-compensation curve".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(true)] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(1),
                                    max_rows: Some(1),
                                    min_cols: Some(3),
                                    max_cols: Some(7),
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected Short 1-D Calibration Curve".to_string(),
                            category: "Curves & Compensation".to_string(),
                            unit: String::new(),
                            factor: 1.0,
                            offset: 0.0,
                            decimals: 1,
                            priority: 45,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "boost_torque_target_16bit".to_string(),
                        description: "High-range 16-bit >=6x6 boost pressure or torque limit surface".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup { any_of: vec![MapCondition::CellBits(vec![16])] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(6),
                                    max_rows: None,
                                    min_cols: Some(6),
                                    max_cols: None,
                                }],
                            },
                            ConditionGroup {
                                any_of: vec![MapCondition::RawRange {
                                    min_lo: Some(4500.0),
                                    min_hi: None,
                                    max_lo: Some(8000.0),
                                    max_hi: None,
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected Torque / Boost Target Map".to_string(),
                            category: "Boost & Torque".to_string(),
                            unit: String::new(),
                            factor: 1.0,
                            offset: 0.0,
                            decimals: 1,
                            priority: 82,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "signed_timing_correction".to_string(),
                        description: "Signed 2-D surface crossing below zero for knock or timing correction".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Signedness { is_signed: true }],
                            },
                            ConditionGroup {
                                any_of: vec![MapCondition::RawRange {
                                    min_lo: Some(-90.0),
                                    min_hi: Some(-1.0),
                                    max_lo: None,
                                    max_hi: Some(256.0),
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected Signed Timing / Correction Map".to_string(),
                            category: "Ignition & Timing".to_string(),
                            unit: "deg".to_string(),
                            factor: 1.0,
                            offset: 0.0,
                            decimals: 1,
                            priority: 88,
                        },
                        ..Default::default()
                    },
                ],
            },
            RuleGroup {
                name: "Suzuki Denso RH850 Heuristics".to_string(),
                preconditions: vec![
                    ConditionGroup {
                        any_of: vec![MapCondition::EcuFamily(vec![
                            "Suzuki Denso RH850".to_string(),
                        ])],
                    },
                    ConditionGroup {
                        any_of: vec![MapCondition::McuArch(vec![HardwareMcuArch::Rh850])],
                    },
                    ConditionGroup {
                        any_of: vec![
                            MapCondition::Signature(SignatureSpec {
                                mode: SignatureMatchMode::AnchoredPrefix,
                                pattern: "32990-".to_string(),
                                ..Default::default()
                            }),
                            MapCondition::Signature(SignatureSpec {
                                mode: SignatureMatchMode::ExactToken,
                                pattern: "ECM-010L0".to_string(),
                                ..Default::default()
                            }),
                        ],
                    },
                ],
                exclusions: vec![ConditionGroup {
                    any_of: vec![MapCondition::EcuFamily(vec![
                        "Suzuki Denso SuperH".to_string(),
                    ])],
                }],
                identity_requirement: IdentityRequirement::FamilyLevel,
                specificity_tier: Some(SpecificityTier::EcuFamily),
                rules: vec![
                    MapRule {
                        id: "suzuki_rh850_iap_fuel".to_string(),
                        description: "Suzuki Denso RH850 50x30 16-bit IAP main fuel table".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup { any_of: vec![MapCondition::CellBits(vec![16])] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(40),
                                    max_rows: Some(56),
                                    min_cols: Some(28),
                                    max_cols: Some(34),
                                }],
                            },
                            ConditionGroup {
                                any_of: vec![MapCondition::RawRange {
                                    min_lo: Some(100.0),
                                    min_hi: Some(1500.0),
                                    max_lo: Some(1000.0),
                                    max_hi: Some(6000.0),
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected Main Fuel (IAP)".to_string(),
                            category: "Fuel & Injection".to_string(),
                            unit: "raw".to_string(),
                            factor: 1.0,
                            offset: 0.0,
                            decimals: 0,
                            priority: 115,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "suzuki_rh850_tps_fuel".to_string(),
                        description: "Suzuki Denso RH850 50x26 16-bit TPS main fuel table".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup { any_of: vec![MapCondition::CellBits(vec![16])] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(40),
                                    max_rows: Some(56),
                                    min_cols: Some(22),
                                    max_cols: Some(27),
                                }],
                            },
                            ConditionGroup {
                                any_of: vec![MapCondition::RawRange {
                                    min_lo: Some(100.0),
                                    min_hi: Some(1500.0),
                                    max_lo: Some(1000.0),
                                    max_hi: Some(6000.0),
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected Main Fuel (TPS)".to_string(),
                            category: "Fuel & Injection".to_string(),
                            unit: "raw".to_string(),
                            factor: 1.0,
                            offset: 0.0,
                            decimals: 0,
                            priority: 114,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "suzuki_rh850_air_charge".to_string(),
                        description: "Suzuki Denso RH850 38x26 16-bit X/32768 air-charge factor table".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup { any_of: vec![MapCondition::CellBits(vec![16])] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(30),
                                    max_rows: Some(44),
                                    min_cols: Some(24),
                                    max_cols: Some(30),
                                }],
                            },
                            ConditionGroup {
                                any_of: vec![MapCondition::RawRange {
                                    min_lo: Some(20000.0),
                                    min_hi: None,
                                    max_lo: Some(30000.0),
                                    max_hi: Some(45000.0),
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected Fuel Air-Charge Factor".to_string(),
                            category: "Fuel & Injection".to_string(),
                            unit: "factor".to_string(),
                            factor: 1.0 / 32768.0,
                            offset: 0.0,
                            decimals: 4,
                            priority: 113,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "suzuki_rh850_etv_tbw".to_string(),
                        description: "Suzuki Denso RH850 39x23 16-bit ETV Throttle-By-Wire target/limit".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup { any_of: vec![MapCondition::CellBits(vec![16])] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(34),
                                    max_rows: Some(44),
                                    min_cols: Some(18),
                                    max_cols: Some(26),
                                }],
                            },
                            ConditionGroup {
                                any_of: vec![MapCondition::RawRange {
                                    min_lo: None,
                                    min_hi: Some(2000.0),
                                    max_lo: Some(12000.0),
                                    max_hi: Some(46000.0),
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected Throttle By Wire (ETV / Limit)".to_string(),
                            category: "Throttle By Wire".to_string(),
                            unit: "%".to_string(),
                            factor: 1.0 / 364.08,
                            offset: 0.0,
                            decimals: 1,
                            priority: 112,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "suzuki_rh850_ign_advance".to_string(),
                        description: "Suzuki Denso RH850 39x23 8-bit ignition advance map ((X-64)*0.3516+7)".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup { any_of: vec![MapCondition::CellBits(vec![8])] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(34),
                                    max_rows: Some(44),
                                    min_cols: Some(18),
                                    max_cols: Some(26),
                                }],
                            },
                            ConditionGroup {
                                any_of: vec![MapCondition::RawRange {
                                    min_lo: Some(20.0),
                                    min_hi: Some(80.0),
                                    max_lo: Some(190.0),
                                    max_hi: Some(255.0),
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected Ignition Advance Timing".to_string(),
                            category: "Ignition & Timing".to_string(),
                            unit: "deg".to_string(),
                            factor: 0.3516,
                            offset: -15.5024,
                            decimals: 1,
                            priority: 112,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "suzuki_rh850_ign_trim".to_string(),
                        description: "Suzuki Denso RH850 39x23 8-bit ignition trim map ((X-64)*0.3516)".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup { any_of: vec![MapCondition::CellBits(vec![8])] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(34),
                                    max_rows: Some(44),
                                    min_cols: Some(18),
                                    max_cols: Some(26),
                                }],
                            },
                            ConditionGroup {
                                any_of: vec![MapCondition::RawRange {
                                    min_lo: None,
                                    min_hi: None,
                                    max_lo: None,
                                    max_hi: Some(190.0),
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected Ignition Trim".to_string(),
                            category: "Ignition & Timing".to_string(),
                            unit: "deg".to_string(),
                            factor: 0.3516,
                            offset: -22.5024,
                            decimals: 1,
                            priority: 108,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "suzuki_rh850_ign_dwell".to_string(),
                        description: "Suzuki Denso RH850 20x9 16-bit ignition dwell table".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup { any_of: vec![MapCondition::CellBits(vec![16])] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(16),
                                    max_rows: Some(24),
                                    min_cols: Some(8),
                                    max_cols: Some(12),
                                }],
                            },
                            ConditionGroup {
                                any_of: vec![MapCondition::RawRange {
                                    min_lo: Some(200.0),
                                    min_hi: Some(1000.0),
                                    max_lo: Some(2500.0),
                                    max_hi: Some(6000.0),
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected Ignition Dwell".to_string(),
                            category: "Ignition & Timing".to_string(),
                            unit: "raw".to_string(),
                            factor: 1.0,
                            offset: 0.0,
                            decimals: 0,
                            priority: 110,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "suzuki_rh850_inj_angle".to_string(),
                        description: "Suzuki Denso RH850 20x10 8-bit injection timing angle table".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup { any_of: vec![MapCondition::CellBits(vec![8])] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(18),
                                    max_rows: Some(24),
                                    min_cols: Some(8),
                                    max_cols: Some(12),
                                }],
                            },
                            ConditionGroup {
                                any_of: vec![MapCondition::RawRange {
                                    min_lo: Some(20.0),
                                    min_hi: None,
                                    max_lo: Some(140.0),
                                    max_hi: None,
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected Injection Timing Angle".to_string(),
                            category: "Fuel & Injection".to_string(),
                            unit: "raw".to_string(),
                            factor: 1.0,
                            offset: 0.0,
                            decimals: 0,
                            priority: 106,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "suzuki_rh850_ho2_zone".to_string(),
                        description: "Suzuki Denso RH850 14x10 8-bit HO2 closed-loop zone switch map".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup { any_of: vec![MapCondition::CellBits(vec![8])] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(12),
                                    max_rows: Some(16),
                                    min_cols: Some(8),
                                    max_cols: Some(12),
                                }],
                            },
                            ConditionGroup {
                                any_of: vec![MapCondition::RawRange {
                                    min_lo: None,
                                    min_hi: None,
                                    max_lo: None,
                                    max_hi: Some(5.0),
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected HO2 Closed-Loop Zone".to_string(),
                            category: "HO2 & Closed Loop".to_string(),
                            unit: "zone".to_string(),
                            factor: 1.0,
                            offset: 0.0,
                            decimals: 0,
                            priority: 105,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "suzuki_rh850_quickshifter".to_string(),
                        description: "Suzuki Denso RH850 7..10 x 12..16 quickshifter / gear table".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup { any_of: vec![MapCondition::CellBits(vec![8, 16])] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(7),
                                    max_rows: Some(10),
                                    min_cols: Some(12),
                                    max_cols: Some(16),
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected Quickshifter / Gear Map".to_string(),
                            category: "Quickshifter & Gear".to_string(),
                            unit: "raw".to_string(),
                            factor: 1.0,
                            offset: 0.0,
                            decimals: 0,
                            priority: 104,
                        },
                        ..Default::default()
                    },
                    MapRule {
                        id: "suzuki_rh850_tc_retard".to_string(),
                        description: "Suzuki Denso RH850 6x10 8-bit traction control ignition retard".to_string(),
                        condition_groups: vec![
                            ConditionGroup { any_of: vec![MapCondition::IsCurve(false)] },
                            ConditionGroup { any_of: vec![MapCondition::CellBits(vec![8])] },
                            ConditionGroup {
                                any_of: vec![MapCondition::Dimensions {
                                    min_rows: Some(5),
                                    max_rows: Some(8),
                                    min_cols: Some(8),
                                    max_cols: Some(12),
                                }],
                            },
                            ConditionGroup {
                                any_of: vec![MapCondition::RawRange {
                                    min_lo: None,
                                    min_hi: None,
                                    max_lo: Some(80.0),
                                    max_hi: Some(230.0),
                                }],
                            },
                        ],
                        proposal: ClassificationProposal {
                            role_name: "Suspected Traction Control Retard".to_string(),
                            category: "Traction Control".to_string(),
                            unit: "deg".to_string(),
                            factor: 0.3516,
                            offset: 0.0,
                            decimals: 1,
                            priority: 103,
                        },
                        ..Default::default()
                    },
                ],
            }],
        }
    }
}
