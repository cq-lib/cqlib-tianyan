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

//! Python bindings for [`TianyanNoiseModel`], [`GateNoise`], and [`ReadoutNoise`].
//!
//! Validation errors on noise channel construction and rule attachment raise
//! `ValueError` (following Python and `cqlib.device` conventions). Submission
//! errors on `TianyanBackend.run()` and `TianyanPlatform.submit()` raise
//! `TianyanError`.

use cqlib_tianyan::{GateNoise, ReadoutNoise, TianyanError, TianyanNoiseModel};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

fn map_noise_value_err(err: TianyanError) -> PyErr {
    PyValueError::new_err(err.to_string())
}

fn parse_num_qubits(num_qubits: i64, context: &str) -> PyResult<u8> {
    if !(1..=2).contains(&num_qubits) {
        return Err(PyValueError::new_err(format!(
            "{context} num_qubits must be 1 or 2, got {num_qubits}"
        )));
    }
    Ok(num_qubits as u8)
}

fn parse_qubits(qubits: Vec<i64>, context: &str) -> PyResult<Vec<u32>> {
    qubits
        .into_iter()
        .enumerate()
        .map(|(i, q)| {
            u32::try_from(q).map_err(|_| {
                PyValueError::new_err(format!(
                    "invalid {context} qubit at index {i}: {q} (must be in 0..={})",
                    u32::MAX
                ))
            })
        })
        .collect()
}

/// Gate-attached quantum noise channel for the Tianyan `tianyan_swn` simulator.
///
/// Construct via static factory methods:
/// - `GateNoise.bit_flip(prob)`
/// - `GateNoise.phase_flip(prob)`
/// - `GateNoise.phase_bit_flip(prob)`
/// - `GateNoise.depolarizing(prob, num_qubits=1)`
/// - `GateNoise.pauli(ops, num_qubits=1)`
/// - `GateNoise.damping(amplitude_prob, phase_prob, dissipation_state=0.0)`
#[pyclass(name = "GateNoise", module = "cqlib_tianyan", from_py_object)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyGateNoise {
    pub(crate) inner: GateNoise,
}

impl From<GateNoise> for PyGateNoise {
    fn from(inner: GateNoise) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyGateNoise {
    /// Create a bit-flip noise channel (`noise_type = "bitflip"`).
    ///
    /// `prob` must be in `[0.0, 1.0]` with at most 3 decimal places.
    #[staticmethod]
    fn bit_flip(prob: f64) -> PyResult<Self> {
        GateNoise::bit_flip(prob)
            .map(Self::from)
            .map_err(map_noise_value_err)
    }

    /// Create a phase-flip noise channel (`noise_type = "phaseflip"`).
    ///
    /// `prob` must be in `[0.0, 1.0]` with at most 3 decimal places.
    #[staticmethod]
    fn phase_flip(prob: f64) -> PyResult<Self> {
        GateNoise::phase_flip(prob)
            .map(Self::from)
            .map_err(map_noise_value_err)
    }

    /// Create a bit-phase-flip noise channel (`noise_type = "phasebitflip"`).
    ///
    /// `prob` must be in `[0.0, 1.0]` with at most 3 decimal places.
    #[staticmethod]
    fn phase_bit_flip(prob: f64) -> PyResult<Self> {
        GateNoise::phase_bit_flip(prob)
            .map(Self::from)
            .map_err(map_noise_value_err)
    }

    /// Create a 1- or 2-qubit depolarizing channel (`noise_type = "depolarizing"`).
    ///
    /// Uses the Tianyan / Qiskit convention where `prob = 1.0` maps any state to
    /// the maximally mixed state. `num_qubits` must be `1` or `2` (default: `1`).
    #[staticmethod]
    #[pyo3(
        signature = (prob, num_qubits = 1),
        text_signature = "(prob, num_qubits=1)"
    )]
    fn depolarizing(prob: f64, num_qubits: i64) -> PyResult<Self> {
        let nq = parse_num_qubits(num_qubits, "depolarizing")?;
        GateNoise::depolarizing(prob, nq)
            .map(Self::from)
            .map_err(map_noise_value_err)
    }

    /// Create a 1- or 2-qubit general Pauli channel (`noise_type = "pauli"`).
    ///
    /// `ops` is a sequence of `(pauli_str, prob)` pairs (e.g. `[("x", 0.3), ("i", 0.7)]`).
    /// Operator strings are normalized to lowercase. Probabilities must have at most
    /// 3 decimal places and sum to `1.0`. `num_qubits` must be `1` or `2` (default: `1`).
    #[staticmethod]
    #[pyo3(
        signature = (ops, num_qubits = 1),
        text_signature = "(ops, num_qubits=1)"
    )]
    fn pauli(ops: Vec<(String, f64)>, num_qubits: i64) -> PyResult<Self> {
        let nq = parse_num_qubits(num_qubits, "pauli")?;
        GateNoise::pauli(nq, ops)
            .map(Self::from)
            .map_err(map_noise_value_err)
    }

    /// Create a combined amplitude/phase damping channel (`noise_type = "damping"`).
    ///
    /// All parameters must be in `[0.0, 1.0]` with at most 3 decimal places.
    #[staticmethod]
    #[pyo3(
        signature = (amplitude_prob, phase_prob, dissipation_state = 0.0),
        text_signature = "(amplitude_prob, phase_prob, dissipation_state=0.0)"
    )]
    fn damping(amplitude_prob: f64, phase_prob: f64, dissipation_state: f64) -> PyResult<Self> {
        GateNoise::damping(amplitude_prob, phase_prob, dissipation_state)
            .map(Self::from)
            .map_err(map_noise_value_err)
    }

    /// Return the Tianyan wire `noise_type` identifier string.
    #[getter]
    fn noise_type(&self) -> &'static str {
        match &self.inner {
            GateNoise::BitFlip { .. } => "bitflip",
            GateNoise::PhaseFlip { .. } => "phaseflip",
            GateNoise::PhaseBitFlip { .. } => "phasebitflip",
            GateNoise::Depolarizing { .. } => "depolarizing",
            GateNoise::Pauli { .. } => "pauli",
            GateNoise::Damping { .. } => "damping",
            _ => "unknown",
        }
    }

    fn __copy__(&self) -> Self {
        self.clone()
    }

    #[allow(unused_variables)]
    fn __deepcopy__(&self, memo: &Bound<'_, PyAny>) -> Self {
        self.clone()
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyGateNoise>()
            .map(|o| self.inner == o.inner)
            .unwrap_or(false)
    }

    fn __repr__(&self) -> String {
        match &self.inner {
            GateNoise::BitFlip { prob } => format!("GateNoise.bit_flip({prob})"),
            GateNoise::PhaseFlip { prob } => format!("GateNoise.phase_flip({prob})"),
            GateNoise::PhaseBitFlip { prob } => format!("GateNoise.phase_bit_flip({prob})"),
            GateNoise::Depolarizing { prob, num_qubits } => {
                format!("GateNoise.depolarizing({prob}, num_qubits={num_qubits})")
            }
            GateNoise::Pauli { num_qubits, ops } => {
                format!("GateNoise.pauli({ops:?}, num_qubits={num_qubits})")
            }
            GateNoise::Damping {
                amplitude_prob,
                phase_prob,
                dissipation_state,
            } => format!(
                "GateNoise.damping({amplitude_prob}, {phase_prob}, dissipation_state={dissipation_state})"
            ),
            other => format!("{other:?}"),
        }
    }
}

/// Measurement (readout) confusion-matrix noise for `tianyan_swn` (`noise_type = "readout"`).
///
/// The matrix has shape `2^n × 2^n` (`n >= 1`), where entry `[i][j]` is `P(j | i)`.
#[pyclass(name = "ReadoutNoise", module = "cqlib_tianyan", from_py_object)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyReadoutNoise {
    pub(crate) inner: ReadoutNoise,
}

impl From<ReadoutNoise> for PyReadoutNoise {
    fn from(inner: ReadoutNoise) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyReadoutNoise {
    /// Construct a `2^n × 2^n` readout confusion-matrix noise model.
    #[new]
    fn new(matrix: Vec<Vec<f64>>) -> PyResult<Self> {
        Self::from_matrix(matrix)
    }

    /// Construct a `2^n × 2^n` readout confusion-matrix noise model.
    #[staticmethod]
    fn from_matrix(matrix: Vec<Vec<f64>>) -> PyResult<Self> {
        ReadoutNoise::from_matrix(matrix)
            .map(Self::from)
            .map_err(map_noise_value_err)
    }

    /// Construct a single-qubit (`2 × 2`) readout noise model from asymmetric error rates:
    /// `[[1 - p_1_given_0, p_1_given_0], [p_0_given_1, 1 - p_0_given_1]]`.
    #[staticmethod]
    fn single_qubit(p_0_given_1: f64, p_1_given_0: f64) -> PyResult<Self> {
        ReadoutNoise::single_qubit(p_0_given_1, p_1_given_0)
            .map(Self::from)
            .map_err(map_noise_value_err)
    }

    /// Return a copy of the confusion matrix as a nested Python list.
    #[getter]
    fn matrix(&self) -> Vec<Vec<f64>> {
        self.inner.matrix().to_vec()
    }

    /// Return the number of qubits `n` covered by this `2^n × 2^n` matrix.
    #[getter]
    fn num_qubits(&self) -> usize {
        self.inner.num_qubits()
    }

    fn __copy__(&self) -> Self {
        self.clone()
    }

    #[allow(unused_variables)]
    fn __deepcopy__(&self, memo: &Bound<'_, PyAny>) -> Self {
        self.clone()
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyReadoutNoise>()
            .map(|o| self.inner == o.inner)
            .unwrap_or(false)
    }

    fn __repr__(&self) -> String {
        format!("ReadoutNoise({:?})", self.inner.matrix())
    }
}

/// Tianyan cloud platform noise model for submitting jobs to `tianyan_swn`.
///
/// Distinct from `cqlib.device.NoiseModel`: this type directly models the
/// Tianyan cloud platform's `noise` and `nm` submission protocol and enforces
/// platform constraints (3-decimal probabilities, lowercase gate/Pauli names,
/// JSON 2D readout matrix, and qubit arity matching) before submission.
#[pyclass(name = "TianyanNoiseModel", module = "cqlib_tianyan", from_py_object)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PyTianyanNoiseModel {
    pub(crate) inner: TianyanNoiseModel,
}

impl From<TianyanNoiseModel> for PyTianyanNoiseModel {
    fn from(inner: TianyanNoiseModel) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyTianyanNoiseModel {
    /// Create an empty `TianyanNoiseModel`.
    #[new]
    fn new() -> Self {
        Self {
            inner: TianyanNoiseModel::new(),
        }
    }

    /// Add gate noise targeting specific gates and qubits (`add_type = 0`).
    fn add_gate_noise(
        &mut self,
        noise: PyGateNoise,
        gates: Vec<String>,
        qubits: Vec<i64>,
    ) -> PyResult<()> {
        let qubits = parse_qubits(qubits, "gate noise rule")?;
        self.inner
            .add_gate_noise(noise.inner, gates, qubits)
            .map(|_| ())
            .map_err(map_noise_value_err)
    }

    /// Add gate noise targeting specific gates across all qubits (`add_type = 1`).
    fn add_all_qubit_gate_noise(&mut self, noise: PyGateNoise, gates: Vec<String>) -> PyResult<()> {
        self.inner
            .add_all_qubit_gate_noise(noise.inner, gates)
            .map(|_| ())
            .map_err(map_noise_value_err)
    }

    /// Add readout confusion-matrix noise on specific qubits (`add_type = 2`).
    fn add_readout_noise(&mut self, noise: PyReadoutNoise, qubits: Vec<i64>) -> PyResult<()> {
        let qubits = parse_qubits(qubits, "readout noise rule")?;
        self.inner
            .add_readout_noise(noise.inner, qubits)
            .map(|_| ())
            .map_err(map_noise_value_err)
    }

    /// Return `True` if no noise rules have been added.
    fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Serialise to the exact `{"noise": [...], "nm": [...]}` JSON wire string.
    fn to_json(&self) -> PyResult<String> {
        self.inner
            .to_wire_json()
            .map(|val| val.to_string())
            .map_err(map_noise_value_err)
    }

    /// Serialise to a Python `dict` matching the Tianyan wire payload `{"noise": [...], "nm": [...]}`.
    fn to_dict(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let json_str = self.to_json()?;
        let json_mod = py.import("json")?;
        let obj = json_mod.call_method1("loads", (json_str,))?;
        Ok(obj.unbind())
    }

    fn __len__(&self) -> usize {
        self.inner.len()
    }

    fn __bool__(&self) -> bool {
        !self.inner.is_empty()
    }

    fn __copy__(&self) -> Self {
        self.clone()
    }

    #[allow(unused_variables)]
    fn __deepcopy__(&self, memo: &Bound<'_, PyAny>) -> Self {
        self.clone()
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        other
            .extract::<PyTianyanNoiseModel>()
            .map(|o| self.inner == o.inner)
            .unwrap_or(false)
    }

    fn __repr__(&self) -> String {
        format!("TianyanNoiseModel(rules={})", self.inner.len())
    }
}
