# This code is part of Cqlib.
#
# (C) Copyright China Telecom Quantum Group 2026
#
# This code is licensed under the Apache License, Version 2.0. You may
# obtain a copy of this license in the LICENSE.txt file in the root directory
# of this source tree or at http://www.apache.org/licenses/LICENSE-2.0.
#
# Any modifications or derivative works of this code must retain this
# copyright notice, and modified files need to carry a notice indicating
# that they have been altered from the originals.

"""
Python bindings for the Tianyan quantum cloud platform client.

This package provides synchronous access to the Tianyan quantum computing
cloud platform, allowing users to:

- Authenticate with API keys
- Discover available quantum backends
- Submit quantum circuits (QCIS format)
- Retrieve execution results with readout error mitigation

All blocking operations release the GIL, making the library safe for use
in multi-threaded Python applications.

Example:
    >>> from cqlib_tianyan import TianyanPlatform, TianyanError
    >>> platform = TianyanPlatform.login("your_api_key")
    >>> backends = platform.list_backends()
    >>> for b in backends:
    ...     print(f"{b.name}: {b.status}")
"""

from typing import Any, Dict, List, Optional, Sequence, Tuple, final
from cqlib.device import ExecutionResult, Device

__version__: str

@final
class TianyanError(RuntimeError):
    """
    Exception raised for Tianyan platform operation failures.

    This exception is raised when authentication fails, network errors occur,
    or the platform returns an error response. It can be subclassed for
    more specific error types.

    Example:
        >>> try:
        ...     platform = TianyanPlatform.login("invalid_key")
        ... except TianyanError as e:
        ...     print(f"Login failed: {e}")
    """

    pass

@final
class DeviceStatus:
    """
    Operational status of a Tianyan quantum backend.

    Attributes:
        value: The status as a string.

    Possible values:
        - "running": Device is online and accepting jobs.
        - "calibration": Device is being calibrated; submissions may queue.
        - "under_maintenance": Temporarily unavailable for maintenance.
        - "offline": Device is offline.
        - "upgrading": Device is undergoing an upgrade.
        - "unknown": Unrecognized status code from the API.
    """

    value: str

    def __repr__(self) -> str: ...
    def __str__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...

@final
class DeviceType:
    """Backend technology classified locally from the machine code.

    Values: "superconducting", "photonic", "ion_trap", "simulator".
    """

    value: str

    def __repr__(self) -> str: ...
    def __str__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...

@final
class DeviceToll:
    """
    Pricing model of a Tianyan quantum backend.

    Attributes:
        value: The pricing model as a string.

    Possible values:
        - "free": No charge for submitting jobs.
        - "paid": Job submission consumes credits.
        - "unknown": Unrecognized pricing code from the API.
    """

    value: str

    def __repr__(self) -> str: ...
    def __str__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...

@final
class CalibrationMode:
    """
    Controls readout error mitigation when fetching task results.

    Args:
        value: One of "auto", "enabled", "disabled".

    Modes:
        - "auto": On superconducting devices, apply mitigation if data is available
          and at most 14 qubits are measured; otherwise return raw counts (default).
          Non-superconducting devices skip configuration download and calibration.
        - "enabled": Require a superconducting device and calibration data;
          other device types fail before submission.
        - "disabled": Never apply mitigation; always return raw counts.

    Raises:
        ValueError: If the string is not one of the recognized values.

    Example:
        >>> mode = CalibrationMode("auto")
        >>> print(mode)  # CalibrationMode('auto')
    """

    value: str

    def __init__(self, value: str) -> None: ...
    def __repr__(self) -> str: ...
    def __str__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...
    def __hash__(self) -> int: ...

@final
class GateNoise:
    """
    Gate-attached quantum noise channel for the Tianyan ``tianyan_swn`` simulator.

    All probability parameters must lie in ``[0.0, 1.0]`` with at most 3 decimal places.

    Example:
        >>> bf = GateNoise.bit_flip(0.1)
        >>> dp = GateNoise.depolarizing(0.05, num_qubits=2)
        >>> pauli = GateNoise.pauli([("x", 0.3), ("i", 0.7)])
        >>> damp = GateNoise.damping(0.2, 0.1, dissipation_state=0.0)
    """

    @property
    def noise_type(self) -> str:
        """The Tianyan wire ``noise_type`` string."""
        ...

    @staticmethod
    def bit_flip(prob: float) -> "GateNoise":
        """Create a bit-flip channel (``noise_type = "bitflip"``)."""
        ...

    @staticmethod
    def phase_flip(prob: float) -> "GateNoise":
        """Create a phase-flip channel (``noise_type = "phaseflip"``)."""
        ...

    @staticmethod
    def phase_bit_flip(prob: float) -> "GateNoise":
        """Create a bit-phase-flip channel (``noise_type = "phasebitflip"``)."""
        ...

    @staticmethod
    def depolarizing(prob: float, num_qubits: int = 1) -> "GateNoise":
        """
        Create a 1- or 2-qubit depolarizing channel (``noise_type = "depolarizing"``).

        Uses the Tianyan/Qiskit convention where ``prob = 1.0`` maps any state to
        the maximally mixed state. ``num_qubits`` must be 1 or 2.
        """
        ...

    @staticmethod
    def pauli(
        ops: Sequence[Tuple[str, float]],
        num_qubits: int = 1,
    ) -> "GateNoise":
        """
        Create a 1- or 2-qubit general Pauli channel (``noise_type = "pauli"``).

        Operator strings are normalized to lowercase. Probabilities must have
        at most 3 decimal places and sum to 1.0.
        """
        ...

    @staticmethod
    def damping(
        amplitude_prob: float,
        phase_prob: float,
        dissipation_state: float = 0.0,
    ) -> "GateNoise":
        """Create a combined amplitude/phase damping channel (``noise_type = "damping"``)."""
        ...

    def __copy__(self) -> "GateNoise": ...
    def __deepcopy__(self, memo: object) -> "GateNoise": ...
    def __eq__(self, other: object) -> bool: ...
    def __repr__(self) -> str: ...

@final
class ReadoutNoise:
    """
    Measurement (readout) confusion-matrix noise for ``tianyan_swn`` (``noise_type = "readout"``).

    The matrix has shape ``2^n x 2^n`` (``n >= 1``), where entry ``[i][j]`` is ``P(j | i)``.
    """

    @property
    def matrix(self) -> List[List[float]]:
        """Copy of the confusion matrix as nested lists."""
        ...

    @property
    def num_qubits(self) -> int:
        """Number of qubits ``n`` covered by this ``2^n x 2^n`` matrix."""
        ...

    def __init__(self, matrix: Sequence[Sequence[float]]) -> None: ...
    @staticmethod
    def from_matrix(matrix: Sequence[Sequence[float]]) -> "ReadoutNoise":
        """Construct a ``2^n x 2^n`` readout confusion-matrix noise model."""
        ...

    @staticmethod
    def single_qubit(p_0_given_1: float, p_1_given_0: float) -> "ReadoutNoise":
        """Construct a single-qubit (2x2) readout noise model from asymmetric error rates."""
        ...

    def __copy__(self) -> "ReadoutNoise": ...
    def __deepcopy__(self, memo: object) -> "ReadoutNoise": ...
    def __eq__(self, other: object) -> bool: ...
    def __repr__(self) -> str: ...

@final
class TianyanNoiseModel:
    """
    Tianyan cloud platform noise model for submitting jobs to ``tianyan_swn``.

    Distinct from ``cqlib.device.NoiseModel``: models the Tianyan platform's
    ``noise`` and ``nm`` wire protocol and validates all platform constraints
    before submission.

    Example:
        >>> model = TianyanNoiseModel()
        >>> model.add_gate_noise(GateNoise.bit_flip(0.1), ["h", "x"], [0, 1])
        >>> model.add_all_qubit_gate_noise(GateNoise.depolarizing(0.05, num_qubits=2), ["cz"])
        >>> model.add_readout_noise(ReadoutNoise.single_qubit(0.02, 0.01), [0])
        >>> task = backend.run(["H Q0\\nM Q0"], shots=1000, noise=model)
    """

    def __init__(self) -> None: ...
    def add_gate_noise(
        self,
        noise: GateNoise,
        gates: Sequence[str],
        qubits: Sequence[int],
    ) -> None:
        """Add gate noise targeting specific gates and qubits (``add_type = 0``)."""
        ...

    def add_all_qubit_gate_noise(
        self,
        noise: GateNoise,
        gates: Sequence[str],
    ) -> None:
        """Add gate noise targeting specific gates across all qubits (``add_type = 1``)."""
        ...

    def add_readout_noise(
        self,
        noise: ReadoutNoise,
        qubits: Sequence[int],
    ) -> None:
        """Add readout confusion-matrix noise on specific qubits (``add_type = 2``)."""
        ...

    def is_empty(self) -> bool:
        """Return True if no noise rules have been added."""
        ...

    def to_json(self) -> str:
        """Serialise to the exact ``{"noise": [...], "nm": [...]}`` wire JSON string."""
        ...

    def to_dict(self) -> Dict[str, Any]:
        """Serialise to a Python dict matching the ``{"noise": [...], "nm": [...]}`` payload."""
        ...

    def __len__(self) -> int: ...
    def __bool__(self) -> bool: ...
    def __copy__(self) -> "TianyanNoiseModel": ...
    def __deepcopy__(self, memo: object) -> "TianyanNoiseModel": ...
    def __eq__(self, other: object) -> bool: ...
    def __repr__(self) -> str: ...

@final
class TianyanConfig:
    """
    Runtime configuration for the Tianyan platform client.

    All parameters are optional and default to the official production values.

    Args:
        domain: Platform hostname (default: "qc.zdxlz.com").
        save_credentials: Whether to persist credentials to disk (default: True).
        auto_refresh: Whether to re-login automatically on token expiry (default: True).
        credentials_path: File path for the JSON credentials file
            (default: ~/.cqlib/tianyan/credentials.json).

    Example:
        >>> # Use defaults (official production endpoint)
        >>> cfg = TianyanConfig()
        >>>
        >>> # Custom domain
        >>> cfg = TianyanConfig(domain="my-domain.com")
        >>>
        >>> # Disable credential persistence
        >>> cfg = TianyanConfig(save_credentials=False, auto_refresh=False)
    """

    base_url: str
    """The base URL constructed from scheme + domain."""

    domain: str
    """The configured hostname."""

    save_credentials: bool
    """Whether credentials are saved to disk after login/refresh."""

    auto_refresh: bool
    """Whether an expired token triggers an automatic re-login."""

    credentials_path: str
    """The credentials file path."""

    def __init__(
        self,
        *,
        domain: Optional[str] = None,
        save_credentials: Optional[bool] = None,
        auto_refresh: Optional[bool] = None,
        credentials_path: Optional[str] = None,
    ) -> None: ...
    def __repr__(self) -> str: ...

@final
class TianyanBackend:
    """
    A quantum computing backend available on the Tianyan cloud platform.

    Obtained via `TianyanPlatform.list_backends()` or
    `TianyanPlatform.get_backend()`.

    Example:
        >>> backend = platform.get_backend("tianyan-287")
        >>> if backend.is_available():
        ...     task = backend.run(["H Q1\\nM Q1"], shots=1000)
        ...     results = task.wait(timeout=120.0)
    """

    name: str
    """Machine code used as the backend identifier in submissions."""

    display_name: str
    """User-friendly display name."""

    device_type: DeviceType
    """Backend technology classified locally from the machine code."""

    status: DeviceStatus
    """Current operational status."""

    toll: DeviceToll
    """Pricing model."""

    def is_available(self) -> bool:
        """
        Returns True when the backend is in "running" status.

        Returns:
            bool: Whether the backend is running. Submission also requires a
                superconducting device or simulator.
        """
        ...

    def num_qubits(self) -> int:
        """
        Return the total number of physical qubits in the backend configuration.

        This may download the backend configuration on first use. Disabled
        qubits are included in this count. Only superconducting devices support
        configuration access; other types raise an error.
        """
        ...

    def run(
        self,
        circuits: List[str],
        shots: int,
        *,
        calibration_mode: str | CalibrationMode = "auto",
        noise: Optional[TianyanNoiseModel] = None,
    ) -> TaskHandle:
        """
        Submit circuits and return a task handle.

        Only superconducting devices and simulators can submit tasks. In the
        default "auto" mode, superconducting devices apply mitigation when data
        is available and at most 14 qubits are measured. Simulators return raw counts.

        Args:
            circuits: List of QCIS circuit strings.
            shots: Number of measurement shots per circuit.
            calibration_mode: "auto", "enabled", or "disabled", as a string or
                CalibrationMode object. Keyword-only; defaults to "auto".
                "enabled" rejects non-superconducting devices before submission.
                Missing calibration data raises an error when retrieving results.
            noise: Optional TianyanNoiseModel. Required when submitting to
                ``tianyan_swn``; rejected on all other backends before submission.

        Returns:
            TaskHandle: A handle that can be used to poll for results.

        Raises:
            TianyanError: If submission fails.
        """
        ...

    def run_raw(self, circuits: List[str], shots: int) -> TaskHandle:
        """
        Deprecated alias for `run(..., calibration_mode="disabled")`.
        Emits DeprecationWarning.

        Args:
            circuits: List of QCIS circuit strings.
            shots: Number of measurement shots per circuit.

        Returns:
            TaskHandle: A handle that can be used to poll for results.
        """
        ...

    def run_with_mode(
        self,
        circuits: List[str],
        shots: int,
        mode: str | CalibrationMode | None = None,
    ) -> TaskHandle:
        """
        Deprecated alias for `run(..., calibration_mode=mode)`.
        Emits DeprecationWarning; None selects "auto".
        "enabled" requires a superconducting device; other types fail before submission.

        Args:
            circuits: List of QCIS circuit strings.
            shots: Number of measurement shots per circuit.
            mode: "auto", "enabled", "disabled", or a CalibrationMode object.
                None defaults to "auto".

        Returns:
            TaskHandle: A handle that can be used to poll for results.

        Raises:
            ValueError: If mode is not a recognized value.
            TianyanError: If submission fails.
        """
        ...

    def native_gates(self) -> List[Any]:
        """
        Fetch the native gate set supported by this backend from the platform catalog.

        Unlike `device_config()` and `num_qubits()`, this does not require hardware
        calibration configuration and works for any backend present in the platform
        gate catalog — including superconducting devices and simulators such as
        ``tianyan_swn``.

        Returns:
            List[Instruction]: `cqlib.circuit.Instruction` objects suitable for
            passing directly to `cqlib.compile.compile(circuit, target_basis=...)`.

        Raises:
            TianyanError: If the gate catalog cannot be retrieved or parsed.
        """
        ...

    def device_config(self) -> "Device":
        """
        Download the device calibration configuration (superconducting devices only).

        Returns a `cqlib.device.Device` object populated with topology,
        qubit properties, gate errors, and readout fidelities.

        The result is cached after the first call.

        Returns:
            Device: A cqlib Device object.

        Raises:
            TianyanError: If the configuration cannot be retrieved.
        """
        ...

    def __repr__(self) -> str: ...

@final
class TaskHandle:
    """
    A batch of circuits submitted to the Tianyan quantum cloud platform.

    Obtained from `TianyanBackend.run()` or `TianyanPlatform.submit()`.
    Use `wait()` to block until all results are available, or `status()` for
    a non-blocking snapshot of available results.

    Results are returned as `cqlib.device.ExecutionResult` objects.

    Example:
        >>> task = backend.run(["H Q1\\nM Q1"], shots=1000)
        >>>
        >>> # Non-blocking snapshot
        >>> partial = task.status()
        >>>
        >>> # Block until all results are ready
        >>> results = task.wait(timeout=120.0, poll_interval=5.0)
        >>> for r in results:
        ...     print(r.task_id, r.counts, r.probabilities)
    """

    task_ids: List[str]
    """Platform-assigned query IDs for all submitted circuits."""

    device_name: str
    """Name of the backend device used for the submission."""

    shots: int
    """Number of shots requested per circuit."""

    submitted_at: str
    """Submission timestamp in ISO 8601 format."""

    def status(self) -> List[ExecutionResult]:
        """
        Query the platform once and return whichever results are ready.

        Circuits that have not completed yet are absent from the returned list.
        For polling until all circuits complete, use `wait()` instead.

        Returns:
            List[ExecutionResult]: Results for completed circuits.

        Raises:
            TianyanError: If the query fails.
        """
        ...

    def wait(
        self,
        timeout: float = 120.0,
        poll_interval: float = 5.0,
    ) -> List[ExecutionResult]:
        """
        Block until all submitted circuits have results, then return them.

        The GIL is released while waiting so other Python threads remain active.

        Readout error mitigation is applied according to the calibration mode set
        when the task was submitted (default: "auto").

        Args:
            timeout: Maximum wall-clock time to wait, in seconds (default: 120.0).
            poll_interval: Time between consecutive poll requests, in seconds (default: 5.0).

        Returns:
            List[ExecutionResult]: Results for all submitted circuits.

        Raises:
            TianyanError: If the timeout is exceeded before all results are available.
        """
        ...

    def wait_raw(
        self,
        timeout: float = 120.0,
        poll_interval: float = 5.0,
    ) -> List[ExecutionResult]:
        """
        Like `wait()`, but always returns raw (uncalibrated) counts.

        Args:
            timeout: Maximum wall-clock time to wait, in seconds (default: 120.0).
            poll_interval: Time between consecutive poll requests, in seconds (default: 5.0).

        Returns:
            List[ExecutionResult]: Results for all submitted circuits with raw counts.

        Raises:
            TianyanError: If the timeout is exceeded before all results are available.
        """
        ...

    def __repr__(self) -> str: ...

@final
class TianyanPlatform:
    """
    Synchronous client for the Tianyan quantum cloud platform.

    All methods use blocking I/O. The GIL is released during `wait()` and
    `wait_raw()` polling so other Python threads remain active.

    Example:
        >>> # First-time login — credentials saved to disk by default
        >>> platform = TianyanPlatform.login("your_api_key")
        >>>
        >>> # In-memory only (no disk writes)
        >>> platform = TianyanPlatform.login("your_api_key", save_credentials=False)
        >>>
        >>> # Subsequent runs — reload from disk
        >>> platform = TianyanPlatform.from_credentials()
        >>>
        >>> # Discover backends
        >>> for b in platform.list_backends():
        ...     print(b.name, b.status)
        >>>
        >>> # Submit circuits
        >>> task = platform.submit(["H Q1\\nM Q1"], shots=1000, device_name="tianyan-287")
        >>> results = task.wait(timeout=120.0)
    """

    @staticmethod
    def login(
        api_key: str,
        *,
        domain: Optional[str] = None,
        save_credentials: Optional[bool] = None,
        auto_refresh: Optional[bool] = None,
        credentials_path: Optional[str] = None,
    ) -> "TianyanPlatform":
        """
        Authenticate with an API key and return a platform client.

        Credentials are saved to ~/.cqlib/tianyan/credentials.json by default
        so subsequent calls can use `from_credentials()`.

        Args:
            api_key: Your Tianyan platform API key (openId).
            domain: Platform hostname (default: "qc.zdxlz.com").
            save_credentials: Persist credentials to disk (default: True).
            auto_refresh: Re-login automatically on token expiry (default: True).
            credentials_path: Custom path for the credentials JSON file.

        Returns:
            TianyanPlatform: An authenticated platform client.

        Raises:
            TianyanError: On authentication failure or network error.
        """
        ...

    @staticmethod
    def from_credentials(
        *,
        domain: Optional[str] = None,
        save_credentials: Optional[bool] = None,
        auto_refresh: Optional[bool] = None,
        credentials_path: Optional[str] = None,
    ) -> "TianyanPlatform":
        """
        Load previously saved credentials from disk and return a platform client.

        If the stored access token has expired, re-logs in automatically
        using the saved API key (requires auto_refresh=True, the default).

        Args:
            domain: Platform hostname (default: "qc.zdxlz.com").
            save_credentials: Persist refreshed credentials to disk (default: True).
            auto_refresh: Re-login automatically on token expiry (default: True).
            credentials_path: Custom path for the credentials JSON file.

        Returns:
            TianyanPlatform: An authenticated platform client.

        Raises:
            TianyanError: If the credentials file is missing or the token has
                expired and auto_refresh=False.
        """
        ...

    def list_backends(self) -> List[TianyanBackend]:
        """
        Fetch the full list of available quantum backends from the platform.

        Returns:
            List[TianyanBackend]: List of available backends.

        Raises:
            TianyanError: If the request fails.
        """
        ...

    def get_backend(self, name: str) -> TianyanBackend:
        """
        Return the backend with the given name.

        Args:
            name: Case-sensitive backend identifier (e.g. "tianyan-287").

        Returns:
            TianyanBackend: The requested backend.

        Raises:
            TianyanError: If no backend with that name exists.
        """
        ...

    def submit(
        self,
        circuits: List[str],
        shots: int,
        device_name: str,
        *,
        calibration_mode: str | CalibrationMode = "auto",
        noise: Optional[TianyanNoiseModel] = None,
    ) -> TaskHandle:
        """
        Submit circuits without fetching a backend handle first.

        Equivalent to `platform.get_backend(device_name).run(circuits, shots,
        calibration_mode=calibration_mode, noise=noise)`,
        but skips the extra device-list network round-trip.

        Args:
            circuits: List of QCIS circuit strings.
            shots: Number of measurement shots per circuit.
            device_name: Target backend identifier.
            calibration_mode: Keyword-only calibration policy; accepts "auto"
                (default), "enabled", "disabled", or a CalibrationMode object.
                Uses the same device restrictions as TianyanBackend.run().
            noise: Optional TianyanNoiseModel. Required when submitting to
                ``tianyan_swn``; rejected on all other backends before submission.

        Returns:
            TaskHandle: A handle for tracking the submission.

        Raises:
            TianyanError: If submission fails.
        """
        ...

    def __repr__(self) -> str: ...

__all__ = [
    "CalibrationMode",
    "DeviceStatus",
    "DeviceToll",
    "DeviceType",
    "GateNoise",
    "ReadoutNoise",
    "TaskHandle",
    "TianyanBackend",
    "TianyanConfig",
    "TianyanError",
    "TianyanNoiseModel",
    "TianyanPlatform",
    "__version__",
]
