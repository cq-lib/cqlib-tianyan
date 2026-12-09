// This code is part of Cqlib.
//
// (C) Copyright China Telecom Quantum Group 2026
//
// This code is licensed under the Apache License, Version 2.0. You may
// obtain a copy of this license in the LICENSE.txt file in the root directory
// of this source tree or at http://www.apache.org/licenses/LICENSE-2.0.
//
// Any modifications or derivative works of this code must retain this
// copyright notice, and modified files need to carry a notice indicating
// that they have been altered from the originals.

use super::*;
use serde_json::json;

#[test]
fn supports_noise_model_matches_only_tianyan_swn() {
    // Root re-export matches module function
    assert!(crate::supports_noise_model("tianyan_swn"));
    assert!(supports_noise_model("tianyan_swn"));
    assert!(supports_noise_model(NOISY_SIMULATOR_CODE));
    for other in [
        "tianyan_sw",
        "tianyan_s",
        "tianyan_tn",
        "tianyan_sa",
        "tianyan504",
        "tianyan-287",
        "TIANYAN_SWN",
        "",
    ] {
        assert!(!supports_noise_model(other), "unexpected match for {other}");
    }
}

#[test]
fn all_seven_noise_types_serialize_to_exact_tianyan_wire_format() {
    let mut model = TianyanNoiseModel::new();
    model
        .add_gate_noise(GateNoise::bit_flip(0.1).unwrap(), ["H", "X"], [0, 1])
        .unwrap()
        .add_gate_noise(GateNoise::phase_flip(0.025).unwrap(), ["rz"], [0])
        .unwrap()
        .add_all_qubit_gate_noise(GateNoise::phase_bit_flip(0.05).unwrap(), ["y"])
        .unwrap()
        .add_all_qubit_gate_noise(GateNoise::depolarizing(0.2, 2).unwrap(), [StandardGate::CZ])
        .unwrap()
        .add_gate_noise(
            GateNoise::pauli(2, [("XX", 0.3), ("II", 0.7)]).unwrap(),
            ["cz"],
            [0, 1],
        )
        .unwrap()
        .add_gate_noise(
            GateNoise::damping(0.3, 0.4, 0.0).unwrap(),
            [StandardGate::SDG, StandardGate::TDG],
            [1],
        )
        .unwrap()
        .add_readout_noise(
            ReadoutNoise::from_matrix(vec![vec![0.8, 0.2], vec![0.1, 0.9]]).unwrap(),
            [0],
        )
        .unwrap();

    assert_eq!(model.len(), 7);
    assert!(!model.is_empty());

    let wire = model.to_wire_json().unwrap();
    assert_eq!(
        wire,
        json!({
            "noise": [
                {"id": 0, "noise_type": "bitflip", "data": {"prob": 0.1}},
                {"id": 1, "noise_type": "phaseflip", "data": {"prob": 0.025}},
                {"id": 2, "noise_type": "phasebitflip", "data": {"prob": 0.05}},
                {"id": 3, "noise_type": "depolarizing", "data": {"prob": 0.2, "num_qubits": 2}},
                {"id": 4, "noise_type": "pauli", "data": {"num_qubits": 2, "ops": [["xx", 0.3], ["ii", 0.7]]}},
                {"id": 5, "noise_type": "damping", "data": {"amplitude_prob": 0.3, "phase_prob": 0.4, "dissipation_state": 0.0}},
                {"id": 6, "noise_type": "readout", "data": {"prob": [[0.8, 0.2], [0.1, 0.9]]}}
            ],
            "nm": [
                {"noise_id": 0, "add_type": 0, "gates": ["h", "x"], "qubits": [0, 1]},
                {"noise_id": 1, "add_type": 0, "gates": ["rz"], "qubits": [0]},
                {"noise_id": 2, "add_type": 1, "gates": ["y"]},
                {"noise_id": 3, "add_type": 1, "gates": ["cz"]},
                {"noise_id": 4, "add_type": 0, "gates": ["cz"], "qubits": [0, 1]},
                {"noise_id": 5, "add_type": 0, "gates": ["sd", "td"], "qubits": [1]},
                {"noise_id": 6, "add_type": 2, "qubits": [0]}
            ]
        })
    );
}

#[test]
fn identical_channels_are_deduplicated_across_distinct_add_types_only() {
    let mut model = TianyanNoiseModel::new();
    model
        // Same bit_flip across distinct add_types (0 and 1) reuses noise_id 0
        .add_gate_noise(GateNoise::bit_flip(0.1).unwrap(), ["h"], [0])
        .unwrap()
        .add_all_qubit_gate_noise(GateNoise::bit_flip(0.1).unwrap(), ["x"])
        .unwrap()
        // Reordered Pauli across distinct add_types (0 and 1) reuses noise_id 1
        .add_gate_noise(
            GateNoise::pauli(1, [("x", 0.3), ("i", 0.7)]).unwrap(),
            ["h"],
            [0],
        )
        .unwrap()
        .add_all_qubit_gate_noise(
            GateNoise::pauli(1, [("i", 0.7), ("x", 0.3)]).unwrap(),
            ["x"],
        )
        .unwrap()
        // Distinct per-qubit readout matrices on add_type=2 are accepted with distinct noise_ids
        .add_readout_noise(ReadoutNoise::single_qubit(0.1, 0.2).unwrap(), [0])
        .unwrap()
        .add_readout_noise(ReadoutNoise::single_qubit(0.15, 0.2).unwrap(), [1])
        .unwrap();

    let wire = model.to_wire_json().unwrap();
    assert_eq!(wire["noise"].as_array().unwrap().len(), 4);
    assert_eq!(wire["nm"].as_array().unwrap().len(), 6);
    assert_eq!(wire["nm"][0]["noise_id"], 0);
    assert_eq!(wire["nm"][1]["noise_id"], 0);
    // Reordered Pauli ops share noise_id 1 across add_type 0 & 1 and preserve first-inserted order
    assert_eq!(wire["nm"][2]["noise_id"], 1);
    assert_eq!(wire["nm"][3]["noise_id"], 1);
    assert_eq!(wire["noise"][1]["data"]["ops"][0][0], "x");
    assert_eq!(wire["nm"][4]["noise_id"], 2);
    assert_eq!(wire["nm"][5]["noise_id"], 3);

    // Repeating the same channel under the SAME add_type (0, 1, or 2) is rejected up-front
    // because Tianyan rejects both duplicate (noise_type, data) and duplicate (noise_id, add_type).
    let err_t0 = model
        .add_gate_noise(GateNoise::bit_flip(0.1).unwrap(), ["z"], [1])
        .unwrap_err();
    assert!(err_t0.to_string().contains("add_type=0"));

    let err_t1 = model
        .add_all_qubit_gate_noise(GateNoise::bit_flip(0.1).unwrap(), ["z"])
        .unwrap_err();
    assert!(err_t1.to_string().contains("add_type=1"));

    let err_t2 = model
        .add_readout_noise(ReadoutNoise::single_qubit(0.1, 0.2).unwrap(), [2])
        .unwrap_err();
    assert!(err_t2.to_string().contains("add_type=2"));
}

#[test]
fn probability_bounds_and_three_decimal_limit_are_enforced() {
    // Every exact 3-decimal grid value 0.000..=1.000 must be accepted cleanly
    for m in 0..=1000_u16 {
        let p = f64::from(m) / 1000.0;
        assert_eq!(
            validate_prob_3dp(p, "grid").unwrap(),
            m,
            "exact 3-decimal value {p} failed"
        );
    }

    #[allow(clippy::excessive_precision)]
    let near_tenth = 0.10000000000000001_f64;
    for valid in [0.0, -0.0, 0.001, 0.1, near_tenth, 0.125, 0.999, 1.0] {
        assert!(GateNoise::bit_flip(valid).is_ok(), "should accept {valid}");
        assert!(GateNoise::phase_flip(valid).is_ok());
        assert!(GateNoise::phase_bit_flip(valid).is_ok());
        assert!(GateNoise::depolarizing(valid, 1).is_ok());
        assert!(GateNoise::damping(valid, 0.0, 0.0).is_ok());
    }

    // Signed zero normalizes to positive 0.0
    assert_eq!(
        GateNoise::bit_flip(-0.0).unwrap(),
        GateNoise::BitFlip { prob: 0.0 }
    );
    if let GateNoise::BitFlip { prob } = GateNoise::bit_flip(-0.0).unwrap() {
        assert!(prob.is_sign_positive());
    }

    for invalid in [
        -0.001,
        1.001,
        0.1234,
        0.0005,
        0.1004,
        0.1000000000004,
        5e-13,
        1e-20,
        1e-19,
        5e-19,
        f64::MIN_POSITIVE,
        0.9999999999999,
        1.0 / 3.0,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        assert!(
            matches!(
                GateNoise::bit_flip(invalid),
                Err(TianyanError::InvalidInput(_))
            ),
            "bit_flip should reject {invalid}"
        );
        assert!(
            matches!(
                GateNoise::phase_flip(invalid),
                Err(TianyanError::InvalidInput(_))
            ),
            "phase_flip should reject {invalid}"
        );
        assert!(
            matches!(
                GateNoise::phase_bit_flip(invalid),
                Err(TianyanError::InvalidInput(_))
            ),
            "phase_bit_flip should reject {invalid}"
        );
        assert!(
            matches!(
                GateNoise::depolarizing(invalid, 1),
                Err(TianyanError::InvalidInput(_))
            ),
            "depolarizing should reject {invalid}"
        );
        assert!(
            matches!(
                GateNoise::damping(invalid, 0.0, 0.0),
                Err(TianyanError::InvalidInput(_))
            ),
            "damping amp should reject {invalid}"
        );
        assert!(
            matches!(
                GateNoise::damping(0.0, invalid, 0.0),
                Err(TianyanError::InvalidInput(_))
            ),
            "damping phase should reject {invalid}"
        );
        assert!(
            matches!(
                GateNoise::damping(0.0, 0.0, invalid),
                Err(TianyanError::InvalidInput(_))
            ),
            "damping dissipation should reject {invalid}"
        );
    }
}

#[test]
fn depolarizing_validates_num_qubits() {
    assert!(GateNoise::depolarizing(0.5, 1).is_ok());
    assert!(GateNoise::depolarizing(0.5, 2).is_ok());
    assert!(matches!(
        GateNoise::depolarizing(0.5, 0),
        Err(TianyanError::InvalidInput(_))
    ));
    assert!(matches!(
        GateNoise::depolarizing(0.5, 3),
        Err(TianyanError::InvalidInput(_))
    ));
}

#[test]
fn pauli_noise_validates_operators_and_sum() {
    // Valid 1-qubit and 2-qubit with mixed case
    let p1 = GateNoise::pauli(1, [("X", 0.3), ("I", 0.7)]).unwrap();
    assert_eq!(
        p1,
        GateNoise::Pauli {
            num_qubits: 1,
            ops: vec![("x".into(), 0.3), ("i".into(), 0.7)],
        }
    );
    assert!(GateNoise::pauli(2, [("xx", 0.4), ("yz", 0.1), ("ii", 0.5)]).is_ok());

    // Invalid num_qubits
    assert!(GateNoise::pauli(0, [("i", 1.0)]).is_err());
    assert!(GateNoise::pauli(3, [("iii", 1.0)]).is_err());

    // Empty ops
    assert!(GateNoise::pauli::<&str, _>(1, []).is_err());

    // Wrong operator length or invalid character
    assert!(GateNoise::pauli(1, [("xx", 1.0)]).is_err());
    assert!(GateNoise::pauli(2, [("x", 1.0)]).is_err());
    assert!(GateNoise::pauli(1, [("h", 1.0)]).is_err());

    // Duplicate operator (case-insensitive)
    assert!(GateNoise::pauli(1, [("x", 0.4), ("X", 0.6)]).is_err());

    // Sum != 1
    assert!(GateNoise::pauli(1, [("x", 0.3)]).is_err());
    assert!(GateNoise::pauli(1, [("x", 0.6), ("i", 0.5)]).is_err());

    // > 3 decimal places
    assert!(GateNoise::pauli(1, [("x", 0.1234), ("i", 0.8766)]).is_err());
}

#[test]
fn direct_struct_literals_are_validated_and_normalized() {
    let invalid = GateNoise::BitFlip { prob: 0.1234 };
    assert!(invalid.validate().is_err());

    let mut model = TianyanNoiseModel::new();
    assert!(model.add_gate_noise(invalid, ["x"], [0]).is_err());

    // Uppercase Pauli constructed directly is normalized on insertion
    let raw_pauli = GateNoise::Pauli {
        num_qubits: 1,
        ops: vec![("X".into(), 0.3), ("I".into(), 0.7)],
    };
    model.add_gate_noise(raw_pauli, ["X"], [0]).unwrap();
    let wire = model.to_wire_json().unwrap();
    assert_eq!(wire["noise"][0]["data"]["ops"][0][0], "x");
    assert_eq!(wire["nm"][0]["gates"][0], "x");
}

#[test]
fn readout_noise_constructors_and_validation() {
    // Single-qubit helper matches cqlib_core::device::ReadoutError conventions without float drift
    let r1 = ReadoutNoise::single_qubit(0.1, 0.2).unwrap();
    assert_eq!(r1.num_qubits(), 1);
    assert_eq!(r1.matrix(), &[vec![0.8, 0.2], vec![0.1, 0.9]]);

    let from_core = ReadoutNoise::try_from(ReadoutError {
        p_0_given_1: 0.02,
        p_1_given_0: 0.01,
    })
    .unwrap();
    assert_eq!(from_core.matrix(), &[vec![0.99, 0.01], vec![0.02, 0.98]]);

    // 2-qubit 4x4 matrix
    let r2 = ReadoutNoise::from_matrix(vec![
        vec![0.5, 0.25, 0.125, 0.125],
        vec![0.125, 0.5, 0.25, 0.125],
        vec![0.125, 0.125, 0.5, 0.25],
        vec![0.25, 0.125, 0.125, 0.5],
    ])
    .unwrap();
    assert_eq!(r2.num_qubits(), 2);

    // Invalid dimensions
    assert!(ReadoutNoise::from_matrix(vec![]).is_err());
    assert!(ReadoutNoise::from_matrix(vec![vec![1.0]]).is_err());
    assert!(
        ReadoutNoise::from_matrix(vec![
            vec![1.0, 0.0, 0.0],
            vec![0.0, 1.0, 0.0],
            vec![0.0, 0.0, 1.0],
        ])
        .is_err()
    );
    // Non-square
    assert!(ReadoutNoise::from_matrix(vec![vec![0.5, 0.5], vec![1.0]]).is_err());
    // Row sum != 1
    assert!(ReadoutNoise::from_matrix(vec![vec![0.2, 0.7], vec![0.1, 0.9]]).is_err());
    // IEEE-754 left-fold sum != 1.0 (0.7 + 0.1 + 0.1 + 0.1 == 0.9999999999999999)
    let ieee_drift_err = ReadoutNoise::from_matrix(vec![
        vec![0.7, 0.1, 0.1, 0.1],
        vec![0.125, 0.5, 0.25, 0.125],
        vec![0.125, 0.125, 0.5, 0.25],
        vec![0.25, 0.125, 0.125, 0.5],
    ])
    .unwrap_err();
    assert!(ieee_drift_err.to_string().contains("IEEE-754"));
    // > 3 decimals
    assert!(ReadoutNoise::from_matrix(vec![vec![0.8123, 0.1877], vec![0.1, 0.9]]).is_err());
}

#[test]
fn gate_aliases_and_two_qubit_arity_checks_work_consistently() {
    let mut model = TianyanNoiseModel::new();
    let bf = GateNoise::bit_flip(0.1).unwrap();

    // String "SDG"/"TDG" normalize identically to StandardGate::SDG/TDG
    let mut from_str_sdg = TianyanNoiseModel::new();
    from_str_sdg
        .add_gate_noise(bf.clone(), ["SDG", "tdg"], [0])
        .unwrap();
    let mut from_enum_sdg = TianyanNoiseModel::new();
    from_enum_sdg
        .add_gate_noise(bf.clone(), [StandardGate::SDG, StandardGate::TDG], [0])
        .unwrap();
    assert_eq!(from_str_sdg, from_enum_sdg);

    // All 9 two-qubit Pauli rotation gates normalize identically across
    // StandardGate, canonical string, underscore alias, and legacy bare aliases.
    let pauli_rotations: &[(StandardGate, &str, &str, Option<&str>)] = &[
        (StandardGate::PauliRXX, "paulirxx", "PAULI_RXX", Some("RXX")),
        (StandardGate::PauliRXY, "paulirxy", "PAULI_RXY", None),
        (StandardGate::PauliRXZ, "paulirxz", "PAULI_RXZ", None),
        (StandardGate::PauliRYX, "pauliryx", "PAULI_RYX", None),
        (StandardGate::PauliRYY, "pauliryy", "PAULI_RYY", Some("RYY")),
        (StandardGate::PauliRYZ, "pauliryz", "PAULI_RYZ", None),
        (StandardGate::PauliRZX, "paulirzx", "PAULI_RZX", Some("RZX")),
        (StandardGate::PauliRZY, "paulirzy", "PAULI_RZY", None),
        (StandardGate::PauliRZZ, "paulirzz", "PAULI_RZZ", Some("RZZ")),
    ];
    let dp2 = GateNoise::depolarizing(0.1, 2).unwrap();
    for &(gate, expected_qcis, underscore, legacy) in pauli_rotations {
        let mut from_enum = TianyanNoiseModel::new();
        from_enum
            .add_all_qubit_gate_noise(dp2.clone(), [gate])
            .unwrap();
        let mut from_underscore = TianyanNoiseModel::new();
        from_underscore
            .add_all_qubit_gate_noise(dp2.clone(), [underscore])
            .unwrap();
        assert_eq!(from_enum, from_underscore);
        let wire = from_enum.to_wire_json().unwrap();
        assert_eq!(wire["nm"][0]["gates"][0], expected_qcis);

        if let Some(alias) = legacy {
            let mut from_legacy = TianyanNoiseModel::new();
            from_legacy
                .add_all_qubit_gate_noise(dp2.clone(), [alias])
                .unwrap();
            assert_eq!(from_enum, from_legacy);
        }
    }

    // String "RXY" remains the 1-qubit StandardGate::RXY, and explicit "I" remains QCIS delay.
    let mut rxy_and_delay = TianyanNoiseModel::new();
    rxy_and_delay
        .add_all_qubit_gate_noise(bf.clone(), ["RXY", "I"])
        .unwrap();
    assert_eq!(
        rxy_and_delay.to_wire_json().unwrap()["nm"][0]["gates"],
        json!(["rxy", "i"])
    );

    // StandardGate::I and StandardGate::GPhase (and string "gphase") are rejected
    assert!(
        model
            .add_all_qubit_gate_noise(bf.clone(), [StandardGate::I])
            .is_err()
    );
    assert!(
        model
            .add_all_qubit_gate_noise(bf.clone(), [StandardGate::GPhase])
            .is_err()
    );
    assert!(model.add_all_qubit_gate_noise(bf, ["gphase"]).is_err());

    // 2-qubit noise cannot target 1-qubit gates, 3-qubit gates (CCX), or fewer than 2 qubits
    let pauli2 = GateNoise::pauli(2, [("xx", 0.3), ("ii", 0.7)]).unwrap();
    let err_1q = model
        .add_gate_noise(dp2.clone(), ["x"], [0, 1])
        .unwrap_err();
    assert!(err_1q.to_string().contains("1-qubit gate 'x'"));
    assert!(model.add_all_qubit_gate_noise(dp2.clone(), ["h"]).is_err());
    assert!(
        model
            .add_all_qubit_gate_noise(dp2.clone(), ["rxy"])
            .is_err()
    );
    assert!(model.add_all_qubit_gate_noise(dp2.clone(), ["i"]).is_err());

    let err_ccx = model
        .add_gate_noise(dp2.clone(), [StandardGate::CCX], [0, 1, 2])
        .unwrap_err();
    assert!(err_ccx.to_string().contains("3-qubit gate 'ccx'"));
    assert!(
        model
            .add_all_qubit_gate_noise(dp2.clone(), ["CCX"])
            .is_err()
    );
    assert!(
        model
            .add_gate_noise(pauli2.clone(), [StandardGate::CCX], [0, 1, 2])
            .is_err()
    );

    assert!(model.add_gate_noise(dp2.clone(), ["cz"], [0]).is_err());
    assert!(model.add_gate_noise(pauli2, ["cz"], [0]).is_err());
    // 2-qubit noise on 2 or 3 qubits targeting a 2-qubit gate is allowed
    assert!(
        TianyanNoiseModel::new()
            .add_gate_noise(dp2.clone(), ["cz"], [0, 1])
            .is_ok()
    );
    assert!(
        TianyanNoiseModel::new()
            .add_gate_noise(dp2, ["cz"], [0, 1, 2])
            .is_ok()
    );
}

#[test]
fn noise_model_rule_validation_and_gate_deduplication() {
    let mut model = TianyanNoiseModel::new();

    // Empty model fails validation and wire conversion
    assert!(model.is_empty());
    assert!(model.validate().is_err());
    assert!(model.to_wire_json().is_err());

    // Empty / invalid gates
    assert!(
        model
            .add_gate_noise(GateNoise::bit_flip(0.1).unwrap(), Vec::<&str>::new(), [0])
            .is_err()
    );
    assert!(
        model
            .add_all_qubit_gate_noise(GateNoise::bit_flip(0.1).unwrap(), [""])
            .is_err()
    );
    assert!(
        model
            .add_all_qubit_gate_noise(GateNoise::bit_flip(0.1).unwrap(), ["h!"])
            .is_err()
    );

    // Empty / duplicate qubits
    assert!(
        model
            .add_gate_noise(GateNoise::bit_flip(0.1).unwrap(), ["x"], [])
            .is_err()
    );
    assert!(
        model
            .add_gate_noise(GateNoise::bit_flip(0.1).unwrap(), ["x"], [1, 1])
            .is_err()
    );

    // Readout qubit count mismatch & duplicate qubits
    let r1 = ReadoutNoise::single_qubit(0.1, 0.1).unwrap();
    assert!(model.add_readout_noise(r1.clone(), []).is_err());
    assert!(model.add_readout_noise(r1, [0, 1]).is_err());

    let r2 = ReadoutNoise::from_matrix(vec![
        vec![0.5, 0.25, 0.125, 0.125],
        vec![0.125, 0.5, 0.25, 0.125],
        vec![0.125, 0.125, 0.5, 0.25],
        vec![0.25, 0.125, 0.125, 0.5],
    ])
    .unwrap();
    assert!(model.add_readout_noise(r2.clone(), [0]).is_err());
    assert!(model.add_readout_noise(r2.clone(), [0, 0]).is_err());
    model.add_readout_noise(r2, [0, 1]).unwrap();

    // Duplicate gates in one rule are deduplicated preserving order
    model
        .add_gate_noise(GateNoise::bit_flip(0.1).unwrap(), ["H", "x", "h"], [0])
        .unwrap();
    assert_eq!(
        model.entries()[1],
        NoiseEntry::GateOnQubits {
            noise: GateNoise::BitFlip { prob: 0.1 },
            gates: vec!["h".into(), "x".into()],
            qubits: vec![0],
        }
    );
}
