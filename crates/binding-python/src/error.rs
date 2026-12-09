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

//! Python exception type for Tianyan platform errors.
//!
//! All [`cqlib_tianyan::TianyanError`] variants are mapped to the single
//! Python exception `TianyanError(RuntimeError)` so callers can use a
//! simple `except TianyanError` clause.

use cqlib_tianyan::TianyanError as RustTianyanError;
use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;

pyo3::create_exception!(
    cqlib_tianyan,
    TianyanError,
    PyRuntimeError,
    "Raised when a Tianyan platform operation fails."
);

pub use TianyanError as PyTianyanError;

/// Convert a Rust [`RustTianyanError`] into the Python `TianyanError` exception.
pub fn tianyan_error_to_pyerr(_py: Python<'_>, error: RustTianyanError) -> PyErr {
    PyTianyanError::new_err(error.to_string())
}

/// Convert a platform result to a Python result with `.map_py_err(py)`.
pub trait IntoPyResult<T> {
    fn map_py_err(self, py: Python<'_>) -> PyResult<T>;
}

impl<T> IntoPyResult<T> for Result<T, RustTianyanError> {
    fn map_py_err(self, py: Python<'_>) -> PyResult<T> {
        self.map_err(|e| tianyan_error_to_pyerr(py, e))
    }
}
