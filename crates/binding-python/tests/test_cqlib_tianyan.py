"""
Comprehensive test suite for cqlib_tianyan Python bindings.

Tests cover:
- Exception handling
- Configuration management
- Platform authentication
- Backend discovery and operations
- Circuit submission and result retrieval

Environment Variables:
    TIANYAN_API_KEY: API key for authentication (required for integration tests)
    TIANYAN_DOMAIN: Custom domain (optional, defaults to official endpoint)
    PYTEST_RUN_SLOW: Set to any non-empty value to include slow tests (e.g. PYTEST_RUN_SLOW=1)

Usage:
    # Run all tests (requires valid API key)
    TIANYAN_API_KEY="your_key" pytest tests/test_cqlib_tianyan.py -v

    # Run only unit tests (no API key required)
    pytest tests/test_cqlib_tianyan.py -v -m "not integration"

    # Run with custom domain
    TIANYAN_API_KEY="your_key" TIANYAN_DOMAIN="my-domain.com" pytest -v

    # Include slow tests
    TIANYAN_API_KEY="your_key" PYTEST_RUN_SLOW=1 pytest -v
"""

from __future__ import annotations

import copy
import json
import os
import time
import uuid
from pathlib import Path

import pytest

# Import all public types
from cqlib_tianyan import (
    CalibrationMode,
    DeviceStatus,
    DeviceToll,
    DeviceType,
    GateNoise,
    ReadoutNoise,
    TaskHandle,
    TianyanBackend,
    TianyanConfig,
    TianyanError,
    TianyanNoiseModel,
    TianyanPlatform,
)


@pytest.fixture(autouse=True)
def skip_slow_unless_requested(request: pytest.FixtureRequest) -> None:
    """Skip slow-marked tests unless PYTEST_RUN_SLOW env var is set."""
    if "slow" in request.node.keywords and not os.environ.get("PYTEST_RUN_SLOW"):
        pytest.skip("Slow test: set PYTEST_RUN_SLOW=1 to include")


@pytest.fixture
def api_key() -> str | None:
    """Get API key from environment variable."""
    return os.environ.get("TIANYAN_API_KEY")


@pytest.fixture
def domain() -> str | None:
    """Get custom domain from environment variable."""
    return os.environ.get("TIANYAN_DOMAIN")


@pytest.fixture
def skip_without_api_key(api_key: str | None) -> None:
    """Skip test if API key is not available."""
    if not api_key:
        pytest.skip("TIANYAN_API_KEY environment variable not set")


@pytest.fixture
def platform(api_key: str | None, domain: str | None) -> TianyanPlatform:
    """Create authenticated platform instance.

    Requires TIANYAN_API_KEY environment variable.
    """
    if not api_key:
        pytest.skip("TIANYAN_API_KEY environment variable not set")

    kwargs: dict[str, object] = {"api_key": api_key}
    if domain:
        kwargs["domain"] = domain

    return TianyanPlatform.login(**kwargs)


@pytest.fixture
def device_name() -> str | None:
    """Get target device name from environment variable."""
    return os.environ.get("TIANYAN_DEVICE")


@pytest.fixture
def available_backend(
    platform: TianyanPlatform, device_name: str | None
) -> TianyanBackend:
    """Get backend for testing.

    If TIANYAN_DEVICE environment variable is set, use that specific device.
    Otherwise, find the first available backend.
    """
    if device_name:
        # Use specified device
        try:
            backend = platform.get_backend(device_name)
            if backend.device_type.value not in ("superconducting", "simulator"):
                pytest.skip(f"Device '{device_name}' does not support task submission")
            if not backend.is_available():
                pytest.skip(
                    f"Specified device '{device_name}' is not available (status: {backend.status})"
                )
            return backend
        except TianyanError as e:
            pytest.skip(f"Failed to get specified device '{device_name}': {e}")

    # Find first available backend
    backends = platform.list_backends()
    if not backends:
        pytest.skip("No backends available on the platform")

    for backend in backends:
        if (
            backend.is_available()
            and backend.device_type.value in ("superconducting", "simulator")
            and backend.name != "tianyan_swn"
        ):
            return backend

    pytest.skip("No available backends found (all offline or under maintenance)")


@pytest.fixture
def simple_circuit() -> str:
    """Return a simple test circuit in QCIS format."""
    return "H Q1\nM Q1"


class TestTianyanError:
    """Offline tests for the public exception type and error conversion."""

    def test_error_can_be_constructed_and_subclassed(self) -> None:
        class CustomTianyanError(TianyanError):
            pass

        assert issubclass(TianyanError, RuntimeError)
        assert TianyanError.__module__ == "cqlib_tianyan"
        assert TianyanError("example").args == ("example",)
        assert str(CustomTianyanError("example")) == "example"

    def test_missing_credentials_raise_tianyan_error(self, tmp_path: Path) -> None:
        with pytest.raises(TianyanError, match="could not read credentials") as error:
            TianyanPlatform.from_credentials(
                credentials_path=str(tmp_path / "missing.json"), auto_refresh=False
            )
        assert type(error.value) is TianyanError

    def test_invalid_submission_raises_tianyan_error(self, tmp_path: Path) -> None:
        credentials = tmp_path / "credentials.json"
        credentials.write_text(
            json.dumps(
                {
                    "api_key": "test-key",
                    "access_token": "test-token",
                    "token_obtained_at": int(time.time()),
                }
            ),
            encoding="utf-8",
        )
        platform = TianyanPlatform.from_credentials(
            credentials_path=str(credentials), auto_refresh=False
        )

        with pytest.raises(TianyanError, match="circuit list must not be empty"):
            platform.submit([], shots=100, device_name="tianyan_sw")


class TestTianyanConfig:
    """Tests for TianyanConfig configuration class."""

    def test_default_config(self) -> None:
        """Default configuration uses production values."""
        config = TianyanConfig()

        assert config.domain == "qc.zdxlz.com"
        assert config.save_credentials is True
        assert config.auto_refresh is True
        assert config.base_url == "https://qc.zdxlz.com"

    def test_custom_domain(self) -> None:
        """Custom domain is properly set."""
        config = TianyanConfig(domain="custom.example.com")

        assert config.domain == "custom.example.com"
        assert config.base_url == "https://custom.example.com"

    def test_disable_save_credentials(self) -> None:
        """Credential persistence can be disabled."""
        config = TianyanConfig(save_credentials=False)
        assert config.save_credentials is False

    def test_disable_auto_refresh(self) -> None:
        """Auto-refresh can be disabled."""
        config = TianyanConfig(auto_refresh=False)
        assert config.auto_refresh is False

    def test_custom_credentials_path(self) -> None:
        """Custom credentials path is accepted."""
        path = "/tmp/test_creds.json"
        config = TianyanConfig(credentials_path=path)
        assert config.credentials_path == path

    def test_repr(self) -> None:
        """__repr__ provides useful debugging information."""
        config = TianyanConfig(domain="test.com", save_credentials=False)
        repr_str = repr(config)

        assert "TianyanConfig" in repr_str
        assert "test.com" in repr_str
        # Note: Rust uses lowercase 'false'/'true' for booleans
        assert "false" in repr_str

    def test_all_options_combined(self) -> None:
        """All configuration options can be set together."""
        config = TianyanConfig(
            domain="all.example.com",
            save_credentials=False,
            auto_refresh=False,
            credentials_path="/tmp/creds.json",
        )

        assert config.domain == "all.example.com"
        assert config.save_credentials is False
        assert config.auto_refresh is False
        assert config.credentials_path == "/tmp/creds.json"


class TestDeviceStatus:
    """Tests for DeviceStatus enumeration."""

    def test_status_values(self, platform: TianyanPlatform) -> None:
        """DeviceStatus has expected string values."""
        backends = platform.list_backends()
        if not backends:
            pytest.skip("No backends to test")

        for backend in backends:
            status = backend.status
            assert isinstance(status.value, str)
            assert status.value in [
                "running",
                "calibration",
                "under_maintenance",
                "offline",
                "upgrading",
                "unknown",
            ]

    def test_status_equality(self, platform: TianyanPlatform) -> None:
        """DeviceStatus can be compared with strings."""
        backends = platform.list_backends()
        if not backends:
            pytest.skip("No backends to test")

        backend = backends[0]
        assert backend.status == backend.status.value

    def test_status_str(self, platform: TianyanPlatform) -> None:
        """DeviceStatus string representation matches value."""
        backends = platform.list_backends()
        if not backends:
            pytest.skip("No backends to test")

        status = backends[0].status
        assert str(status) == status.value

    def test_status_repr(self, platform: TianyanPlatform) -> None:
        """DeviceStatus repr contains class name."""
        backends = platform.list_backends()
        if not backends:
            pytest.skip("No backends to test")

        status = backends[0].status
        repr_str = repr(status)
        assert "DeviceStatus" in repr_str
        assert status.value in repr_str


class TestDeviceToll:
    """Tests for DeviceToll enumeration."""

    def test_toll_values(self, platform: TianyanPlatform) -> None:
        """DeviceToll has expected string values."""
        backends = platform.list_backends()
        if not backends:
            pytest.skip("No backends to test")

        for backend in backends:
            toll = backend.toll
            assert isinstance(toll.value, str)
            assert toll.value in ["free", "paid", "unknown"]


class TestCalibrationMode:
    """Tests for CalibrationMode enumeration."""

    def test_auto_mode(self) -> None:
        """Auto mode is created correctly."""
        mode = CalibrationMode("auto")
        assert mode.value == "auto"

    def test_enabled_mode(self) -> None:
        """Enabled mode is created correctly."""
        mode = CalibrationMode("enabled")
        assert mode.value == "enabled"

    def test_disabled_mode(self) -> None:
        """Disabled mode is created correctly."""
        mode = CalibrationMode("disabled")
        assert mode.value == "disabled"

    def test_invalid_mode_raises(self) -> None:
        """Invalid mode raises ValueError."""
        with pytest.raises(ValueError):
            CalibrationMode("invalid_mode")

    def test_mode_str(self) -> None:
        """String representation matches value."""
        mode = CalibrationMode("auto")
        assert str(mode) == "auto"

    def test_mode_repr(self) -> None:
        """Repr contains class name and value."""
        mode = CalibrationMode("disabled")
        repr_str = repr(mode)
        assert "CalibrationMode" in repr_str
        assert "disabled" in repr_str


@pytest.mark.integration
class TestTianyanPlatformAuth:
    """Integration tests for platform authentication."""

    def test_login_with_valid_key(
        self, api_key: str | None, domain: str | None
    ) -> None:
        """Login with valid API key succeeds."""
        if not api_key:
            pytest.skip("TIANYAN_API_KEY not set")

        kwargs: dict[str, object] = {"api_key": api_key}
        if domain:
            kwargs["domain"] = domain

        platform = TianyanPlatform.login(**kwargs)
        assert platform is not None
        assert "TianyanPlatform" in repr(platform)

    def test_login_with_invalid_key(self, domain: str | None) -> None:
        """Login with invalid API key raises an error."""
        kwargs: dict[str, object] = {"api_key": "invalid_key_12345"}
        if domain:
            kwargs["domain"] = domain

        with pytest.raises(TianyanError):
            TianyanPlatform.login(**kwargs)

    def test_login_without_save_credentials(
        self, api_key: str | None, domain: str | None
    ) -> None:
        """Login with save_credentials=False does not persist."""
        if not api_key:
            pytest.skip("TIANYAN_API_KEY not set")

        kwargs: dict[str, object] = {"api_key": api_key, "save_credentials": False}
        if domain:
            kwargs["domain"] = domain

        platform = TianyanPlatform.login(**kwargs)
        assert platform is not None

    def test_repr(self, platform: TianyanPlatform) -> None:
        """Platform repr contains URL."""
        repr_str = repr(platform)
        assert "TianyanPlatform" in repr_str
        assert "url" in repr_str.lower()


@pytest.mark.integration
class TestTianyanBackend:
    """Integration tests for backend operations."""

    def test_list_backends(self, platform: TianyanPlatform) -> None:
        """Backends can be listed."""
        backends = platform.list_backends()
        assert isinstance(backends, list)

        for backend in backends:
            assert isinstance(backend, TianyanBackend)
            assert hasattr(backend, "name")
            assert hasattr(backend, "status")
            assert hasattr(backend, "toll")

    def test_get_backend_by_name(self, platform: TianyanPlatform) -> None:
        """Backend can be retrieved by name."""
        backends = platform.list_backends()
        if not backends:
            pytest.skip("No backends to test")

        name = backends[0].name
        backend = platform.get_backend(name)

        assert backend.name == name

    def test_get_nonexistent_backend(self, platform: TianyanPlatform) -> None:
        """Getting non-existent backend raises an error."""
        fake_name = f"nonexistent-backend-{uuid.uuid4()}"

        with pytest.raises(TianyanError):
            platform.get_backend(fake_name)

    def test_backend_properties(self, platform: TianyanPlatform) -> None:
        """Backend has required properties."""
        backends = platform.list_backends()
        if not backends:
            pytest.skip("No backends to test")

        backend = backends[0]

        # Required properties
        assert isinstance(backend.name, str)
        assert len(backend.name) > 0
        assert isinstance(backend.display_name, str)
        assert isinstance(backend.device_type, DeviceType)
        assert backend.device_type.value in (
            "superconducting",
            "photonic",
            "ion_trap",
            "simulator",
        )
        assert backend.device_type == backend.device_type.value
        assert str(backend.device_type) == backend.device_type.value
        assert repr(backend.device_type) == f"DeviceType('{backend.device_type.value}')"
        assert isinstance(backend.status, DeviceStatus)
        assert isinstance(backend.toll, DeviceToll)

        if backend.device_type == "superconducting":
            num_qubits = backend.num_qubits()
            assert isinstance(num_qubits, int)
            assert num_qubits > 0
        else:
            with pytest.raises(
                TianyanError, match="only supported for superconducting"
            ):
                backend.num_qubits()

    def test_is_available(self, available_backend: TianyanBackend) -> None:
        """Available backend reports is_available=True."""
        assert available_backend.is_available() is True

    def test_backend_repr(self, platform: TianyanPlatform) -> None:
        """Backend repr contains useful information."""
        backends = platform.list_backends()
        if not backends:
            pytest.skip("No backends to test")

        repr_str = repr(backends[0])
        assert "TianyanBackend" in repr_str
        assert "name" in repr_str

    def test_device_config(self, available_backend: TianyanBackend) -> None:
        """Device configuration can be retrieved."""
        if available_backend.device_type != "superconducting":
            with pytest.raises(
                TianyanError, match="only supported for superconducting"
            ):
                available_backend.device_config()
            return

        from cqlib.device import Device

        device = available_backend.device_config()
        assert isinstance(device, Device)
        assert hasattr(device, "name")
        assert hasattr(device, "qubits")
        assert hasattr(device, "topology")


@pytest.mark.integration
class TestCircuitSubmission:
    """Integration tests for circuit submission."""

    def test_run_single_circuit(
        self, available_backend: TianyanBackend, simple_circuit: str
    ) -> None:
        """Single circuit can be submitted and executed."""
        task = available_backend.run([simple_circuit], shots=100)

        assert isinstance(task, TaskHandle)
        assert task.device_name == available_backend.name
        assert task.shots == 100
        assert len(task.task_ids) == 1

    def test_run_multiple_circuits(
        self, available_backend: TianyanBackend, simple_circuit: str
    ) -> None:
        """Multiple circuits can be submitted in one batch."""
        circuits = [simple_circuit, "X Q1\nM Q1"]
        task = available_backend.run(circuits, shots=100)

        assert len(task.task_ids) == 2

    def test_run_raw(
        self, available_backend: TianyanBackend, simple_circuit: str
    ) -> None:
        """Raw execution returns uncalibrated counts."""
        task = available_backend.run_raw([simple_circuit], shots=100)

        assert isinstance(task, TaskHandle)

    def test_run_with_mode(
        self, available_backend: TianyanBackend, simple_circuit: str
    ) -> None:
        """Execution with explicit calibration mode."""
        task = available_backend.run_with_mode(
            [simple_circuit], shots=100, mode="disabled"
        )

        assert isinstance(task, TaskHandle)

    def test_run_with_invalid_mode(
        self, available_backend: TianyanBackend, simple_circuit: str
    ) -> None:
        """Invalid calibration mode raises error."""
        with pytest.raises(ValueError):
            available_backend.run_with_mode([simple_circuit], shots=100, mode="invalid")

    def test_task_handle_properties(
        self, available_backend: TianyanBackend, simple_circuit: str
    ) -> None:
        """TaskHandle has expected properties."""
        task = available_backend.run([simple_circuit], shots=100)

        assert isinstance(task.task_ids, list)
        assert all(isinstance(tid, str) for tid in task.task_ids)
        assert task.device_name == available_backend.name
        assert task.shots == 100
        assert isinstance(task.submitted_at, str)

    def test_task_handle_repr(
        self, available_backend: TianyanBackend, simple_circuit: str
    ) -> None:
        """TaskHandle repr contains useful information."""
        task = available_backend.run([simple_circuit], shots=100)
        repr_str = repr(task)

        assert "TaskHandle" in repr_str
        assert "device" in repr_str.lower()
        assert "shots" in repr_str.lower()

    def test_platform_submit(
        self,
        platform: TianyanPlatform,
        available_backend: TianyanBackend,
        simple_circuit: str,
    ) -> None:
        """Circuits can be submitted via platform shortcut."""
        task = platform.submit(
            [simple_circuit],
            shots=100,
            device_name=available_backend.name,
        )

        assert isinstance(task, TaskHandle)
        assert task.device_name == available_backend.name


@pytest.mark.integration
class TestResultRetrieval:
    """Integration tests for result retrieval."""

    @pytest.mark.slow
    def test_wait_for_results(
        self, available_backend: TianyanBackend, simple_circuit: str
    ) -> None:
        """Results can be retrieved via wait()."""
        task = available_backend.run([simple_circuit], shots=100)

        # Wait with reasonable timeout
        results = task.wait(timeout=300.0, poll_interval=5.0)

        assert isinstance(results, list)
        assert len(results) == 1

        result = results[0]
        assert hasattr(result, "task_id")
        assert hasattr(result, "counts")
        assert hasattr(result, "probabilities")
        assert result.shots == 100

    def test_status_non_blocking(
        self, available_backend: TianyanBackend, simple_circuit: str
    ) -> None:
        """Status returns immediately without blocking."""
        task = available_backend.run([simple_circuit], shots=100)

        # Should return immediately, even if results not ready
        results = task.status()

        assert isinstance(results, list)
        # May be empty if results not ready yet

    @pytest.mark.slow
    def test_wait_raw_results(
        self, available_backend: TianyanBackend, simple_circuit: str
    ) -> None:
        """Raw results can be retrieved."""
        task = available_backend.run_raw([simple_circuit], shots=100)

        results = task.wait_raw(timeout=300.0, poll_interval=5.0)

        assert isinstance(results, list)
        assert len(results) == 1

    @pytest.mark.slow
    def test_wait_timeout(
        self, available_backend: TianyanBackend, simple_circuit: str
    ) -> None:
        """Wait with very short timeout may raise error."""
        task = available_backend.run([simple_circuit], shots=100)

        # Very short timeout should fail
        with pytest.raises(TianyanError):
            task.wait(timeout=0.001, poll_interval=0.001)


@pytest.mark.integration
class TestEdgeCases:
    """Tests for edge cases and error conditions."""

    def test_empty_circuit_list(self, available_backend: TianyanBackend) -> None:
        """Reject an empty circuit list."""
        with pytest.raises(TianyanError, match="circuit list must not be empty"):
            available_backend.run([], shots=100)

    def test_zero_shots(
        self, available_backend: TianyanBackend, simple_circuit: str
    ) -> None:
        """Zero shots handling."""
        with pytest.raises(TianyanError):
            available_backend.run([simple_circuit], shots=0)

    def test_negative_shots(
        self, available_backend: TianyanBackend, simple_circuit: str
    ) -> None:
        """Negative shots should raise error."""
        with pytest.raises(OverflowError):
            available_backend.run([simple_circuit], shots=-1)

    def test_invalid_circuit_syntax(self, available_backend: TianyanBackend) -> None:
        """Invalid circuit syntax handling."""
        invalid_circuit = "INVALID_GATE Q1"

        # May fail at submission or execution time
        try:
            task = available_backend.run([invalid_circuit], shots=100)
        except TianyanError:
            return

        with pytest.raises(TianyanError):
            task.wait(timeout=60.0)

    def test_very_long_circuit(self, available_backend: TianyanBackend) -> None:
        """Very long circuit handling."""
        # Create a long circuit (1000 gates)
        long_circuit = "\n".join([f"H Q{i % 10}" for i in range(1000)]) + "\nM Q1"

        # May succeed or fail depending on backend limits
        try:
            task = available_backend.run([long_circuit], shots=10)
            results = task.wait(timeout=300.0)
            assert len(results) == 1
        except TianyanError:
            # Rejection due to circuit size is acceptable
            pass


class TestGateNoise:
    """Offline tests for GateNoise channels."""

    def test_all_gate_noise_factories(self) -> None:
        """All 6 gate noise factories construct valid channels with expected noise_type."""
        bf = GateNoise.bit_flip(0.1)
        pf = GateNoise.phase_flip(0.025)
        pbf = GateNoise.phase_bit_flip(0.05)
        dp1 = GateNoise.depolarizing(0.2)
        dp2 = GateNoise.depolarizing(0.2, num_qubits=2)
        pauli1 = GateNoise.pauli([("X", 0.3), ("I", 0.7)])
        pauli2 = GateNoise.pauli([("xx", 0.4), ("ii", 0.6)], num_qubits=2)
        damp = GateNoise.damping(0.3, 0.4)
        damp_diss = GateNoise.damping(0.3, 0.4, dissipation_state=0.5)

        assert bf.noise_type == "bitflip"
        assert pf.noise_type == "phaseflip"
        assert pbf.noise_type == "phasebitflip"
        assert dp1.noise_type == "depolarizing"
        assert dp2.noise_type == "depolarizing"
        assert pauli1.noise_type == "pauli"
        assert pauli2.noise_type == "pauli"
        assert damp.noise_type == "damping"
        assert damp_diss.noise_type == "damping"

        assert bf == GateNoise.bit_flip(0.1)
        assert bf != pf
        assert dp1 != dp2
        assert copy.copy(bf) == bf
        assert copy.deepcopy(pauli1) == pauli1
        assert "GateNoise.bit_flip(0.1)" in repr(bf)

    def test_invalid_gate_noise_raises_value_error(self) -> None:
        """Out-of-range, >3-decimal, or malformed gate noise raises ValueError."""
        with pytest.raises(ValueError, match=r"\[0\.0, 1\.0\]"):
            GateNoise.bit_flip(-0.1)
        with pytest.raises(ValueError, match=r"\[0\.0, 1\.0\]"):
            GateNoise.bit_flip(1.1)
        with pytest.raises(ValueError, match="3 decimal"):
            GateNoise.bit_flip(0.1234)
        with pytest.raises(ValueError, match="3 decimal"):
            GateNoise.bit_flip(0.1000000000004)
        with pytest.raises(ValueError, match="3 decimal"):
            GateNoise.bit_flip(1e-20)
        with pytest.raises(ValueError, match="3 decimal"):
            GateNoise.bit_flip(5e-19)
        with pytest.raises(ValueError, match="num_qubits"):
            GateNoise.depolarizing(0.1, num_qubits=3)
        with pytest.raises(ValueError, match="num_qubits"):
            GateNoise.depolarizing(0.1, num_qubits=-1)
        with pytest.raises(ValueError, match="must not be empty"):
            GateNoise.pauli([])
        with pytest.raises(ValueError, match="sum to 1.0"):
            GateNoise.pauli([("x", 0.3)])
        with pytest.raises(ValueError, match="invalid Pauli operator"):
            GateNoise.pauli([("xx", 1.0)], num_qubits=1)
        with pytest.raises(ValueError, match="duplicate Pauli operator"):
            GateNoise.pauli([("x", 0.4), ("X", 0.6)])
        with pytest.raises(ValueError, match="3 decimal"):
            GateNoise.damping(0.1234, 0.0, 0.0)
        with pytest.raises(ValueError, match=r"\[0\.0, 1\.0\]"):
            GateNoise.damping(float("nan"), 0.0, 0.0)
        with pytest.raises(ValueError, match=r"\[0\.0, 1\.0\]"):
            GateNoise.damping(0.0, float("inf"), 0.0)
        with pytest.raises(TypeError):
            GateNoise.pauli(["x"])  # type: ignore[list-item]


class TestReadoutNoise:
    """Offline tests for ReadoutNoise confusion matrices."""

    def test_single_and_two_qubit_readout(self) -> None:
        """ReadoutNoise supports 2^n x 2^n matrices and single_qubit helper."""
        r1 = ReadoutNoise.single_qubit(0.1, 0.2)
        assert r1.num_qubits == 1
        assert r1.matrix == [[0.8, 0.2], [0.1, 0.9]]
        assert r1 == ReadoutNoise([[0.8, 0.2], [0.1, 0.9]])
        assert r1 == ReadoutNoise.from_matrix([[0.8, 0.2], [0.1, 0.9]])
        assert copy.copy(r1) == r1
        assert copy.deepcopy(r1) == r1
        assert "ReadoutNoise" in repr(r1)

        mat2 = [
            [0.5, 0.25, 0.125, 0.125],
            [0.125, 0.5, 0.25, 0.125],
            [0.125, 0.125, 0.5, 0.25],
            [0.25, 0.125, 0.125, 0.5],
        ]
        r2 = ReadoutNoise(mat2)
        assert r2.num_qubits == 2
        assert r2.matrix == mat2

        # 3-qubit 8x8 identity confusion matrix
        mat3 = [[1.0 if i == j else 0.0 for j in range(8)] for i in range(8)]
        r3 = ReadoutNoise(mat3)
        assert r3.num_qubits == 3

    def test_invalid_readout_raises_value_error(self) -> None:
        """Invalid dimensions, row sums, IEEE-754 drift, or >3 decimals raise ValueError."""
        with pytest.raises(ValueError, match="2\\^n"):
            ReadoutNoise([])
        with pytest.raises(ValueError, match="2\\^n"):
            ReadoutNoise([[1.0]])
        with pytest.raises(ValueError, match="2\\^n"):
            ReadoutNoise([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]])
        with pytest.raises(ValueError, match="row 1 has length"):
            ReadoutNoise([[0.5, 0.5], [1.0]])
        with pytest.raises(ValueError, match="sum to 1.0"):
            ReadoutNoise([[0.2, 0.7], [0.1, 0.9]])
        with pytest.raises(ValueError, match="IEEE-754"):
            ReadoutNoise(
                [
                    [0.7, 0.1, 0.1, 0.1],
                    [0.125, 0.5, 0.25, 0.125],
                    [0.125, 0.125, 0.5, 0.25],
                    [0.25, 0.125, 0.125, 0.5],
                ]
            )
        with pytest.raises(ValueError, match="3 decimal"):
            ReadoutNoise([[0.8123, 0.1877], [0.1, 0.9]])
        with pytest.raises(ValueError, match="3 decimal"):
            ReadoutNoise.single_qubit(0.1234, 0.1)


class TestTianyanNoiseModel:
    """Offline tests for TianyanNoiseModel assembly and wire serialization."""

    def test_empty_model(self) -> None:
        """Empty model reports len=0, bool=False, and rejects serialization."""
        model = TianyanNoiseModel()
        assert model.is_empty() is True
        assert len(model) == 0
        assert not bool(model)
        assert repr(model) == "TianyanNoiseModel(rules=0)"
        with pytest.raises(ValueError):
            model.to_dict()
        with pytest.raises(ValueError):
            model.to_json()

    def test_full_wire_payload_and_deduplication(self) -> None:
        """All 7 noise types and 3 rule types serialize to exact Tianyan noise + nm JSON."""
        model = TianyanNoiseModel()
        bf = GateNoise.bit_flip(0.1)
        model.add_gate_noise(bf, ["H", "X"], [0, 1])
        model.add_all_qubit_gate_noise(bf, ["cz"])
        model.add_gate_noise(GateNoise.phase_flip(0.025), ["SDG"], [0])
        model.add_all_qubit_gate_noise(GateNoise.phase_bit_flip(0.05), ["y"])
        model.add_all_qubit_gate_noise(
            GateNoise.depolarizing(0.2, num_qubits=2), ["cz"]
        )
        model.add_gate_noise(
            GateNoise.pauli([("XX", 0.3), ("II", 0.7)], num_qubits=2),
            ["CZ"],
            [0, 1],
        )
        model.add_gate_noise(
            GateNoise.damping(0.3, 0.4, dissipation_state=0.5),
            ["rz"],
            [0],
        )
        model.add_readout_noise(ReadoutNoise.single_qubit(0.1, 0.2), [0])

        assert not model.is_empty()
        assert len(model) == 8
        assert bool(model) is True
        assert copy.copy(model) == model
        assert copy.deepcopy(model) == model

        payload = model.to_dict()
        assert payload == json.loads(model.to_json())
        assert payload == {
            "noise": [
                {"id": 0, "noise_type": "bitflip", "data": {"prob": 0.1}},
                {"id": 1, "noise_type": "phaseflip", "data": {"prob": 0.025}},
                {"id": 2, "noise_type": "phasebitflip", "data": {"prob": 0.05}},
                {
                    "id": 3,
                    "noise_type": "depolarizing",
                    "data": {"prob": 0.2, "num_qubits": 2},
                },
                {
                    "id": 4,
                    "noise_type": "pauli",
                    "data": {"num_qubits": 2, "ops": [["xx", 0.3], ["ii", 0.7]]},
                },
                {
                    "id": 5,
                    "noise_type": "damping",
                    "data": {
                        "amplitude_prob": 0.3,
                        "phase_prob": 0.4,
                        "dissipation_state": 0.5,
                    },
                },
                {
                    "id": 6,
                    "noise_type": "readout",
                    "data": {"prob": [[0.8, 0.2], [0.1, 0.9]]},
                },
            ],
            "nm": [
                {"noise_id": 0, "add_type": 0, "gates": ["h", "x"], "qubits": [0, 1]},
                {"noise_id": 0, "add_type": 1, "gates": ["cz"]},
                {"noise_id": 1, "add_type": 0, "gates": ["sd"], "qubits": [0]},
                {"noise_id": 2, "add_type": 1, "gates": ["y"]},
                {"noise_id": 3, "add_type": 1, "gates": ["cz"]},
                {"noise_id": 4, "add_type": 0, "gates": ["cz"], "qubits": [0, 1]},
                {"noise_id": 5, "add_type": 0, "gates": ["rz"], "qubits": [0]},
                {"noise_id": 6, "add_type": 2, "qubits": [0]},
            ],
        }

    def test_rule_validation_errors(self) -> None:
        """Invalid gate lists, negative/duplicate qubits, or arity mismatches raise ValueError."""
        model = TianyanNoiseModel()
        bf = GateNoise.bit_flip(0.1)
        dp2 = GateNoise.depolarizing(0.1, num_qubits=2)
        ro1 = ReadoutNoise.single_qubit(0.1, 0.1)

        with pytest.raises(ValueError, match="gate list must not be empty"):
            model.add_gate_noise(bf, [], [0])
        with pytest.raises(ValueError, match="qubit list must not be empty"):
            model.add_gate_noise(bf, ["x"], [])
        with pytest.raises(ValueError, match="must be in 0"):
            model.add_gate_noise(bf, ["x"], [-1])
        with pytest.raises(ValueError, match="must be in 0"):
            model.add_readout_noise(ro1, [-1])
        with pytest.raises(ValueError, match="duplicate qubit"):
            model.add_gate_noise(bf, ["x"], [1, 1])
        with pytest.raises(ValueError, match="must not be empty"):
            model.add_all_qubit_gate_noise(bf, [""])
        with pytest.raises(ValueError, match="1-qubit gate"):
            model.add_gate_noise(dp2, ["x"], [0, 1])
        with pytest.raises(ValueError, match="3-qubit gate"):
            model.add_gate_noise(dp2, ["CCX"], [0, 1, 2])
        with pytest.raises(ValueError, match="at least 2"):
            model.add_gate_noise(dp2, ["cz"], [0])
        with pytest.raises(ValueError, match="expects 1 qubit"):
            model.add_readout_noise(ro1, [0, 1])
        with pytest.raises(ValueError, match="add_type=0"):
            dup_m = TianyanNoiseModel()
            dup_m.add_gate_noise(bf, ["h"], [0])
            dup_m.add_gate_noise(bf, ["x"], [1])
        with pytest.raises(ValueError, match="add_type=1"):
            dup_m = TianyanNoiseModel()
            dup_m.add_all_qubit_gate_noise(bf, ["h"])
            dup_m.add_all_qubit_gate_noise(bf, ["x"])
        with pytest.raises(ValueError, match="add_type=2"):
            dup_m = TianyanNoiseModel()
            dup_m.add_readout_noise(ro1, [0])
            dup_m.add_readout_noise(ro1, [1])
        with pytest.raises(TypeError):
            model.add_gate_noise("not_a_noise", ["x"], [0])  # type: ignore[arg-type]

        # Pauli rotation aliases normalize identically to QCIS canonical names
        alias_model = TianyanNoiseModel()
        alias_model.add_all_qubit_gate_noise(
            dp2, ["RXX", "PAULI_RXX", "PauliRYY", "rzz"]
        )
        assert alias_model.to_dict()["nm"][0]["gates"] == [
            "paulirxx",
            "pauliryy",
            "paulirzz",
        ]

    def test_five_qubit_grover_compile_and_noise_model(self) -> None:
        """5-qubit Grover search compiles to tianyan_swn native gates and matches noise model."""
        import math

        from cqlib import Circuit, Instruction, MCGate, StandardGate, Statevector
        from cqlib.compile import compile as cq_compile
        from cqlib.ir import qcis

        n_qubits = 5
        target = "10110"
        iterations = int(math.floor(math.pi / 4 * math.sqrt(2**n_qubits)))
        assert iterations == 4

        qubits = list(range(n_qubits))
        mcz = MCGate(n_qubits - 1, StandardGate.Z)

        qc = Circuit(n_qubits)
        for q in qubits:
            qc.h(q)
        for _ in range(iterations):
            for q, bit in enumerate(reversed(target)):
                if bit == "0":
                    qc.x(q)
            qc.append_mc_gate(mcz, qubits)
            for q, bit in enumerate(reversed(target)):
                if bit == "0":
                    qc.x(q)
            for q in qubits:
                qc.h(q)
                qc.x(q)
            qc.append_mc_gate(mcz, qubits)
            for q in qubits:
                qc.x(q)
                qc.h(q)

        native_gates = [
            Instruction.from_standard_gate(getattr(StandardGate, name))
            for name in ["RZ", "X2P", "X2M", "Y2P", "Y2M", "XY2P", "XY2M", "CZ"]
        ]
        compiled_no_meas = cq_compile(qc, target_basis=native_gates)
        probs = Statevector.from_circuit(compiled_no_meas.circuit).probabilities()
        target_index = int(target, 2)
        assert probs[target_index] > 0.99

        for q in qubits:
            qc.measure(q)
        compiled = cq_compile(qc, target_basis=native_gates)
        qcis_str = qcis.dumps(compiled.circuit)
        assert "CZ " in qcis_str
        assert "M Q0" in qcis_str

        one_q = [g.name for g in native_gates if g.standard_gate.num_qubits == 1]
        two_q = [g.name for g in native_gates if g.standard_gate.num_qubits == 2]
        model = TianyanNoiseModel()
        model.add_all_qubit_gate_noise(
            GateNoise.depolarizing(0.002, num_qubits=1), one_q
        )
        model.add_all_qubit_gate_noise(
            GateNoise.depolarizing(0.01, num_qubits=2), two_q
        )
        per_qubit_readout = [
            (0.02, 0.01),
            (0.021, 0.01),
            (0.022, 0.01),
            (0.023, 0.01),
            (0.024, 0.01),
        ]
        for q, (p01, p10) in enumerate(per_qubit_readout):
            model.add_readout_noise(ReadoutNoise.single_qubit(p01, p10), [q])

        payload = model.to_dict()
        assert len(payload["noise"]) == 2 + n_qubits
        assert len(payload["nm"]) == 2 + n_qubits
        assert payload["nm"][0]["gates"] == [
            "rz",
            "x2p",
            "x2m",
            "y2p",
            "y2m",
            "xy2p",
            "xy2m",
        ]
        assert payload["nm"][1]["gates"] == ["cz"]


def test_module_exports() -> None:
    """All expected types are exported from module."""
    import cqlib_tianyan as tianyan

    assert hasattr(tianyan, "TianyanPlatform")
    assert hasattr(tianyan, "TianyanBackend")
    assert hasattr(tianyan, "TaskHandle")
    assert hasattr(tianyan, "TianyanConfig")
    assert hasattr(tianyan, "TianyanError")
    assert hasattr(tianyan, "DeviceStatus")
    assert hasattr(tianyan, "DeviceToll")
    assert hasattr(tianyan, "DeviceType")
    assert hasattr(tianyan, "CalibrationMode")
    assert hasattr(tianyan, "GateNoise")
    assert hasattr(tianyan, "ReadoutNoise")
    assert hasattr(tianyan, "TianyanNoiseModel")


if __name__ == "__main__":
    # Run with: python -m pytest tests/test_cqlib_tianyan.py -v
    pytest.main([__file__, "-v"])
