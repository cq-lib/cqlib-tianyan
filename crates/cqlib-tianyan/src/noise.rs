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

//! Structured noise model definitions for the Tianyan noisy simulator (`tianyan_swn`).
//!
//! [`TianyanNoiseModel`] models the noise parameters accepted by the Tianyan
//! quantum cloud platform's density-matrix noisy simulator (`tianyan_swn`).
//! It is intentionally distinct from [`cqlib_core::device::NoiseModel`] because
//! the Tianyan cloud protocol has platform-specific channel conventions,
//! parameter constraints, and application rules:
//!
//! - Every probability parameter must lie in `[0.0, 1.0]` with **at most 3 decimal places**.
//! - Gate names and Pauli operator strings are normalized to **lowercase** (uppercase
//!   names pass gateway validation but fail at simulator execution time), and `"sdg"` /
//!   `"tdg"` aliases are normalized to QCIS `"sd"` / `"td"`.
//! - Readout confusion matrices are serialized as **JSON 2D arrays** of shape
//!   `2^n × 2^n`, where `n` must match the number of target qubits in the rule,
//!   and each row must sum to `1.0` both in exact milli-units and under strict
//!   IEEE-754 left-fold `f64` summation (matching the Tianyan server's check).
//! - On the wire (`/qccp-quantum/sdk/experiment/submit`), noise definitions are sent
//!   under `"noise"` and application rules under `"nm"`.
//! - `tianyan_swn` requires a non-empty [`TianyanNoiseModel`]; non-noisy backends
//!   reject noise models before any HTTP request is issued.
//!
//! # Example
//!
//! ```rust
//! use cqlib_tianyan::{GateNoise, ReadoutNoise, TianyanNoiseModel};
//!
//! let mut model = TianyanNoiseModel::new();
//! model
//!     .add_gate_noise(GateNoise::bit_flip(0.1)?, ["h", "x"], [0, 1])?
//!     .add_all_qubit_gate_noise(GateNoise::depolarizing(0.05, 2)?, ["cz"])?
//!     .add_readout_noise(ReadoutNoise::single_qubit(0.02, 0.01)?, [0])?;
//!
//! assert_eq!(model.len(), 3);
//! # Ok::<(), cqlib_tianyan::TianyanError>(())
//! ```

use crate::error::TianyanError;
use cqlib_core::circuit::StandardGate;
use cqlib_core::device::ReadoutError;
use serde::Serialize;
use std::collections::HashSet;

/// Machine code of the Tianyan density-matrix noisy simulator.
pub const NOISY_SIMULATOR_CODE: &str = "tianyan_swn";

/// Returns `true` if `device_name` supports [`TianyanNoiseModel`] submissions.
pub fn supports_noise_model(device_name: &str) -> bool {
    device_name == NOISY_SIMULATOR_CODE
}

/// Map a [`StandardGate`] to its canonical lowercase QCIS gate name.
///
/// Mirrors `cqlib_core::ir::qcis::dumps`:
/// - `SDG` / `TDG` map to `"sd"` / `"td"`.
/// - `I` and `GPhase` are rejected because QCIS has no identity or global-phase
///   standard gate (`I` in QCIS is a timed delay instruction).
/// - All other standard gates (including the 9 two-qubit Pauli rotations
///   `PauliRXX..PauliRZZ`) map to their lowercase canonical name.
fn standard_gate_to_qcis_name(gate: StandardGate) -> Result<String, TianyanError> {
    match gate {
        // QCIS uses I exclusively for timed delay and does not support GPhase.
        StandardGate::I => Err(TianyanError::InvalidInput(
            "StandardGate::I has no QCIS identity gate representation; pass \"i\" explicitly if targeting QCIS delay".to_string(),
        )),
        StandardGate::GPhase => Err(TianyanError::InvalidInput(
            "StandardGate::GPhase is not supported by QCIS".to_string(),
        )),
        // QCIS uses SD / TD rather than SDG / TDG.
        StandardGate::SDG => Ok("sd".to_string()),
        StandardGate::TDG => Ok("td".to_string()),
        other => Ok(other.name().to_ascii_lowercase()),
    }
}

/// Return the known qubit arity of a normalized (lowercase, post-alias) QCIS gate
/// name, or `None` for custom/platform-specific gates not in [`StandardGate`].
fn known_gate_arity(normalized_gate: &str) -> Option<u8> {
    match normalized_gate {
        // QCIS-specific 1-qubit names / aliases not parsed by StandardGate::from_name.
        "sd" | "td" | "p" | "i" => Some(1),
        other => StandardGate::from_name(other).map(|gate| gate.num_qubits() as u8),
    }
}

/// Convert a gate identifier (string or [`StandardGate`]) into a QCIS gate name
/// suitable for Tianyan noise application rules.
pub trait IntoGateName {
    /// Convert into a QCIS gate name string (case and alias normalization happen
    /// during validation). Returns an error for [`StandardGate`] variants that have
    /// no valid QCIS gate representation (such as `I` or `GPhase`).
    fn into_gate_name(self) -> Result<String, TianyanError>;
}

impl IntoGateName for &str {
    fn into_gate_name(self) -> Result<String, TianyanError> {
        Ok(self.to_string())
    }
}

impl IntoGateName for &&str {
    fn into_gate_name(self) -> Result<String, TianyanError> {
        Ok((*self).to_string())
    }
}

impl IntoGateName for String {
    fn into_gate_name(self) -> Result<String, TianyanError> {
        Ok(self)
    }
}

impl IntoGateName for &String {
    fn into_gate_name(self) -> Result<String, TianyanError> {
        Ok(self.clone())
    }
}

impl IntoGateName for StandardGate {
    fn into_gate_name(self) -> Result<String, TianyanError> {
        standard_gate_to_qcis_name(self)
    }
}

impl IntoGateName for &StandardGate {
    fn into_gate_name(self) -> Result<String, TianyanError> {
        (*self).into_gate_name()
    }
}

/// Validate a Tianyan probability value: finite, within `[0.0, 1.0]`, and having
/// at most 3 decimal places. Returns the exact integer value in milli-units (`0..=1000`).
fn validate_prob_3dp(value: f64, context: &str) -> Result<u16, TianyanError> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err(TianyanError::InvalidInput(format!(
            "invalid {context}: {value} (must be finite and in [0.0, 1.0])"
        )));
    }
    // Accept exact 0.0 and -0.0 directly, and reject any non-zero value that
    // would round down to 0 (e.g. 1e-20, 5e-13, 0.0004).
    if value == 0.0 {
        return Ok(0);
    }
    let scaled = value * 1000.0;
    let rounded = scaled.round();
    if rounded == 0.0 {
        return Err(TianyanError::InvalidInput(format!(
            "invalid {context}: {value} (Tianyan platform accepts at most 3 decimal places)"
        )));
    }
    // Use an ULP-scaled tolerance proportional to `scaled` (always >= 1.0 for valid
    // non-zero 3-decimal probabilities) so every exact 3-decimal IEEE-754 float passes
    // while off-grid values like 0.1000000000004 or 1e-20 are strictly rejected.
    let tol = 4.0 * f64::EPSILON * scaled;
    if (scaled - rounded).abs() > tol {
        return Err(TianyanError::InvalidInput(format!(
            "invalid {context}: {value} (Tianyan platform accepts at most 3 decimal places)"
        )));
    }
    Ok(rounded as u16)
}

#[inline]
fn milli_to_f64(milli: u16) -> f64 {
    f64::from(milli) / 1000.0
}

fn normalize_gates<G, I>(gates: I) -> Result<Vec<String>, TianyanError>
where
    I: IntoIterator<Item = G>,
    G: IntoGateName,
{
    let mut normalized = Vec::new();
    let mut seen = HashSet::new();
    for gate in gates {
        let raw = gate.into_gate_name()?;
        let trimmed = raw.trim().to_ascii_lowercase();
        if trimmed.is_empty() {
            return Err(TianyanError::InvalidInput(
                "gate name in noise rule must not be empty".to_string(),
            ));
        }
        if !trimmed
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            return Err(TianyanError::InvalidInput(format!(
                "invalid gate name '{trimmed}' in noise rule"
            )));
        }
        // Keep explicit string "i" for QCIS delay; canonicalize all recognized
        // StandardGate names and aliases (e.g. SDG->sd, TDG->td, RXX/PAULI_RXX->paulirxx)
        // through the same QCIS mapping used for StandardGate values.
        let name = if trimmed == "i" {
            trimmed
        } else if let Some(std_gate) = StandardGate::from_name(&trimmed) {
            standard_gate_to_qcis_name(std_gate)?
        } else {
            trimmed
        };
        if seen.insert(name.clone()) {
            normalized.push(name);
        }
    }
    if normalized.is_empty() {
        return Err(TianyanError::InvalidInput(
            "noise rule gate list must not be empty".to_string(),
        ));
    }
    Ok(normalized)
}

fn validate_qubits<Q>(qubits: Q, context: &str) -> Result<Vec<u32>, TianyanError>
where
    Q: IntoIterator<Item = u32>,
{
    let mut list = Vec::new();
    let mut seen = HashSet::new();
    for q in qubits {
        if !seen.insert(q) {
            return Err(TianyanError::InvalidInput(format!(
                "duplicate qubit {q} in {context}"
            )));
        }
        list.push(q);
    }
    if list.is_empty() {
        return Err(TianyanError::InvalidInput(format!(
            "{context} qubit list must not be empty"
        )));
    }
    Ok(list)
}

fn validate_gate_noise_compatibility(
    noise: &GateNoise,
    gates: &[String],
    qubits: Option<&[u32]>,
) -> Result<(), TianyanError> {
    if noise.num_qubits() == 2 {
        for gate in gates {
            if let Some(arity) = known_gate_arity(gate) {
                if arity != 2 {
                    return Err(TianyanError::InvalidInput(format!(
                        "2-qubit noise channel cannot be applied to {arity}-qubit gate '{gate}'"
                    )));
                }
            }
        }
        if let Some(qs) = qubits {
            if qs.len() < 2 {
                return Err(TianyanError::InvalidInput(format!(
                    "2-qubit gate noise rule requires at least 2 target qubits, got {}",
                    qs.len()
                )));
            }
        }
    }
    Ok(())
}

/// Gate-attached quantum noise channels supported by the Tianyan `tianyan_swn` simulator.
///
/// These channels are applied via gate rules (`add_type = 0` or `add_type = 1`)
/// using [`TianyanNoiseModel::add_gate_noise`] or
/// [`TianyanNoiseModel::add_all_qubit_gate_noise`].
///
/// All probability parameters must be in `[0.0, 1.0]` with at most 3 decimal places.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum GateNoise {
    /// Bit-flip channel with flip probability `prob`:
    /// `E_0 = sqrt(1 - p) I`, `E_1 = sqrt(p) X`.
    BitFlip { prob: f64 },

    /// Phase-flip channel with flip probability `prob`:
    /// `E_0 = sqrt(1 - p) I`, `E_1 = sqrt(p) Z`.
    PhaseFlip { prob: f64 },

    /// Bit-phase-flip channel with flip probability `prob`:
    /// `E_0 = sqrt(1 - p) I`, `E_1 = sqrt(p) Y`.
    PhaseBitFlip { prob: f64 },

    /// Depolarizing channel for 1 or 2 qubits (`num_qubits` in `{1, 2}`).
    ///
    /// Uses the Tianyan / Qiskit parameterization where `prob = 1.0` maps any
    /// input state to the maximally mixed state:
    /// - Single-qubit: `sqrt(1 - 3p/4) I`, `(sqrt(p)/2) {X, Y, Z}`.
    /// - Two-qubit: `sqrt(1 - 15p/16) II`, `(sqrt(p)/4)` for each of the 15
    ///   non-identity two-qubit Pauli operators.
    Depolarizing { prob: f64, num_qubits: u8 },

    /// General 1- or 2-qubit Pauli channel (`num_qubits` in `{1, 2}`).
    ///
    /// Each entry `(op, prob)` specifies a lowercase Pauli string of length
    /// `num_qubits` (characters from `i`, `x`, `y`, `z`) and its probability.
    /// Probabilities must each have at most 3 decimal places and sum to `1.0`.
    Pauli {
        num_qubits: u8,
        ops: Vec<(String, f64)>,
    },

    /// Combined generalized amplitude damping and phase damping channel.
    ///
    /// - `amplitude_prob`: amplitude damping probability in `[0.0, 1.0]`.
    /// - `phase_prob`: standard phase damping parameter `lambda` in `[0.0, 1.0]`
    ///   (off-diagonal coherence decays by `sqrt(1 - lambda)`).
    /// - `dissipation_state`: steady-state excited-state population in `[0.0, 1.0]`
    ///   (`0.0` relaxes toward `|0⟩`, `1.0` relaxes toward `|1⟩`).
    Damping {
        amplitude_prob: f64,
        phase_prob: f64,
        dissipation_state: f64,
    },
}

impl GateNoise {
    /// Construct a validated bit-flip channel (`noise_type = "bitflip"`).
    pub fn bit_flip(prob: f64) -> Result<Self, TianyanError> {
        let m = validate_prob_3dp(prob, "bitflip prob")?;
        Ok(Self::BitFlip {
            prob: milli_to_f64(m),
        })
    }

    /// Construct a validated phase-flip channel (`noise_type = "phaseflip"`).
    pub fn phase_flip(prob: f64) -> Result<Self, TianyanError> {
        let m = validate_prob_3dp(prob, "phaseflip prob")?;
        Ok(Self::PhaseFlip {
            prob: milli_to_f64(m),
        })
    }

    /// Construct a validated bit-phase-flip channel (`noise_type = "phasebitflip"`).
    pub fn phase_bit_flip(prob: f64) -> Result<Self, TianyanError> {
        let m = validate_prob_3dp(prob, "phasebitflip prob")?;
        Ok(Self::PhaseBitFlip {
            prob: milli_to_f64(m),
        })
    }

    /// Construct a validated depolarizing channel (`noise_type = "depolarizing"`).
    ///
    /// `num_qubits` must be `1` or `2`.
    pub fn depolarizing(prob: f64, num_qubits: u8) -> Result<Self, TianyanError> {
        if !matches!(num_qubits, 1 | 2) {
            return Err(TianyanError::InvalidInput(format!(
                "depolarizing num_qubits must be 1 or 2, got {num_qubits}"
            )));
        }
        let m = validate_prob_3dp(prob, "depolarizing prob")?;
        Ok(Self::Depolarizing {
            prob: milli_to_f64(m),
            num_qubits,
        })
    }

    /// Construct a validated general Pauli channel (`noise_type = "pauli"`).
    ///
    /// Operator strings are normalized to lowercase (`"X"` → `"x"`).
    /// Probabilities must each have at most 3 decimal places and sum to `1.0`.
    pub fn pauli<S, I>(num_qubits: u8, ops: I) -> Result<Self, TianyanError>
    where
        I: IntoIterator<Item = (S, f64)>,
        S: AsRef<str>,
    {
        if !matches!(num_qubits, 1 | 2) {
            return Err(TianyanError::InvalidInput(format!(
                "pauli num_qubits must be 1 or 2, got {num_qubits}"
            )));
        }
        let mut normalized_ops = Vec::new();
        let mut seen = HashSet::new();
        let mut sum_milli: u64 = 0;

        for (op, prob) in ops {
            let op_lower = op.as_ref().trim().to_ascii_lowercase();
            if op_lower.len() != num_qubits as usize
                || !op_lower
                    .bytes()
                    .all(|b| matches!(b, b'i' | b'x' | b'y' | b'z'))
            {
                return Err(TianyanError::InvalidInput(format!(
                    "invalid Pauli operator '{}' for num_qubits={num_qubits} (expected length {num_qubits} over i/x/y/z)",
                    op.as_ref()
                )));
            }
            if !seen.insert(op_lower.clone()) {
                return Err(TianyanError::InvalidInput(format!(
                    "duplicate Pauli operator '{op_lower}' in pauli noise"
                )));
            }
            let m = validate_prob_3dp(prob, &format!("pauli probability for '{op_lower}'"))?;
            sum_milli += u64::from(m);
            normalized_ops.push((op_lower, milli_to_f64(m)));
        }

        if normalized_ops.is_empty() {
            return Err(TianyanError::InvalidInput(
                "pauli noise ops must not be empty".to_string(),
            ));
        }
        if sum_milli != 1000 {
            return Err(TianyanError::InvalidInput(format!(
                "pauli probabilities must sum to 1.0, got {}",
                (sum_milli as f64) / 1000.0
            )));
        }

        Ok(Self::Pauli {
            num_qubits,
            ops: normalized_ops,
        })
    }

    /// Construct a validated damping channel (`noise_type = "damping"`).
    pub fn damping(
        amplitude_prob: f64,
        phase_prob: f64,
        dissipation_state: f64,
    ) -> Result<Self, TianyanError> {
        let amp = validate_prob_3dp(amplitude_prob, "damping amplitude_prob")?;
        let phase = validate_prob_3dp(phase_prob, "damping phase_prob")?;
        let diss = validate_prob_3dp(dissipation_state, "damping dissipation_state")?;
        Ok(Self::Damping {
            amplitude_prob: milli_to_f64(amp),
            phase_prob: milli_to_f64(phase),
            dissipation_state: milli_to_f64(diss),
        })
    }

    /// Return the number of qubits this noise channel acts on (`1` or `2`).
    pub fn num_qubits(&self) -> u8 {
        match self {
            Self::BitFlip { .. }
            | Self::PhaseFlip { .. }
            | Self::PhaseBitFlip { .. }
            | Self::Damping { .. } => 1,
            Self::Depolarizing { num_qubits, .. } | Self::Pauli { num_qubits, .. } => *num_qubits,
        }
    }

    /// Validate this channel and return a normalized copy (lowercase Pauli strings
    /// and rounded 3-decimal probabilities).
    pub(crate) fn normalized(&self) -> Result<Self, TianyanError> {
        match self {
            Self::BitFlip { prob } => Self::bit_flip(*prob),
            Self::PhaseFlip { prob } => Self::phase_flip(*prob),
            Self::PhaseBitFlip { prob } => Self::phase_bit_flip(*prob),
            Self::Depolarizing { prob, num_qubits } => Self::depolarizing(*prob, *num_qubits),
            Self::Pauli { num_qubits, ops } => {
                Self::pauli(*num_qubits, ops.iter().map(|(op, p)| (op.as_str(), *p)))
            }
            Self::Damping {
                amplitude_prob,
                phase_prob,
                dissipation_state,
            } => Self::damping(*amplitude_prob, *phase_prob, *dissipation_state),
        }
    }

    /// Validate all parameters of this gate noise channel.
    pub fn validate(&self) -> Result<(), TianyanError> {
        self.normalized().map(|_| ())
    }
}

/// Measurement (readout) confusion-matrix noise for `tianyan_swn` (`noise_type = "readout"`).
///
/// The matrix has shape `2^n × 2^n` (`n >= 1`), where row `i` corresponds to the
/// true computational basis state `i` and column `j` is the probability `P(j | i)`
/// of measuring basis state `j`. For multi-qubit readout noise (`n >= 2`), basis
/// indices follow the order of the `qubits` list supplied to
/// [`TianyanNoiseModel::add_readout_noise`] (`qubits[0]` is MSB, `qubits[n - 1]` is LSB).
///
/// # Tianyan server-side row-sum validation
///
/// The Tianyan gateway checks each row sum with strict IEEE-754 left-fold
/// floating-point equality (`sum == 1.0`). [`ReadoutNoise::from_matrix`] enforces
/// both exact decimal summation (milli-units `== 1000`) and strict IEEE-754
/// left-fold `f64` summation so invalid rows such as `[0.7, 0.1, 0.1, 0.1]`
/// (whose `f64` sum is `0.9999999999999999`) are caught locally before submission.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadoutNoise {
    matrix: Vec<Vec<f64>>,
}

impl ReadoutNoise {
    /// Construct a validated `2^n × 2^n` readout confusion matrix (`n >= 1`).
    ///
    /// Every element must be in `[0.0, 1.0]` with at most 3 decimal places,
    /// and every row must sum to `1.0` both in exact milli-units and under
    /// strict IEEE-754 left-fold `f64` summation.
    pub fn from_matrix(matrix: Vec<Vec<f64>>) -> Result<Self, TianyanError> {
        let dim = matrix.len();
        if dim < 2 || !dim.is_power_of_two() {
            return Err(TianyanError::InvalidInput(format!(
                "readout matrix dimension must be 2^n with n >= 1 (2, 4, 8, ...), got {dim}"
            )));
        }

        let mut normalized = Vec::with_capacity(dim);
        for (r, row) in matrix.into_iter().enumerate() {
            if row.len() != dim {
                return Err(TianyanError::InvalidInput(format!(
                    "readout matrix row {r} has length {}, expected {dim}",
                    row.len()
                )));
            }
            let mut norm_row = Vec::with_capacity(dim);
            let mut sum_milli: u64 = 0;
            for (c, val) in row.into_iter().enumerate() {
                let m = validate_prob_3dp(val, &format!("readout matrix[{r}][{c}]"))?;
                sum_milli += u64::from(m);
                norm_row.push(milli_to_f64(m));
            }
            if sum_milli != 1000 {
                return Err(TianyanError::InvalidInput(format!(
                    "readout matrix row {r} must sum to 1.0, got {}",
                    (sum_milli as f64) / 1000.0
                )));
            }
            let f64_sum = norm_row.iter().copied().fold(0.0_f64, |acc, v| acc + v);
            if f64_sum != 1.0 {
                return Err(TianyanError::InvalidInput(format!(
                    "readout matrix row {r} has IEEE-754 float sum {f64_sum:?} != 1.0; \
                     the Tianyan server requires strict IEEE-754 row sums equal to 1.0"
                )));
            }
            normalized.push(norm_row);
        }

        Ok(Self { matrix: normalized })
    }

    /// Construct a single-qubit (`2 × 2`) readout noise model from asymmetric
    /// error probabilities matching [`cqlib_core::device::ReadoutError`]:
    ///
    /// - `p_0_given_1`: probability `P(0 | 1)` of reading `0` when state is `|1⟩`.
    /// - `p_1_given_0`: probability `P(1 | 0)` of reading `1` when state is `|0⟩`.
    ///
    /// Produces the matrix `[[1 - p_1_given_0, p_1_given_0], [p_0_given_1, 1 - p_0_given_1]]`.
    pub fn single_qubit(p_0_given_1: f64, p_1_given_0: f64) -> Result<Self, TianyanError> {
        let m01 = validate_prob_3dp(p_0_given_1, "readout p_0_given_1")?;
        let m10 = validate_prob_3dp(p_1_given_0, "readout p_1_given_0")?;
        Ok(Self {
            matrix: vec![
                vec![milli_to_f64(1000 - m10), milli_to_f64(m10)],
                vec![milli_to_f64(m01), milli_to_f64(1000 - m01)],
            ],
        })
    }

    /// Return the confusion matrix rows.
    pub fn matrix(&self) -> &[Vec<f64>] {
        &self.matrix
    }

    /// Return the number of qubits `n` covered by this `2^n × 2^n` confusion matrix.
    pub fn num_qubits(&self) -> usize {
        self.matrix.len().trailing_zeros() as usize
    }
}

impl TryFrom<ReadoutError> for ReadoutNoise {
    type Error = TianyanError;

    fn try_from(err: ReadoutError) -> Result<Self, Self::Error> {
        Self::single_qubit(err.p_0_given_1, err.p_1_given_0)
    }
}

/// A single validated noise-plus-application entry inside a [`TianyanNoiseModel`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum NoiseEntry {
    /// `add_type = 0`: apply `noise` to `gates` on specific `qubits`.
    GateOnQubits {
        noise: GateNoise,
        gates: Vec<String>,
        qubits: Vec<u32>,
    },
    /// `add_type = 1`: apply `noise` to `gates` on all qubits.
    GateOnAllQubits {
        noise: GateNoise,
        gates: Vec<String>,
    },
    /// `add_type = 2`: apply readout `noise` to specific `qubits`.
    Readout {
        noise: ReadoutNoise,
        qubits: Vec<u32>,
    },
}

/// Tianyan cloud platform noise model for submitting jobs to `tianyan_swn`.
///
/// Combine gate noise rules (`add_type = 0` / `1`) and readout noise rules
/// (`add_type = 2`) into a single model. Internal noise `id` and rule `noise_id`
/// assignments (including deduplication of identical noise channels) are managed
/// automatically during serialization to the Tianyan `"noise"` and `"nm"` wire fields.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TianyanNoiseModel {
    entries: Vec<NoiseEntry>,
}

impl TianyanNoiseModel {
    /// Create an empty [`TianyanNoiseModel`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Add gate noise applied to `gates` on specific `qubits` (`add_type = 0`).
    ///
    /// Gate names are normalized to lowercase (accepts `&str`, `String`, or
    /// [`StandardGate`]; `"sdg"` / `"tdg"` are mapped to QCIS `"sd"` / `"td"`).
    /// Both `gates` and `qubits` must be non-empty, `qubits` must not contain
    /// duplicates, and 2-qubit channels cannot target known single-qubit gates
    /// or fewer than 2 qubits.
    pub fn add_gate_noise<G, I, Q>(
        &mut self,
        noise: GateNoise,
        gates: I,
        qubits: Q,
    ) -> Result<&mut Self, TianyanError>
    where
        I: IntoIterator<Item = G>,
        G: IntoGateName,
        Q: IntoIterator<Item = u32>,
    {
        let noise = noise.normalized()?;
        let gates = normalize_gates(gates)?;
        let qubits = validate_qubits(qubits, "gate noise rule")?;
        validate_gate_noise_compatibility(&noise, &gates, Some(&qubits))?;
        let key = WireNoiseKey::from_gate(&noise);
        self.ensure_no_duplicate_channel_for_add_type(&key, 0)?;
        self.entries.push(NoiseEntry::GateOnQubits {
            noise,
            gates,
            qubits,
        });
        Ok(self)
    }

    /// Add gate noise applied to `gates` across all qubits (`add_type = 1`).
    ///
    /// Gate names are normalized to lowercase and must be non-empty. 2-qubit
    /// channels cannot target known non-2-qubit gates. Returns an error if
    /// another `add_type = 1` rule already references an identical noise channel.
    pub fn add_all_qubit_gate_noise<G, I>(
        &mut self,
        noise: GateNoise,
        gates: I,
    ) -> Result<&mut Self, TianyanError>
    where
        I: IntoIterator<Item = G>,
        G: IntoGateName,
    {
        let noise = noise.normalized()?;
        let gates = normalize_gates(gates)?;
        validate_gate_noise_compatibility(&noise, &gates, None)?;
        let key = WireNoiseKey::from_gate(&noise);
        self.ensure_no_duplicate_channel_for_add_type(&key, 1)?;
        self.entries
            .push(NoiseEntry::GateOnAllQubits { noise, gates });
        Ok(self)
    }

    /// Add readout confusion-matrix noise on specific `qubits` (`add_type = 2`).
    ///
    /// `qubits` must be non-empty, contain no duplicates, and have length equal
    /// to [`ReadoutNoise::num_qubits`] (`2^len == matrix_dim`), matching the
    /// Tianyan server's strict arity validation.
    ///
    /// Returns an error if another `add_type = 2` rule in this model already
    /// uses an identical confusion matrix (Tianyan rejects both duplicate
    /// `(noise_type, data)` channel definitions and repeated `(noise_id, add_type)`
    /// rules; supply distinct per-qubit readout parameters or a single
    /// `2^n × 2^n` multi-qubit matrix).
    pub fn add_readout_noise<Q>(
        &mut self,
        noise: ReadoutNoise,
        qubits: Q,
    ) -> Result<&mut Self, TianyanError>
    where
        Q: IntoIterator<Item = u32>,
    {
        let qubits = validate_qubits(qubits, "readout noise rule")?;
        let expected = noise.num_qubits();
        if qubits.len() != expected {
            return Err(TianyanError::InvalidInput(format!(
                "readout noise matrix expects {expected} qubit(s) ({}×{}), but rule specified {} qubit(s)",
                noise.matrix.len(),
                noise.matrix.len(),
                qubits.len()
            )));
        }
        let key = WireNoiseKey::Readout(noise.clone());
        self.ensure_no_duplicate_channel_for_add_type(&key, 2)?;
        self.entries.push(NoiseEntry::Readout { noise, qubits });
        Ok(self)
    }

    fn ensure_no_duplicate_channel_for_add_type(
        &self,
        new_key: &WireNoiseKey,
        add_type: u8,
    ) -> Result<(), TianyanError> {
        for existing in &self.entries {
            let (existing_type, existing_key) = match existing {
                NoiseEntry::GateOnQubits { noise, .. } => {
                    (0u8, WireNoiseKey::from_gate(&noise.normalized()?))
                }
                NoiseEntry::GateOnAllQubits { noise, .. } => {
                    (1u8, WireNoiseKey::from_gate(&noise.normalized()?))
                }
                NoiseEntry::Readout { noise, .. } => (2u8, WireNoiseKey::Readout(noise.clone())),
            };
            if existing_type == add_type && &existing_key == new_key {
                return Err(duplicate_channel_rule_error(add_type));
            }
        }
        Ok(())
    }

    /// Returns `true` if no noise rules have been added.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns the number of configured noise rules.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Inspect all configured noise entries in insertion order.
    pub fn entries(&self) -> &[NoiseEntry] {
        &self.entries
    }

    /// Validate that the model is non-empty and every entry is valid.
    pub fn validate(&self) -> Result<(), TianyanError> {
        if self.entries.is_empty() {
            return Err(TianyanError::InvalidInput(
                "TianyanNoiseModel must contain at least one noise rule".to_string(),
            ));
        }
        let mut seen_channel_types: Vec<(WireNoiseKey, u8)> = Vec::new();
        for entry in &self.entries {
            let (key, add_type) = match entry {
                NoiseEntry::GateOnQubits {
                    noise,
                    gates,
                    qubits,
                } => {
                    let norm = noise.normalized()?;
                    let norm_gates = normalize_gates(gates.iter().map(String::as_str))?;
                    let norm_qubits = validate_qubits(qubits.iter().copied(), "gate noise rule")?;
                    validate_gate_noise_compatibility(&norm, &norm_gates, Some(&norm_qubits))?;
                    (WireNoiseKey::from_gate(&norm), 0u8)
                }
                NoiseEntry::GateOnAllQubits { noise, gates } => {
                    let norm = noise.normalized()?;
                    let norm_gates = normalize_gates(gates.iter().map(String::as_str))?;
                    validate_gate_noise_compatibility(&norm, &norm_gates, None)?;
                    (WireNoiseKey::from_gate(&norm), 1u8)
                }
                NoiseEntry::Readout { noise, qubits } => {
                    let validated_qubits =
                        validate_qubits(qubits.iter().copied(), "readout noise rule")?;
                    if validated_qubits.len() != noise.num_qubits() {
                        return Err(TianyanError::InvalidInput(format!(
                            "readout noise matrix expects {} qubit(s), but rule specified {}",
                            noise.num_qubits(),
                            validated_qubits.len()
                        )));
                    }
                    (WireNoiseKey::Readout(noise.clone()), 2u8)
                }
            };
            let bit = 1u8 << add_type;
            if let Some((_, used)) = seen_channel_types
                .iter_mut()
                .find(|(existing_key, _)| existing_key == &key)
            {
                if (*used & bit) != 0 {
                    return Err(duplicate_channel_rule_error(add_type));
                }
                *used |= bit;
            } else {
                seen_channel_types.push((key, bit));
            }
        }
        Ok(())
    }

    /// Build the Tianyan HTTP wire payload (`noise` and `nm` arrays).
    ///
    /// Identical noise channel definitions (including Pauli channels with
    /// reordered `ops`) are deduplicated so `noise` never contains duplicate
    /// `(noise_type, data)` entries, while `validate()` guarantees that no
    /// `(noise_id, add_type)` pair is repeated in `nm`.
    pub(crate) fn to_wire(&self) -> Result<WireNoisePayload, TianyanError> {
        self.validate()?;

        let mut dedup_keys: Vec<WireNoiseKey> = Vec::new();
        let mut noise_items: Vec<WireNoiseItem> = Vec::new();
        let mut rules: Vec<WireNoiseRule> = Vec::with_capacity(self.entries.len());

        let mut intern_channel = |key: WireNoiseKey, body: WireNoiseBody| -> u32 {
            if let Some(pos) = dedup_keys.iter().position(|existing| existing == &key) {
                return pos as u32;
            }
            let id = dedup_keys.len() as u32;
            dedup_keys.push(key);
            noise_items.push(WireNoiseItem { id, body });
            id
        };

        for entry in &self.entries {
            match entry {
                NoiseEntry::GateOnQubits {
                    noise,
                    gates,
                    qubits,
                } => {
                    let norm = noise.normalized()?;
                    let key = WireNoiseKey::from_gate(&norm);
                    let body = WireNoiseBody::from(&norm);
                    let noise_id = intern_channel(key, body);
                    rules.push(WireNoiseRule {
                        noise_id,
                        add_type: 0,
                        gates: Some(gates.clone()),
                        qubits: Some(qubits.clone()),
                    });
                }
                NoiseEntry::GateOnAllQubits { noise, gates } => {
                    let norm = noise.normalized()?;
                    let key = WireNoiseKey::from_gate(&norm);
                    let body = WireNoiseBody::from(&norm);
                    let noise_id = intern_channel(key, body);
                    rules.push(WireNoiseRule {
                        noise_id,
                        add_type: 1,
                        gates: Some(gates.clone()),
                        qubits: None,
                    });
                }
                NoiseEntry::Readout { noise, qubits } => {
                    let key = WireNoiseKey::Readout(noise.clone());
                    let body = WireNoiseBody::Readout {
                        prob: noise.matrix.clone(),
                    };
                    let noise_id = intern_channel(key, body);
                    rules.push(WireNoiseRule {
                        noise_id,
                        add_type: 2,
                        gates: None,
                        qubits: Some(qubits.clone()),
                    });
                }
            }
        }

        Ok(WireNoisePayload {
            noise: noise_items,
            nm: rules,
        })
    }

    /// Serialize this noise model to the exact `{"noise": [...], "nm": [...]}` JSON
    /// object sent to the Tianyan submission endpoint. Useful for inspection and debugging.
    pub fn to_wire_json(&self) -> Result<serde_json::Value, TianyanError> {
        let payload = self.to_wire()?;
        serde_json::to_value(&payload).map_err(TianyanError::Json)
    }
}

// ── Wire serialization types ─────────────────────────────────────────────────

#[derive(PartialEq)]
enum WireNoiseKey {
    Gate(GateNoise),
    Readout(ReadoutNoise),
}

impl WireNoiseKey {
    /// Build a canonical deduplication key; Pauli `ops` are sorted by operator
    /// string so equivalent distributions in different order share one `id`.
    fn from_gate(noise: &GateNoise) -> Self {
        match noise {
            GateNoise::Pauli { num_qubits, ops } => {
                let mut sorted = ops.clone();
                sorted.sort_by(|a, b| a.0.cmp(&b.0));
                Self::Gate(GateNoise::Pauli {
                    num_qubits: *num_qubits,
                    ops: sorted,
                })
            }
            other => Self::Gate(other.clone()),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct WireNoisePayload {
    pub(crate) noise: Vec<WireNoiseItem>,
    pub(crate) nm: Vec<WireNoiseRule>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct WireNoiseItem {
    id: u32,
    #[serde(flatten)]
    body: WireNoiseBody,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "noise_type", content = "data")]
enum WireNoiseBody {
    #[serde(rename = "bitflip")]
    BitFlip { prob: f64 },
    #[serde(rename = "phaseflip")]
    PhaseFlip { prob: f64 },
    #[serde(rename = "phasebitflip")]
    PhaseBitFlip { prob: f64 },
    #[serde(rename = "depolarizing")]
    Depolarizing { prob: f64, num_qubits: u8 },
    #[serde(rename = "pauli")]
    Pauli {
        num_qubits: u8,
        ops: Vec<(String, f64)>,
    },
    #[serde(rename = "damping")]
    Damping {
        amplitude_prob: f64,
        phase_prob: f64,
        dissipation_state: f64,
    },
    #[serde(rename = "readout")]
    Readout { prob: Vec<Vec<f64>> },
}

impl From<&GateNoise> for WireNoiseBody {
    fn from(noise: &GateNoise) -> Self {
        match noise {
            GateNoise::BitFlip { prob } => Self::BitFlip { prob: *prob },
            GateNoise::PhaseFlip { prob } => Self::PhaseFlip { prob: *prob },
            GateNoise::PhaseBitFlip { prob } => Self::PhaseBitFlip { prob: *prob },
            GateNoise::Depolarizing { prob, num_qubits } => Self::Depolarizing {
                prob: *prob,
                num_qubits: *num_qubits,
            },
            GateNoise::Pauli { num_qubits, ops } => Self::Pauli {
                num_qubits: *num_qubits,
                ops: ops.clone(),
            },
            GateNoise::Damping {
                amplitude_prob,
                phase_prob,
                dissipation_state,
            } => Self::Damping {
                amplitude_prob: *amplitude_prob,
                phase_prob: *phase_prob,
                dissipation_state: *dissipation_state,
            },
        }
    }
}

fn duplicate_channel_rule_error(add_type: u8) -> TianyanError {
    let detail = match add_type {
        0 => {
            "Tianyan does not allow multiple gate-on-qubits rules (add_type=0) using the same noise channel; combine their gates/qubits into one rule or use distinct channel parameters"
        }
        1 => {
            "Tianyan does not allow multiple all-qubit gate rules (add_type=1) using the same noise channel; combine their gates into one rule or use distinct channel parameters"
        }
        2 => {
            "Tianyan does not allow multiple readout rules (add_type=2) using identical confusion matrices; use distinct per-qubit readout parameters or a single 2^n x 2^n multi-qubit readout matrix"
        }
        _ => "Tianyan does not allow duplicate (noise_id, add_type) rules",
    };
    TianyanError::InvalidInput(detail.to_string())
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct WireNoiseRule {
    noise_id: u32,
    add_type: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    gates: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    qubits: Option<Vec<u32>>,
}

#[cfg(test)]
#[path = "noise_test.rs"]
mod tests;
