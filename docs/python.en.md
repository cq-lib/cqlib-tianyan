# cqlib-tianyan — Python Tutorial

A complete guide to using the **cqlib-tianyan** Python library to authenticate with, submit quantum circuits to, run noisy simulations on, and retrieve calibrated results from the **Tianyan Quantum Cloud Platform** (`qc.zdxlz.com`).

---

## Table of Contents

1. [Installation](#1-installation)
2. [Authentication](#2-authentication)
3. [Listing & Inspecting Backends](#3-listing--inspecting-backends)
4. [Submitting Circuits](#4-submitting-circuits)
5. [Retrieving Results](#5-retrieving-results)
6. [Readout Error Calibration](#6-readout-error-calibration)
7. [Batch Submission](#7-batch-submission)
8. [Advanced: CalibrationMode](#8-advanced-calibrationmode)
9. [Noisy Simulation (`tianyan_swn`)](#9-noisy-simulation-tianyan_swn)
10. [Error Handling](#10-error-handling)
11. [Running Tests](#11-running-tests)

---

## 1. Installation

### Install via pip (Recommended)

```bash
pip install cqlib-tianyan
```

Use CPython 3.11 or later. Installation automatically installs `cqlib>=2.0.0`, which provides `cqlib.device` and `cqlib.circuit` for result objects and device configuration.

### From Source (Development)

```bash
# Install maturin
pip install maturin

# Build and install
cd crates/binding-python
maturin develop
```

---

## 2. Authentication

### 2.1 First-time login

Call `TianyanPlatform.login` with your API key (OpenID). By default, the resulting credentials are stored in `~/.cqlib/tianyan/credentials.json` (macOS/Linux) or `%APPDATA%\cqlib\tianyan\credentials.json` (Windows) so they can be reused later.

```python
import os
from cqlib_tianyan import TianyanPlatform

api_key = os.environ["TIANYAN_API_KEY"]
platform = TianyanPlatform.login(api_key)
```

### 2.2 Reuse saved credentials

On subsequent runs you can skip re-logging in. If the token is expired, the library automatically refreshes it:

```python
platform = TianyanPlatform.from_credentials()
```

### 2.3 Custom authentication options

Use keyword arguments to customise saving, refresh, and path behaviour:

```python
# In-memory only — never write credentials to disk
platform = TianyanPlatform.login(
    api_key,
    save_credentials=False,
    auto_refresh=False,
)
```

| Option | Default | Description |
|--------|---------|-------------|
| `domain` | `"qc.zdxlz.com"` | Platform hostname |
| `save_credentials` | `True` | Persist token to disk after login/refresh |
| `auto_refresh` | `True` | Re-login automatically when token expires |
| `credentials_path` | `~/.cqlib/tianyan/credentials.json` | Override the file path |

### 2.4 Load from a custom path

```python
platform = TianyanPlatform.from_credentials(
    credentials_path="/secure/vault/creds.json"
)
```

---

## 3. Listing & Inspecting Backends

### 3.1 List all backends

```python
backends = platform.list_backends()

for b in backends:
    print(f"{b.name:30} type={b.device_type} status={b.status}")
```

`backend.device_type` returns the backend's `DeviceType`.
Read its `.value` string or compare it directly, for example `backend.device_type == "simulator"`.

| Device type | `.value` | Devices |
|---|---|---|
| Simulator | `simulator` | `tianyan_sw`, `tianyan_s`, `tianyan_tn`, `tianyan_tnn`, `tianyan_sa`, `tianyan_swn` |
| Photonic | `photonic` | `tianyan-p2000` |
| Superconducting | `superconducting` | `tianyan176`, `tianyan176-2`, `tianyan24`, `tianyan504`, `tianyan-287`, `tianyan-294` |

Only `Superconducting` devices support configuration downloads and readout calibration; qubit-count queries that depend on configuration have the same restriction.

Only `Superconducting` and `Simulator` devices can submit tasks; `Photonic` and `IonTrap` submissions fail locally. Note that `tianyan_swn` is a density-matrix noisy simulator and requires a non-empty `TianyanNoiseModel` passed via the keyword-only `noise` parameter (see [Section 9](#9-noisy-simulation-tianyan_swn)).

`Auto` skips configuration download and calibration for non-superconducting devices and returns raw counts. Explicitly selecting `Enabled` on a non-superconducting device fails before submission. `Disabled` always returns raw counts. `is_available` reports running status only; it does not guarantee submission support.

### 3.2 Select a specific backend & inspect native gates

```python
backend = platform.get_backend("tianyan-287")
print(f"Selected: {backend.name} ({backend.status})")

# Fetch native gates from the platform catalog (works on both superconducting QPUs and simulators such as tianyan_swn)
native_gates = backend.native_gates()
print("Native gates:", [g.name for g in native_gates])
```

### 3.3 Inspect the device topology

Configuration access is available only for superconducting devices. The device calibration configuration includes the qubit/coupler topology and measured hardware properties:

```python
device = backend.device_config()
topo = device.topology

print(f"Physical qubits: {backend.num_qubits()}")
print(f"Available topology qubits: {topo.num_qubits}")
print(f"Couplings: {topo.num_couplings}")

if device.calibration_time:
    print(f"Calibrated at: {device.calibration_time}")
```

---

## 4. Submitting Circuits

Circuits are expressed as **QCIS strings**. Separate gates and measurements with `\n`.

### 4.1 Bell state example

```python
# Bell state |Φ+⟩ = (|00⟩ + |11⟩) / √2
circuit = "H Q1\nH Q8\nCZ Q1 Q8\nH Q8\nM Q1\nM Q8"
shots = 1000

task = backend.run([circuit], shots)
print(f"Task IDs: {task.task_ids}")
```

`backend.run()` returns a `TaskHandle` immediately. The circuit is queued on the cloud; results are fetched via polling.

### 4.2 Submit via platform shortcut

You can also submit directly via the platform object without fetching a backend first:

```python
task = platform.submit(
    circuits=[circuit],
    shots=1000,
    device_name="tianyan-287"
)
```

---

## 5. Retrieving Results

### 5.1 Blocking wait

Poll until all circuits complete (or timeout):

Both `wait()` and `wait_raw()` accept `timeout` and `poll_interval` in seconds,
defaulting to `120.0` and `5.0`. Call `task.wait()` or `task.wait_raw()` to use these defaults.

```python
results = task.wait(
    timeout=120,  # maximum wait (seconds)
    poll_interval=5  # poll interval (seconds)
)

for r in results:
    print(f"Task : {r.task_id}")
    print(f"Counts: {r.counts}")
    if r.probabilities:
        print(f"Probs : {r.probabilities}")
```

**Default behaviour**: `wait()` applies readout error calibration automatically on superconducting devices when calibration data is available and at most 14 qubits are measured (see §6). To always get raw counts:

```python
raw_results = task.wait_raw(timeout=120, poll_interval=5)
```

### 5.2 Non-blocking status check

```python
partial = task.status()  # may be fewer than submitted circuits
print(f"{len(partial)}/{len(task.task_ids)} complete")
```

---

## 6. Readout Error Calibration

Quantum measurements are imperfect. For each qubit `k` in state `|0⟩` (or `|1⟩`), the hardware may misread with probability `ε₀ₖ` (or `ε₁ₖ`). The calibration procedure measures:

| Fidelity | Symbol | Meaning |
|----------|--------|---------|
| `f00[k]` | F(0\|0) | P(measure 0 \| prepared 0) |
| `f11[k]` | F(1\|1) | P(measure 1 \| prepared 1) |

### 6.1 The confusion matrix

For a single qubit, the **confusion matrix** `A_k` is:

```
         Measured 0      Measured 1
Prep 0 [  f00[k]         1 - f00[k]  ]
Prep 1 [  1 - f11[k]     f11[k]      ]
```

`A_k` maps true state probabilities to observed probabilities:

```
p_observed = A_k · p_true
```

### 6.2 Multi-qubit calibration (Kronecker product)

For an N-qubit system, the full confusion matrix is the **tensor (Kronecker) product** of per-qubit matrices:

```
A = A_{N-1} ⊗ A_{N-2} ⊗ … ⊗ A_0
```

This produces a 2ᴺ × 2ᴺ matrix where rows are "prepared" bitstrings and columns are "measured" bitstrings.

### 6.3 Mitigation via matrix inversion

The **inverse confusion matrix** `A⁻¹` maps observed probabilities back to estimated true probabilities:

```
p_true ≈ A⁻¹ · p_observed
```

The implementation:
1. Builds the 2×2 inverse for each qubit: `A_k⁻¹ = 1/(f00+f11-1) · [[f11, f11-1], [f00-1, f00]]`
2. Takes the Kronecker product over all measured qubits.
3. Applies the full inverse to the measured probability vector.
4. Clamps negative values to 0 and renormalises so probabilities sum to 1.

### 6.4 Auto-calibration (recommended)

`wait()` uses the `CalibrationMode.Auto` strategy (default). It downloads configuration only for superconducting devices and applies calibration when **both** conditions are met:

1. Calibration data is available on the backend.
2. The circuit measures **≤ 14 qubits**.

> **Why the 14-qubit limit?**
> The inverse confusion matrix requires O(4ⁿ) memory, where n is the number of measured qubits. At n = 14 that is ~2 GiB; at n = 15 it is ~8 GiB. Above this threshold `Auto` silently falls back to raw counts to prevent out-of-memory crashes. Use `CalibrationMode.Enabled` if you need to force calibration on larger circuits and have sufficient RAM.

```python
# Default CalibrationMode.Auto — auto-calibrates for ≤ 14 measured qubits
results = task.wait(timeout=120, poll_interval=5)
```

### 6.5 Comparing calibrated vs. raw

```python
cal_results = task.wait(timeout=120, poll_interval=5)
raw_results = task.wait_raw(timeout=120, poll_interval=5)

for cr, rr in zip(cal_results, raw_results):
    print(f"Calibrated: {cr.probabilities}")
    print(f"Raw       : {rr.probabilities}")
```

---

## 7. Batch Submission

The Tianyan platform allows up to **50 circuits per submission request**. `cqlib-tianyan` handles splitting automatically:

```python
# 120 circuits — automatically split into 3 batches of 50, 50, 20
circuits = ["H Q0\nM Q0"] * 120

task = backend.run(circuits, 1000)
# len(task.task_ids) == 120
```

Results are returned in the same order as the submitted circuits.

---

## 8. Advanced: CalibrationMode

`CalibrationMode` controls how `wait()` handles readout mitigation:

| Variant | Behaviour |
|---------|-----------|
| `"auto"` *(default)* | On superconducting devices, apply calibration when data is available **and** the circuit measures ≤ 14 qubits; silently fall back to raw counts otherwise |
| `"enabled"` | Require a superconducting device and calibration data, regardless of qubit count; reject other types before submission (caller is responsible for sufficient RAM) |
| `"disabled"` | Always return raw counts; no mitigation applied |

> **The 14-qubit threshold for `auto`**: confusion matrix memory is O(4ⁿ); for n > 14 this exceeds 2 GiB, so `auto` falls back automatically to prevent OOM.

Set at submission time — accepts either a plain string or a `CalibrationMode` object:

`run(circuits, shots, *, calibration_mode="auto", noise=None)` takes calibration
and noise policies as keyword-only arguments. `platform.submit()` accepts the
same options. Each call below submits a new task. The legacy `run_raw()` and `run_with_mode()`
methods remain deprecated aliases and emit `DeprecationWarning`.

```python
from cqlib_tianyan import CalibrationMode

circuits = ["H Q1\nM Q1"]

# Require calibration — fail if data is missing
task = backend.run(circuits, 1000, calibration_mode="enabled")

# Skip calibration
task = backend.run(circuits, 1000, calibration_mode="disabled")

# Pass a CalibrationMode object (equivalent to the string)
mode = CalibrationMode("disabled")
task = backend.run(circuits, 1000, calibration_mode=mode)  # object accepted directly

# CalibrationMode supports equality comparison with strings
assert mode == "disabled"                    # True
assert mode == CalibrationMode("disabled")   # True
```

---

## 9. Noisy Simulation (`tianyan_swn`)

The Tianyan density-matrix noisy simulator (`tianyan_swn`) supports custom gate and measurement (readout) noise models. Submitting to `tianyan_swn` **requires** a non-empty `TianyanNoiseModel` via the keyword-only `noise` parameter; passing `noise` to any other backend fails locally before any HTTP request is sent.

### 9.1 Gate noise channels (`GateNoise`)

`GateNoise` exposes 6 factory methods. Every probability must lie in `[0.0, 1.0]` with at most 3 decimal places; invalid inputs raise `ValueError` immediately:

| Factory | `noise_type` | Description |
|---------|--------------|-------------|
| `GateNoise.bit_flip(prob)` | `"bitflip"` | Bit-flip channel (Pauli-X error with probability `prob`) |
| `GateNoise.phase_flip(prob)` | `"phaseflip"` | Phase-flip channel (Pauli-Z error with probability `prob`) |
| `GateNoise.phase_bit_flip(prob)` | `"phasebitflip"` | Phase-bit-flip channel (Pauli-Y error with probability `prob`) |
| `GateNoise.depolarizing(prob, num_qubits=1)` | `"depolarizing"` | Depolarizing channel (Qiskit convention: `prob = 1.0` yields the maximally mixed state); `num_qubits` is `1` or `2` |
| `GateNoise.pauli(ops, num_qubits=1)` | `"pauli"` | Custom Pauli channel with `(operator, prob)` pairs (e.g. `[("x", 0.1), ("i", 0.9)]`); each operator has length `num_qubits` (`1` or `2`) over `i/x/y/z`, no duplicates, and probabilities summing to `1.0` |
| `GateNoise.damping(amplitude_prob, phase_prob, dissipation_state=0.0)` | `"damping"` | Combined amplitude + phase damping: `amplitude_prob` (amplitude damping), `phase_prob` (phase damping), and `dissipation_state` (excited-state population; defaults to `0.0` for relaxation to `\|0⟩`) |

### 9.2 Readout noise (`ReadoutNoise`)

`ReadoutNoise` defines a row-major 2ⁿ × 2ⁿ confusion matrix where `matrix[i][j] = P(measured = j | true = i)`. For multi-qubit rules, `qubits[0]` is the most significant bit (MSB):

| Factory | Description |
|---------|-------------|
| `ReadoutNoise.single_qubit(p_0_given_1, p_1_given_0)` | Single-qubit shorthand (`p_0_given_1 = P(0\|1)`, `p_1_given_0 = P(1\|0)`) producing `[[1 - p_1_given_0, p_1_given_0], [p_0_given_1, 1 - p_0_given_1]]` |
| `ReadoutNoise.from_matrix(matrix)` / `ReadoutNoise(matrix)` | General `n`-qubit square matrix (`dim = 2^n`, `n >= 1`) with entries in `[0.0, 1.0]`, at most 3 decimal places, and row sums equal to `1.0` |

> **Strict row-sum check**: The Tianyan server checks each readout row sum with strict IEEE-754 floating-point equality. `ReadoutNoise.from_matrix()` enforces both exact milli-unit sum `1000` and left-fold `float` sum `== 1.0` locally so rows such as `[0.7, 0.1, 0.1, 0.1]` (which fold to `0.9999999999999999`) raise `ValueError` upfront.

### 9.3 Building & inspecting models (`TianyanNoiseModel`)

`TianyanNoiseModel` mutates in place (`add_*` methods return `None`) and supports `len(model)`, `bool(model)`, `==`, `copy.copy()`, and `copy.deepcopy()`:

| Method | Description |
|--------|-------------|
| `model.add_gate_noise(noise, gates, qubits)` | Targeted gate noise (`add_type = 0`); gate names are lowercased and normalized to QCIS names (e.g. `SDG` → `"sd"`, `TDG` → `"td"`, `RXX`/`PAULI_RXX` → `"paulirxx"`) |
| `model.add_all_qubit_gate_noise(noise, gates)` | All-qubit gate noise (`add_type = 1`) |
| `model.add_readout_noise(noise, qubits)` | Readout noise (`add_type = 2`); requires `len(qubits) == noise.num_qubits` |
| `model.to_dict()` / `model.to_json()` | Export the serialized Tianyan `{"noise": ..., "nm": ...}` payload (identical channels are deduplicated automatically) |

### 9.4 Validation & submission rules

- **Construction / rule errors**: Out-of-range probabilities, more than 3 decimal places, negative qubit indices, invalid matrix shapes/row sums, attaching 2-qubit channels to known non-2-qubit gates (such as single-qubit gates or 3-qubit `CCX`) or fewer than 2 qubits, or repeating the same channel under the same rule type (`add_type`) raise `ValueError` (the Tianyan server rejects both duplicate channel definitions and duplicate `(noise_id, add_type)` rules; use distinct per-qubit readout parameters or a single $2^n \times 2^n$ multi-qubit readout matrix).
- **Submission errors**: Submitting to `tianyan_swn` without a non-empty `noise`, passing `noise` to any other backend, or setting `calibration_mode="enabled"` on `tianyan_swn` fails locally before any HTTP request.
- **Batching & GIL**: Batches exceeding 50 circuits automatically attach `noise` / `nm` to every chunk; blocking submission calls release the GIL.

### 9.5 End-to-End Example: Bernstein–Vazirani Algorithm (Build → Compile to Backend Native Gates → Attach Noise → Submit)

The example below runs the **3-bit Bernstein–Vazirani algorithm** (recovering secret string `s = "101"` using 3 data qubits + 1 ancilla qubit; noiseless execution returns `"101"` with 100% probability) end to end with `cqlib` and `cqlib-tianyan`. It fetches `tianyan_swn`'s native gate set from the platform, compiles logical `H`/`X`/`CX` gates against that basis, constructs matching 1-qubit and 2-qubit noise rules, and submits the compiled QCIS:

```python
from cqlib import Circuit
from cqlib.compile import compile as cq_compile
from cqlib.ir import qcis
from cqlib_tianyan import GateNoise, ReadoutNoise, TianyanNoiseModel

# 1. Select the density-matrix noisy simulator and fetch its native gates
backend = platform.get_backend("tianyan_swn")
native_gates = backend.native_gates()
print("tianyan_swn native gates:", [g.name for g in native_gates])

# 2. Build a 3-bit Bernstein–Vazirani circuit for secret string s = "101"
secret = "101"
n = len(secret)
qc = Circuit(n + 1)
qc.x(n)
for q in range(n + 1):
    qc.h(q)
# Oracle: apply CX(data -> ancilla) where bit of s is '1'
for q, bit in enumerate(reversed(secret)):
    if bit == "1":
        qc.cx(q, n)
for q in range(n):
    qc.h(q)
    qc.measure(q)

# 3. Compile to the backend's native gate set and export QCIS
compiled = cq_compile(qc, target_basis=native_gates)
qcis_str = qcis.dumps(compiled.circuit)

# 4. Build TianyanNoiseModel dynamically from the backend's native 1Q and 2Q gates
one_q_gates = [g.name for g in native_gates if g.standard_gate.num_qubits == 1]
two_q_gates = [g.name for g in native_gates if g.standard_gate.num_qubits == 2]

model = TianyanNoiseModel()
model.add_all_qubit_gate_noise(
    GateNoise.depolarizing(0.002, num_qubits=1), one_q_gates
)
model.add_all_qubit_gate_noise(
    GateNoise.depolarizing(0.01, num_qubits=2), two_q_gates
)
# Configure distinct per-qubit readout error parameters for each measured qubit
readout_params = [(0.02, 0.01), (0.025, 0.015), (0.015, 0.01)]
for q, (p0_given_1, p1_given_0) in enumerate(readout_params):
    model.add_readout_noise(ReadoutNoise.single_qubit(p0_given_1, p1_given_0), [q])

# 5. Submit to tianyan_swn and inspect results (platform.submit(..., noise=model) also works)
task = backend.run([qcis_str], shots=2000, noise=model)
results = task.wait(timeout=120.0, poll_interval=5.0)
print("Bernstein–Vazirani noisy counts:", results[0].counts)
```

---

## 10. Error Handling

Tianyan platform errors, including authentication, network, and task failures, raise `TianyanError`, a subclass of `RuntimeError`. Invalid noise parameters and rules raise `ValueError`.

```python
from cqlib_tianyan import TianyanError, TianyanPlatform

try:
    platform = TianyanPlatform.login("invalid_key")
except TianyanError as e:
    print(f"Login failed: {e}")
```

Common error scenarios:

| Scenario | Error Message |
|----------|---------------|
| Login failed or token invalid | Authentication error |
| Network or HTTP error | Connection timeout, etc. |
| Backend not found | Device does not exist |
| Invalid noise parameters or rules | `ValueError` (out-of-range probability, > 3 decimals, bad row sum, arity mismatch, etc.) |
| Invalid submission arguments | Empty circuit list, `shots=0`, missing noise model for `tianyan_swn`, etc. |
| Timeout | `wait()` exceeded `timeout` before results arrived |

---

## 11. Running Tests

### Environment Variables

| Variable | Required | Description |
|----------|----------|-------------|
| `TIANYAN_API_KEY` | For integration tests | Your Tianyan platform API key |
| `TIANYAN_DOMAIN` | Optional | Custom domain (defaults to qc.zdxlz.com) |
| `TIANYAN_DEVICE` | Optional | Target device name (e.g., "tianyan-287") |

### Running Tests

```bash
# Run all tests (requires API key)
TIANYAN_API_KEY="your_key" pytest tests/ -v

# Run with specific device
TIANYAN_API_KEY="your_key" TIANYAN_DEVICE="tianyan-287" pytest tests/ -v

# Run only unit tests (no API key required)
pytest tests/ -v -m "not integration"

# Include slow tests (long timeouts)
TIANYAN_API_KEY="your_key" PYTEST_RUN_SLOW=1 pytest tests/ -v
```

---

## Complete Example

```python
import os
from cqlib_tianyan import TianyanPlatform, CalibrationMode

# 1. Authenticate (saves credentials to ~/.cqlib/tianyan/)
api_key = os.environ["TIANYAN_API_KEY"]
platform = TianyanPlatform.login(api_key)

# 2. Select backend
backend = platform.get_backend("tianyan-287")

# 3. Inspect device info
print(f"Device: {backend.name}")
print(f"Status: {backend.status}")
print(f"Physical qubits: {backend.num_qubits()}")

# 4. Submit Bell-state circuit (Q1 ↔ Q8 are coupled on tianyan-287)
circuit = "H Q1\nH Q8\nCZ Q1 Q8\nH Q8\nM Q1\nM Q8"
task = backend.run([circuit], 1000)

# 5. Wait and print calibrated results (default CalibrationMode.Auto)
results = task.wait(timeout=120, poll_interval=5)
for r in results:
    print(f"Task ID: {r.task_id}")
    print(f"Counts: {r.counts}")
    print(f"Probabilities: {r.probabilities}")
```
