// This code is part of Cqlib.
//
// (C) Copyright China Telecom Quantum Group 2026
//
// This code is licensed under the Apache License, Version 2.0. You may
// obtain a copy of this license in the LICENSE.txt file in the root directory
// of this source tree or at http://www.apache.org/licenses/LICENSE-2.0.

//! C API for [`TianyanNoiseModel`], [`GateNoise`], [`ReadoutNoise`], and
//! [`SubmitOptions`] used with the Tianyan noisy simulator (`tianyan_swn`).
//!
//! # Memory ownership
//!
//! - Handles returned by `tianyan_gate_noise_*()`, `tianyan_readout_noise_*()`,
//!   and `tianyan_noise_model_new()` transfer ownership to the caller and must
//!   be freed with the corresponding `*_free()` function.
//! - `tianyan_noise_model_add_*()` **borrows** the noise channel pointer
//!   (cloning internally), so callers may reuse a channel across multiple rules
//!   and free it independently.
//! - `TianyanSubmitOptionsC.noise` is likewise borrowed for the duration of the
//!   submission call.

use cqlib_tianyan::{GateNoise, ReadoutNoise, SubmitOptions, TianyanNoiseModel};
use std::os::raw::{c_char, c_int};

use crate::backend::parse_calibration_mode;
use crate::error::{clear_last_error, cstr_to_str, set_last_error, str_to_cstring};

/// Validate that `len` elements of type `T` do not exceed `isize::MAX` bytes
/// (required by `std::slice::from_raw_parts`, pointer `.add()`, and `Vec` allocation).
pub(crate) fn check_slice_len<T>(len: usize, name: &str) -> Result<(), String> {
    let max_len = (isize::MAX as usize)
        .checked_div(std::mem::size_of::<T>())
        .unwrap_or(isize::MAX as usize);
    if len > max_len {
        return Err(format!(
            "{name} length {len} exceeds maximum safe FFI slice size"
        ));
    }
    Ok(())
}

/// Opaque wrapper around [`GateNoise`] for C callers.
pub struct TianyanGateNoiseC(pub(crate) GateNoise);

/// Opaque wrapper around [`ReadoutNoise`] for C callers.
pub struct TianyanReadoutNoiseC(pub(crate) ReadoutNoise);

/// Opaque wrapper around [`TianyanNoiseModel`] for C callers.
pub struct TianyanNoiseModelC(pub(crate) TianyanNoiseModel);

/// Submission options for `tianyan_backend_run_with_options()` and
/// `tianyan_platform_submit_with_options()`.
///
/// Initialise with `tianyan_submit_options_default()`.
#[repr(C)]
pub struct TianyanSubmitOptionsC {
    /// Size of this struct in bytes (`sizeof(TianyanSubmitOptionsC)`), used for
    /// ABI version validation. Set automatically by `tianyan_submit_options_default()`;
    /// `0` is also accepted for zero-initialised v1 structs.
    pub struct_size: usize,
    /// Readout calibration mode: `0 = Auto`, `1 = Enabled`, `2 = Disabled`.
    pub calibration_mode: c_int,
    /// Optional Tianyan noise model (borrowed; `NULL` = no noise).
    /// Required for `tianyan_swn`; rejected on all other backends.
    pub noise: *const TianyanNoiseModelC,
}

/// Return default submission options (`struct_size = sizeof(...)`,
/// `calibration_mode = 0 [Auto]`, `noise = NULL`).
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_submit_options_default() -> TianyanSubmitOptionsC {
    TianyanSubmitOptionsC {
        struct_size: std::mem::size_of::<TianyanSubmitOptionsC>(),
        calibration_mode: 0,
        noise: std::ptr::null(),
    }
}

/// Convert a nullable `*const TianyanSubmitOptionsC` into a Rust [`SubmitOptions`].
pub(crate) fn submit_options_from_c(
    ptr: *const TianyanSubmitOptionsC,
) -> Result<SubmitOptions, String> {
    if ptr.is_null() {
        return Ok(SubmitOptions::default());
    }
    // SAFETY: caller guarantees `ptr` is a valid, non-null `TianyanSubmitOptionsC`.
    let c = unsafe { &*ptr };
    let expected_size = std::mem::size_of::<TianyanSubmitOptionsC>();
    if c.struct_size != 0 && c.struct_size != expected_size {
        return Err(format!(
            "invalid TianyanSubmitOptionsC.struct_size: got {}, expected {expected_size} (initialise with tianyan_submit_options_default())",
            c.struct_size
        ));
    }
    let mode = parse_calibration_mode(c.calibration_mode)?;
    let mut opts = SubmitOptions::new().with_calibration_mode(mode);
    if !c.noise.is_null() {
        // SAFETY: `c.noise` was created by `tianyan_noise_model_new()`.
        let model = unsafe { &*c.noise };
        opts = opts.with_noise(model.0.clone());
    }
    Ok(opts)
}

// ── GateNoise constructors & destructor ──────────────────────────────────────

/// Create a bit-flip gate noise channel (`noise_type = "bitflip"`).
///
/// `prob` must be in `[0.0, 1.0]` with at most 3 decimal places.
/// Returns `NULL` on error; call `tianyan_last_error()` for details.
/// The caller must free the returned handle with `tianyan_gate_noise_free()`.
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_gate_noise_bit_flip(prob: f64) -> *mut TianyanGateNoiseC {
    clear_last_error();
    match GateNoise::bit_flip(prob) {
        Ok(n) => Box::into_raw(Box::new(TianyanGateNoiseC(n))),
        Err(e) => {
            set_last_error(e);
            std::ptr::null_mut()
        }
    }
}

/// Create a phase-flip gate noise channel (`noise_type = "phaseflip"`).
///
/// `prob` must be in `[0.0, 1.0]` with at most 3 decimal places.
/// Returns `NULL` on error; call `tianyan_last_error()` for details.
/// The caller must free the returned handle with `tianyan_gate_noise_free()`.
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_gate_noise_phase_flip(prob: f64) -> *mut TianyanGateNoiseC {
    clear_last_error();
    match GateNoise::phase_flip(prob) {
        Ok(n) => Box::into_raw(Box::new(TianyanGateNoiseC(n))),
        Err(e) => {
            set_last_error(e);
            std::ptr::null_mut()
        }
    }
}

/// Create a bit-phase-flip gate noise channel (`noise_type = "phasebitflip"`).
///
/// `prob` must be in `[0.0, 1.0]` with at most 3 decimal places.
/// Returns `NULL` on error; call `tianyan_last_error()` for details.
/// The caller must free the returned handle with `tianyan_gate_noise_free()`.
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_gate_noise_phase_bit_flip(prob: f64) -> *mut TianyanGateNoiseC {
    clear_last_error();
    match GateNoise::phase_bit_flip(prob) {
        Ok(n) => Box::into_raw(Box::new(TianyanGateNoiseC(n))),
        Err(e) => {
            set_last_error(e);
            std::ptr::null_mut()
        }
    }
}

/// Create a 1- or 2-qubit depolarizing gate noise channel (`noise_type = "depolarizing"`).
///
/// - `prob`: depolarization parameter in `[0.0, 1.0]` with at most 3 decimal places
///   (Tianyan/Qiskit convention: `1.0` maps any state to the maximally mixed state).
/// - `num_qubits`: must be `1` or `2`.
///
/// Returns `NULL` on error; call `tianyan_last_error()` for details.
/// The caller must free the returned handle with `tianyan_gate_noise_free()`.
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_gate_noise_depolarizing(
    prob: f64,
    num_qubits: u8,
) -> *mut TianyanGateNoiseC {
    clear_last_error();
    match GateNoise::depolarizing(prob, num_qubits) {
        Ok(n) => Box::into_raw(Box::new(TianyanGateNoiseC(n))),
        Err(e) => {
            set_last_error(e);
            std::ptr::null_mut()
        }
    }
}

/// Create a 1- or 2-qubit general Pauli gate noise channel (`noise_type = "pauli"`).
///
/// - `num_qubits`: must be `1` or `2`.
/// - `ops`: array of `n_ops` null-terminated Pauli operator strings (e.g. `"x"`, `"ii"`).
///   Strings are normalized to lowercase automatically.
/// - `probs`: parallel array of `n_ops` probabilities (each in `[0.0, 1.0]`, at most
///   3 decimal places, summing to `1.0`).
/// - `n_ops`: number of Pauli terms (must be > 0).
///
/// Returns `NULL` on error; call `tianyan_last_error()` for details.
/// The caller must free the returned handle with `tianyan_gate_noise_free()`.
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_gate_noise_pauli(
    num_qubits: u8,
    ops: *const *const c_char,
    probs: *const f64,
    n_ops: usize,
) -> *mut TianyanGateNoiseC {
    clear_last_error();
    if n_ops == 0 {
        set_last_error("pauli noise ops must not be empty");
        return std::ptr::null_mut();
    }
    if ops.is_null() {
        set_last_error("ops must not be NULL when n_ops > 0");
        return std::ptr::null_mut();
    }
    if probs.is_null() {
        set_last_error("probs must not be NULL when n_ops > 0");
        return std::ptr::null_mut();
    }
    if let Err(e) = check_slice_len::<*const c_char>(n_ops, "ops")
        .and_then(|_| check_slice_len::<f64>(n_ops, "probs"))
    {
        set_last_error(e);
        return std::ptr::null_mut();
    }

    // SAFETY: caller guarantees `probs` points to `n_ops` valid f64 values.
    let prob_slice = unsafe { std::slice::from_raw_parts(probs, n_ops) };
    let mut pairs: Vec<(&str, f64)> = Vec::with_capacity(n_ops);
    for (i, &p) in prob_slice.iter().enumerate() {
        // SAFETY: caller guarantees `ops` points to `n_ops` valid C string pointers.
        let op_ptr = unsafe { *ops.add(i) };
        let op_str = match cstr_to_str(op_ptr, &format!("ops[{i}]")) {
            Ok(s) => s,
            Err(e) => {
                set_last_error(e);
                return std::ptr::null_mut();
            }
        };
        pairs.push((op_str, p));
    }

    match GateNoise::pauli(num_qubits, pairs) {
        Ok(n) => Box::into_raw(Box::new(TianyanGateNoiseC(n))),
        Err(e) => {
            set_last_error(e);
            std::ptr::null_mut()
        }
    }
}

/// Create a combined amplitude/phase damping gate noise channel (`noise_type = "damping"`).
///
/// All three parameters must be in `[0.0, 1.0]` with at most 3 decimal places.
/// Returns `NULL` on error; call `tianyan_last_error()` for details.
/// The caller must free the returned handle with `tianyan_gate_noise_free()`.
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_gate_noise_damping(
    amplitude_prob: f64,
    phase_prob: f64,
    dissipation_state: f64,
) -> *mut TianyanGateNoiseC {
    clear_last_error();
    match GateNoise::damping(amplitude_prob, phase_prob, dissipation_state) {
        Ok(n) => Box::into_raw(Box::new(TianyanGateNoiseC(n))),
        Err(e) => {
            set_last_error(e);
            std::ptr::null_mut()
        }
    }
}

/// Free a `TianyanGateNoiseC` handle. Passing `NULL` is safe and does nothing.
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_gate_noise_free(noise: *mut TianyanGateNoiseC) {
    if !noise.is_null() {
        // SAFETY: `noise` was allocated via `Box::into_raw` in this crate.
        unsafe { drop(Box::from_raw(noise)) };
    }
}

// ── ReadoutNoise constructors, accessors & destructor ────────────────────────

/// Create a `2^n × 2^n` readout confusion-matrix noise channel (`noise_type = "readout"`).
///
/// - `matrix`: row-major flat array of `dim * dim` probabilities (each in `[0.0, 1.0]`,
///   at most 3 decimal places, every row summing to `1.0` both in decimal and strict IEEE-754).
/// - `dim`: matrix dimension; must be a power of two >= 2 (`2`, `4`, `8`, ...).
///
/// Returns `NULL` on error; call `tianyan_last_error()` for details.
/// The caller must free the returned handle with `tianyan_readout_noise_free()`.
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_readout_noise_from_matrix(
    matrix: *const f64,
    dim: usize,
) -> *mut TianyanReadoutNoiseC {
    clear_last_error();
    if matrix.is_null() {
        set_last_error("matrix must not be NULL");
        return std::ptr::null_mut();
    }
    if dim < 2 || !dim.is_power_of_two() {
        set_last_error(format!(
            "readout matrix dimension must be 2^n with n >= 1 (2, 4, 8, ...), got {dim}"
        ));
        return std::ptr::null_mut();
    }
    let total = match dim.checked_mul(dim) {
        Some(n) => n,
        None => {
            set_last_error("readout matrix dimension overflow");
            return std::ptr::null_mut();
        }
    };
    if let Err(e) = check_slice_len::<f64>(total, "matrix") {
        set_last_error(e);
        return std::ptr::null_mut();
    }
    // SAFETY: caller guarantees `matrix` points to `dim * dim` valid f64 values.
    let flat = unsafe { std::slice::from_raw_parts(matrix, total) };
    let rows: Vec<Vec<f64>> = flat.chunks_exact(dim).map(|row| row.to_vec()).collect();
    match ReadoutNoise::from_matrix(rows) {
        Ok(r) => Box::into_raw(Box::new(TianyanReadoutNoiseC(r))),
        Err(e) => {
            set_last_error(e);
            std::ptr::null_mut()
        }
    }
}

/// Create a single-qubit (`2 × 2`) readout noise channel from asymmetric error rates.
///
/// - `p_0_given_1`: `P(0 | 1)` in `[0.0, 1.0]` (at most 3 decimal places).
/// - `p_1_given_0`: `P(1 | 0)` in `[0.0, 1.0]` (at most 3 decimal places).
///
/// Produces matrix `[[1 - p_1_given_0, p_1_given_0], [p_0_given_1, 1 - p_0_given_1]]`.
/// Returns `NULL` on error; call `tianyan_last_error()` for details.
/// The caller must free the returned handle with `tianyan_readout_noise_free()`.
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_readout_noise_single_qubit(
    p_0_given_1: f64,
    p_1_given_0: f64,
) -> *mut TianyanReadoutNoiseC {
    clear_last_error();
    match ReadoutNoise::single_qubit(p_0_given_1, p_1_given_0) {
        Ok(r) => Box::into_raw(Box::new(TianyanReadoutNoiseC(r))),
        Err(e) => {
            set_last_error(e);
            std::ptr::null_mut()
        }
    }
}

/// Return the number of qubits covered by a `TianyanReadoutNoiseC` (`0` if `NULL`).
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_readout_noise_num_qubits(noise: *const TianyanReadoutNoiseC) -> usize {
    if noise.is_null() {
        return 0;
    }
    // SAFETY: `noise` was created by this crate.
    let n = unsafe { &*noise };
    n.0.num_qubits()
}

/// Free a `TianyanReadoutNoiseC` handle. Passing `NULL` is safe and does nothing.
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_readout_noise_free(noise: *mut TianyanReadoutNoiseC) {
    if !noise.is_null() {
        // SAFETY: `noise` was allocated via `Box::into_raw` in this crate.
        unsafe { drop(Box::from_raw(noise)) };
    }
}

// ── TianyanNoiseModel lifecycle & rule builders ──────────────────────────────

/// Create an empty `TianyanNoiseModelC` for `tianyan_swn` submissions.
///
/// The caller must free the returned handle with `tianyan_noise_model_free()`.
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_noise_model_new() -> *mut TianyanNoiseModelC {
    clear_last_error();
    Box::into_raw(Box::new(TianyanNoiseModelC(TianyanNoiseModel::new())))
}

/// Free a `TianyanNoiseModelC` handle. Passing `NULL` is safe and does nothing.
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_noise_model_free(model: *mut TianyanNoiseModelC) {
    if !model.is_null() {
        // SAFETY: `model` was allocated via `Box::into_raw` in this crate.
        unsafe { drop(Box::from_raw(model)) };
    }
}

/// Return the number of noise rules configured in `model` (`0` if `NULL`).
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_noise_model_len(model: *const TianyanNoiseModelC) -> usize {
    if model.is_null() {
        return 0;
    }
    let m = unsafe { &*model };
    m.0.len()
}

/// Return `true` if `model` has no rules configured (or is `NULL`).
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_noise_model_is_empty(model: *const TianyanNoiseModelC) -> bool {
    if model.is_null() {
        return true;
    }
    let m = unsafe { &*model };
    m.0.is_empty()
}

fn collect_gate_names<'a>(
    gates: *const *const c_char,
    n_gates: usize,
) -> Result<Vec<&'a str>, String> {
    if n_gates == 0 {
        return Ok(Vec::new());
    }
    if gates.is_null() {
        return Err("gates must not be NULL when n_gates > 0".to_string());
    }
    check_slice_len::<*const c_char>(n_gates, "gates")?;
    (0..n_gates)
        .map(|i| {
            // SAFETY: caller guarantees `gates` points to `n_gates` valid C strings.
            let ptr = unsafe { *gates.add(i) };
            cstr_to_str(ptr, &format!("gates[{i}]"))
        })
        .collect()
}

fn collect_qubits(qubits: *const u32, n_qubits: usize) -> Result<Vec<u32>, String> {
    if n_qubits == 0 {
        return Ok(Vec::new());
    }
    if qubits.is_null() {
        return Err("qubits must not be NULL when n_qubits > 0".to_string());
    }
    check_slice_len::<u32>(n_qubits, "qubits")?;
    // SAFETY: caller guarantees `qubits` points to `n_qubits` valid u32 values.
    Ok(unsafe { std::slice::from_raw_parts(qubits, n_qubits) }.to_vec())
}

/// Add a gate noise rule targeting specific gates and qubits (`add_type = 0`).
///
/// `noise` is borrowed (cloned internally); the caller retains ownership of `noise`.
/// Returns `true` on success, `false` on error (call `tianyan_last_error()`).
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_noise_model_add_gate_noise(
    model: *mut TianyanNoiseModelC,
    noise: *const TianyanGateNoiseC,
    gates: *const *const c_char,
    n_gates: usize,
    qubits: *const u32,
    n_qubits: usize,
) -> bool {
    clear_last_error();
    if model.is_null() {
        set_last_error("model must not be NULL");
        return false;
    }
    if noise.is_null() {
        set_last_error("noise must not be NULL");
        return false;
    }
    let gate_list = match collect_gate_names(gates, n_gates) {
        Ok(v) => v,
        Err(e) => {
            set_last_error(e);
            return false;
        }
    };
    let qubit_list = match collect_qubits(qubits, n_qubits) {
        Ok(v) => v,
        Err(e) => {
            set_last_error(e);
            return false;
        }
    };
    let m = unsafe { &mut *model };
    let n = unsafe { &*noise };
    match m.0.add_gate_noise(n.0.clone(), gate_list, qubit_list) {
        Ok(_) => true,
        Err(e) => {
            set_last_error(e);
            false
        }
    }
}

/// Add a gate noise rule targeting specific gates on all qubits (`add_type = 1`).
///
/// `noise` is borrowed (cloned internally); the caller retains ownership of `noise`.
/// Returns `true` on success, `false` on error (call `tianyan_last_error()`).
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_noise_model_add_all_qubit_gate_noise(
    model: *mut TianyanNoiseModelC,
    noise: *const TianyanGateNoiseC,
    gates: *const *const c_char,
    n_gates: usize,
) -> bool {
    clear_last_error();
    if model.is_null() {
        set_last_error("model must not be NULL");
        return false;
    }
    if noise.is_null() {
        set_last_error("noise must not be NULL");
        return false;
    }
    let gate_list = match collect_gate_names(gates, n_gates) {
        Ok(v) => v,
        Err(e) => {
            set_last_error(e);
            return false;
        }
    };
    let m = unsafe { &mut *model };
    let n = unsafe { &*noise };
    match m.0.add_all_qubit_gate_noise(n.0.clone(), gate_list) {
        Ok(_) => true,
        Err(e) => {
            set_last_error(e);
            false
        }
    }
}

/// Add a readout noise rule targeting specific qubits (`add_type = 2`).
///
/// `noise` is borrowed (cloned internally); the caller retains ownership of `noise`.
/// `n_qubits` must equal `tianyan_readout_noise_num_qubits(noise)`.
/// Returns `true` on success, `false` on error (call `tianyan_last_error()`).
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_noise_model_add_readout_noise(
    model: *mut TianyanNoiseModelC,
    noise: *const TianyanReadoutNoiseC,
    qubits: *const u32,
    n_qubits: usize,
) -> bool {
    clear_last_error();
    if model.is_null() {
        set_last_error("model must not be NULL");
        return false;
    }
    if noise.is_null() {
        set_last_error("noise must not be NULL");
        return false;
    }
    let qubit_list = match collect_qubits(qubits, n_qubits) {
        Ok(v) => v,
        Err(e) => {
            set_last_error(e);
            return false;
        }
    };
    let m = unsafe { &mut *model };
    let n = unsafe { &*noise };
    match m.0.add_readout_noise(n.0.clone(), qubit_list) {
        Ok(_) => true,
        Err(e) => {
            set_last_error(e);
            false
        }
    }
}

/// Serialise `model` to the exact `{"noise":[...],"nm":[...]}` JSON wire payload.
///
/// The returned string is heap-allocated and **must** be freed with
/// `tianyan_string_free()`. Returns `NULL` on error (e.g. `NULL` or empty model);
/// call `tianyan_last_error()` for details.
#[unsafe(no_mangle)]
pub extern "C" fn tianyan_noise_model_to_json(model: *const TianyanNoiseModelC) -> *mut c_char {
    clear_last_error();
    if model.is_null() {
        set_last_error("model must not be NULL");
        return std::ptr::null_mut();
    }
    let m = unsafe { &*model };
    match m.0.to_wire_json() {
        Ok(val) => match serde_json::to_string(&val) {
            Ok(json) => str_to_cstring(&json),
            Err(e) => {
                set_last_error(e);
                std::ptr::null_mut()
            }
        },
        Err(e) => {
            set_last_error(e);
            std::ptr::null_mut()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{
        tianyan_backend_free, tianyan_backend_run_with_noise, tianyan_backend_run_with_options,
    };
    use crate::error::{tianyan_last_error, tianyan_string_free};
    use crate::platform::{
        TianyanPlatformC, tianyan_platform_free, tianyan_platform_get_backend,
        tianyan_platform_submit_with_noise, tianyan_platform_submit_with_options,
    };
    use crate::task::tianyan_task_free;
    use cqlib_tianyan::TianyanPlatform;
    use cqlib_tianyan::auth::Credentials;
    use cqlib_tianyan::config::TianyanConfig;
    use serde_json::{Value, json};
    use std::collections::VecDeque;
    use std::ffi::{CStr, CString};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    struct LoopbackServer {
        addr: String,
        requests: Arc<Mutex<Vec<(String, Value)>>>,
        stop: Arc<AtomicBool>,
        worker: Option<JoinHandle<()>>,
        creds_path: PathBuf,
    }

    impl LoopbackServer {
        fn new(responses: Vec<Value>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let addr = listener.local_addr().unwrap().to_string();
            let requests = Arc::new(Mutex::new(Vec::new()));
            let stop = Arc::new(AtomicBool::new(false));
            let worker = {
                let requests = requests.clone();
                let stop = stop.clone();
                thread::spawn(move || {
                    let mut responses: VecDeque<_> = responses.into();
                    while !stop.load(Ordering::Relaxed) {
                        let (mut stream, _) = match listener.accept() {
                            Ok(conn) => conn,
                            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                thread::sleep(Duration::from_millis(5));
                                continue;
                            }
                            Err(e) => panic!("accept failed: {e}"),
                        };
                        stream.set_nonblocking(false).unwrap();
                        stream
                            .set_read_timeout(Some(Duration::from_secs(2)))
                            .unwrap();
                        let mut reader = BufReader::new(&mut stream);
                        let mut first_line = String::new();
                        reader.read_line(&mut first_line).unwrap();
                        let mut content_length = 0;
                        loop {
                            let mut line = String::new();
                            reader.read_line(&mut line).unwrap();
                            if line == "\r\n" || line.is_empty() {
                                break;
                            }
                            if let Some((name, value)) = line.split_once(':')
                                && name.eq_ignore_ascii_case("content-length")
                            {
                                content_length = value.trim().parse().unwrap();
                            }
                        }
                        let mut body = vec![0; content_length];
                        reader.read_exact(&mut body).unwrap();
                        requests.lock().unwrap().push((
                            first_line.trim().to_string(),
                            serde_json::from_slice(&body).unwrap_or(Value::Null),
                        ));
                        let resp = responses
                            .pop_front()
                            .unwrap_or_else(|| json!({"code": 1, "message": "unexpected"}))
                            .to_string();
                        write!(
                            stream,
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp}",
                            resp.len()
                        )
                        .unwrap();
                    }
                })
            };

            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs() as i64;
            let creds = Credentials {
                api_key: "test-key".into(),
                access_token: "test-token".into(),
                token_obtained_at: now,
            };
            static CREDS_SEQ: AtomicUsize = AtomicUsize::new(0);
            let seq = CREDS_SEQ.fetch_add(1, Ordering::Relaxed);
            let creds_path = std::env::temp_dir().join(format!(
                "cqlib_tianyan_c_test_creds_{}_{}_{}.json",
                std::process::id(),
                now,
                seq
            ));
            std::fs::write(&creds_path, serde_json::to_string(&creds).unwrap()).unwrap();

            Self {
                addr,
                requests,
                stop,
                worker: Some(worker),
                creds_path,
            }
        }

        fn make_platform_ptr(&self) -> *mut TianyanPlatformC {
            let cfg = TianyanConfig {
                scheme: "http".into(),
                domain: self.addr.clone(),
                credentials_path: self.creds_path.clone(),
                save_credentials: false,
                auto_refresh: false,
            };
            let platform = TianyanPlatform::from_credentials_with_config(cfg).unwrap();
            Box::into_raw(Box::new(TianyanPlatformC(platform)))
        }
    }

    impl Drop for LoopbackServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(h) = self.worker.take() {
                h.join().unwrap();
            }
            let _ = std::fs::remove_file(&self.creds_path);
        }
    }

    fn take_last_error() -> Option<String> {
        let ptr = tianyan_last_error();
        if ptr.is_null() {
            return None;
        }
        let s = unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned();
        tianyan_string_free(ptr);
        Some(s)
    }

    #[test]
    fn c_submit_apis_forward_noise_and_reject_invalid_options() {
        use crate::backend::{tianyan_backend_native_gates, tianyan_backend_native_gates_free};

        let server = LoopbackServer::new(vec![
            json!({"code": 0, "data": [{"code": "tianyan_swn", "status": 0}]}),
            json!({"code": 200, "data": [{
                "code": "tianyan_swn",
                "baseGate": [
                    {"qcis": "RZ", "bitWidth": 16, "type": 0},
                    {"qcis": "X2P", "bitWidth": 16, "type": 0},
                    {"qcis": "CZ", "bitWidth": 16, "type": 0},
                    {"qcis": "M", "bitWidth": 16, "type": 0}
                ]
            }]}),
            json!({"code": 0, "data": {"query_ids": ["c-q1"]}}),
            json!({"code": 0, "data": {"query_ids": ["c-q2"]}}),
            json!({"code": 0, "data": {"query_ids": ["c-q3"]}}),
            json!({"code": 0, "data": {"query_ids": ["c-q4"]}}),
        ]);
        let platform = server.make_platform_ptr();
        let dev_name = CString::new("tianyan_swn").unwrap();
        let backend = tianyan_platform_get_backend(platform, dev_name.as_ptr());
        assert!(!backend.is_null());

        // 0. Fetch native gates directly from tianyan_swn backend
        let mut n_native = 0usize;
        let native_ptrs = tianyan_backend_native_gates(backend, &mut n_native);
        assert!(!native_ptrs.is_null(), "err: {:?}", take_last_error());
        assert_eq!(n_native, 3);
        let native_names: Vec<String> = (0..n_native)
            .map(|i| unsafe {
                CStr::from_ptr(*native_ptrs.add(i))
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(native_names, vec!["RZ", "X2P", "CZ"]);
        tianyan_backend_native_gates_free(native_ptrs, n_native);

        let model = tianyan_noise_model_new();
        let bf = tianyan_gate_noise_bit_flip(0.1);
        let ro = tianyan_readout_noise_single_qubit(0.1, 0.2);
        let g_x = CString::new("X").unwrap();
        let gates = [g_x.as_ptr()];
        let q0 = [0_u32];
        assert!(tianyan_noise_model_add_gate_noise(
            model,
            bf,
            gates.as_ptr(),
            1,
            q0.as_ptr(),
            1
        ));
        assert!(tianyan_noise_model_add_readout_noise(
            model,
            ro,
            q0.as_ptr(),
            1
        ));

        let circuit = CString::new("X Q0\nM Q0").unwrap();
        let circuits = [circuit.as_ptr()];

        // 1. Valid backend_run_with_noise
        let t1 = tianyan_backend_run_with_noise(backend, circuits.as_ptr(), 1, 100, model);
        assert!(!t1.is_null(), "err: {:?}", take_last_error());
        tianyan_task_free(t1);

        // 2. Valid backend_run_with_options (Disabled + noise)
        let mut opts = tianyan_submit_options_default();
        opts.calibration_mode = 2;
        opts.noise = model;
        let t2 = tianyan_backend_run_with_options(backend, circuits.as_ptr(), 1, 100, &opts);
        assert!(!t2.is_null(), "err: {:?}", take_last_error());
        tianyan_task_free(t2);

        // 3. Valid platform_submit_with_noise
        let t3 = tianyan_platform_submit_with_noise(
            platform,
            circuits.as_ptr(),
            1,
            100,
            dev_name.as_ptr(),
            model,
        );
        assert!(!t3.is_null(), "err: {:?}", take_last_error());
        tianyan_task_free(t3);

        // 4. Valid platform_submit_with_options
        let t4 = tianyan_platform_submit_with_options(
            platform,
            circuits.as_ptr(),
            1,
            100,
            dev_name.as_ptr(),
            &opts,
        );
        assert!(!t4.is_null(), "err: {:?}", take_last_error());
        tianyan_task_free(t4);

        // Invalid calibration_mode rejected before HTTP
        let mut bad_opts = tianyan_submit_options_default();
        bad_opts.calibration_mode = 99;
        assert!(
            tianyan_backend_run_with_options(backend, circuits.as_ptr(), 1, 100, &bad_opts)
                .is_null()
        );
        assert!(
            take_last_error()
                .unwrap()
                .contains("Unknown CalibrationMode code")
        );

        // Invalid struct_size rejected before HTTP
        let mut bad_size = tianyan_submit_options_default();
        bad_size.struct_size = 1;
        assert!(
            tianyan_platform_submit_with_options(
                platform,
                circuits.as_ptr(),
                1,
                100,
                dev_name.as_ptr(),
                &bad_size
            )
            .is_null()
        );
        assert!(take_last_error().unwrap().contains("struct_size"));

        // Non-NULL backend with NULL noise rejected before HTTP
        assert!(
            tianyan_backend_run_with_noise(backend, circuits.as_ptr(), 1, 100, std::ptr::null())
                .is_null()
        );
        assert!(
            take_last_error()
                .unwrap()
                .contains("noise must not be NULL")
        );

        // Verify all 4 HTTP submissions carried exact `noise` and `nm`
        let reqs = server.requests.lock().unwrap();
        assert_eq!(reqs.len(), 6); // 1 list_backends + 1 gate_catalog + 4 submits
        for idx in 2..=5 {
            let body = &reqs[idx].1;
            assert_eq!(body["computerCode"], "tianyan_swn");
            assert_eq!(
                body["noise"],
                json!([
                    {"id": 0, "noise_type": "bitflip", "data": {"prob": 0.1}},
                    {"id": 1, "noise_type": "readout", "data": {"prob": [[0.8, 0.2], [0.1, 0.9]]}}
                ])
            );
            assert_eq!(
                body["nm"],
                json!([
                    {"noise_id": 0, "add_type": 0, "gates": ["x"], "qubits": [0]},
                    {"noise_id": 1, "add_type": 2, "qubits": [0]}
                ])
            );
        }

        tianyan_gate_noise_free(bf);
        tianyan_readout_noise_free(ro);
        tianyan_noise_model_free(model);
        tianyan_backend_free(backend);
        tianyan_platform_free(platform);
    }

    #[test]
    fn c_borrowed_strings_are_nul_terminated_and_list_frees_match_layout() {
        use crate::backend::{
            tianyan_backend_display_name, tianyan_backend_list_free, tianyan_backend_name,
        };
        use crate::platform::{tianyan_platform_list_backends, tianyan_platform_submit};
        use crate::task::{tianyan_task_device_name, tianyan_task_ids, tianyan_task_ids_free};

        let server = LoopbackServer::new(vec![
            // Exercise public list_backends + list_free pairing with multiple items
            // (explicit capacity > len layout matching is tested in error::tests).
            json!({"code": 0, "data": [
                {"code": "tianyan_sw", "name": "Tianyan SW", "status": 0},
                {"code": "tianyan_swn", "name": "Tianyan SWN", "status": 0},
                {"code": "tianyan-287", "name": "Tianyan 287", "status": 0}
            ]}),
            // Empty list response.
            json!({"code": 0, "data": []}),
            // Multi-circuit submission (3 circuits) for task_device_name & task_ids.
            json!({"code": 0, "data": {"query_ids": ["q-1", "q-2", "q-3"]}}),
        ]);
        let platform = server.make_platform_ptr();

        // 1. list_backends (3 items): verify NUL-terminated name/display_name and safe free.
        let mut n_backends = 0usize;
        let backends = tianyan_platform_list_backends(platform, &mut n_backends);
        assert!(!backends.is_null(), "err: {:?}", take_last_error());
        assert_eq!(n_backends, 3);
        let expected = [
            ("tianyan_sw", "Tianyan SW"),
            ("tianyan_swn", "Tianyan SWN"),
            ("tianyan-287", "Tianyan 287"),
        ];
        for (i, (exp_code, exp_display)) in expected.iter().enumerate() {
            let b = unsafe { *backends.add(i) };
            let name_ptr = tianyan_backend_name(b);
            let disp_ptr = tianyan_backend_display_name(b);
            assert!(!name_ptr.is_null());
            assert!(!disp_ptr.is_null());
            let name = unsafe { CStr::from_ptr(name_ptr) }.to_str().unwrap();
            let disp = unsafe { CStr::from_ptr(disp_ptr) }.to_str().unwrap();
            assert_eq!(name, *exp_code);
            assert_eq!(disp, *exp_display);
            assert_eq!(unsafe { *name_ptr.add(exp_code.len()) }, 0);
            assert_eq!(unsafe { *disp_ptr.add(exp_display.len()) }, 0);
        }
        tianyan_backend_list_free(backends, n_backends);

        // 2. Empty list_backends: non-null pointer + len == 0, safe free.
        let mut empty_len = 42usize;
        let empty_backends = tianyan_platform_list_backends(platform, &mut empty_len);
        assert!(!empty_backends.is_null(), "err: {:?}", take_last_error());
        assert_eq!(empty_len, 0);
        tianyan_backend_list_free(empty_backends, empty_len);

        // 3. Submit 3 circuits: verify NUL-terminated task_device_name and task_ids free.
        let c1 = CString::new("H Q0\nM Q0").unwrap();
        let c2 = CString::new("X Q0\nM Q0").unwrap();
        let c3 = CString::new("Y Q0\nM Q0").unwrap();
        let circuits = [c1.as_ptr(), c2.as_ptr(), c3.as_ptr()];
        let dev = CString::new("tianyan_sw").unwrap();
        let task = tianyan_platform_submit(platform, circuits.as_ptr(), 3, 100, dev.as_ptr());
        assert!(!task.is_null(), "err: {:?}", take_last_error());

        let task_dev_ptr = tianyan_task_device_name(task);
        assert!(!task_dev_ptr.is_null());
        let task_dev = unsafe { CStr::from_ptr(task_dev_ptr) }.to_str().unwrap();
        assert_eq!(task_dev, "tianyan_sw");
        assert_eq!(unsafe { *task_dev_ptr.add("tianyan_sw".len()) }, 0);

        let mut n_ids = 0usize;
        let ids = tianyan_task_ids(task, &mut n_ids);
        assert!(!ids.is_null());
        assert_eq!(n_ids, 3);
        let got_ids: Vec<String> = (0..n_ids)
            .map(|i| {
                unsafe { CStr::from_ptr(*ids.add(i)) }
                    .to_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        assert_eq!(got_ids, vec!["q-1", "q-2", "q-3"]);
        tianyan_task_ids_free(ids, n_ids);

        tianyan_task_free(task);
        tianyan_platform_free(platform);
    }

    #[test]
    fn c_apis_consistently_reject_interior_nul_strings() {
        use crate::backend::{
            tianyan_backend_display_name, tianyan_backend_list_free, tianyan_backend_name,
        };
        use crate::platform::{tianyan_platform_list_backends, tianyan_platform_submit};
        use crate::task::{
            tianyan_result_list_free, tianyan_result_list_len, tianyan_result_task_id,
            tianyan_task_ids, tianyan_task_status_snapshot,
        };

        let server = LoopbackServer::new(vec![
            // 1. Submit returning an unrepresentable interior-NUL query ID alongside a normal ID.
            json!({"code": 0, "data": {"query_ids": ["q-1", "q-\u{0000}1"]}}),
            // 2. Result query returning both "q-1" and "q-\u00001" — must reject rather than collide.
            json!({"code": 0, "data": {"experimentResultModelList": [
                {"experimentTaskId": "q-1", "resultStatus": [[0], [0], [1]]},
                {"experimentTaskId": "q-\u{0000}1", "resultStatus": [[0], [1], [1]]}
            ]}}),
            // 3. Result query with clean distinct IDs succeeds and returns NUL-terminated IDs.
            json!({"code": 0, "data": {"experimentResultModelList": [
                {"experimentTaskId": "q-1", "resultStatus": [[0], [0], [1]]},
                {"experimentTaskId": "q-2", "resultStatus": [[0], [1], [1]]}
            ]}}),
            // 4. list_backends with an interior-NUL backend code fails cleanly without leaking.
            json!({"code": 0, "data": [
                {"code": "tianyan_sw", "name": "Tianyan SW", "status": 0},
                {"code": "tianyan_bad\u{0000}dev", "name": "Broken", "status": 0}
            ]}),
            // 5. list_backends with a healthy backend + one interior-NUL display_name
            // succeeds, falling back only that display_name to its machine code.
            json!({"code": 0, "data": [
                {"code": "tianyan_sw", "name": "Tianyan SW", "status": 0},
                {"code": "tianyan_swn", "name": "Tianyan\u{0000}SWN", "status": 0}
            ]}),
        ]);
        let platform = server.make_platform_ptr();

        let c1 = CString::new("H Q0\nM Q0").unwrap();
        let c2 = CString::new("X Q0\nM Q0").unwrap();
        let circuits = [c1.as_ptr(), c2.as_ptr()];
        let dev = CString::new("tianyan_sw").unwrap();
        let task = tianyan_platform_submit(platform, circuits.as_ptr(), 2, 100, dev.as_ptr());
        assert!(!task.is_null(), "err: {:?}", take_last_error());

        // 1. tianyan_task_ids rejects interior NUL instead of returning a NULL element.
        let mut n_ids = 99usize;
        let ids = tianyan_task_ids(task, &mut n_ids);
        assert!(ids.is_null());
        let err = take_last_error().unwrap();
        assert!(err.contains("task_ids[1]"), "unexpected err: {err}");
        assert!(err.contains("interior NUL"), "unexpected err: {err}");

        // 2. tianyan_task_status_snapshot rejects interior NUL instead of colliding "q-\01" -> "q-1".
        let bad_results = tianyan_task_status_snapshot(task);
        assert!(bad_results.is_null());
        let err = take_last_error().unwrap();
        assert!(err.contains("results[1].task_id"), "unexpected err: {err}");
        assert!(err.contains("interior NUL"), "unexpected err: {err}");

        // 3. Valid distinct IDs succeed with NUL-terminated task IDs.
        let good_results = tianyan_task_status_snapshot(task);
        assert!(!good_results.is_null(), "err: {:?}", take_last_error());
        assert_eq!(tianyan_result_list_len(good_results), 2);
        let id0 = unsafe { CStr::from_ptr(tianyan_result_task_id(good_results, 0)) }
            .to_str()
            .unwrap();
        let id1 = unsafe { CStr::from_ptr(tianyan_result_task_id(good_results, 1)) }
            .to_str()
            .unwrap();
        assert_eq!(id0, "q-1");
        assert_eq!(id1, "q-2");
        tianyan_result_list_free(good_results);

        // 4. list_backends rejects interior-NUL backend names cleanly.
        let mut n_backends = 99usize;
        let bad_backends = tianyan_platform_list_backends(platform, &mut n_backends);
        assert!(bad_backends.is_null());
        let err = take_last_error().unwrap();
        assert!(err.contains("backend name"), "unexpected err: {err}");
        assert!(err.contains("interior NUL"), "unexpected err: {err}");

        // 5. Malformed display_name falls back to machine code without breaking discovery
        // of healthy backends in the same list.
        let mut n_mixed = 0usize;
        let mixed = tianyan_platform_list_backends(platform, &mut n_mixed);
        assert!(!mixed.is_null(), "err: {:?}", take_last_error());
        assert_eq!(n_mixed, 2);
        let b0 = unsafe { *mixed.add(0) };
        let b1 = unsafe { *mixed.add(1) };
        assert_eq!(
            unsafe { CStr::from_ptr(tianyan_backend_name(b0)) }
                .to_str()
                .unwrap(),
            "tianyan_sw"
        );
        assert_eq!(
            unsafe { CStr::from_ptr(tianyan_backend_display_name(b0)) }
                .to_str()
                .unwrap(),
            "Tianyan SW"
        );
        assert_eq!(
            unsafe { CStr::from_ptr(tianyan_backend_name(b1)) }
                .to_str()
                .unwrap(),
            "tianyan_swn"
        );
        assert_eq!(
            unsafe { CStr::from_ptr(tianyan_backend_display_name(b1)) }
                .to_str()
                .unwrap(),
            "tianyan_swn"
        );
        tianyan_backend_list_free(mixed, n_mixed);

        tianyan_task_free(task);
        tianyan_platform_free(platform);
    }
}
