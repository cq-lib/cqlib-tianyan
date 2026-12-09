// This code is part of Cqlib.
// (C) Copyright China Telecom Quantum Group 2026
// Licensed under the Apache License, Version 2.0.

use crate::auth::Credentials;
use crate::client::TianyanClient;
use crate::config::{
    DEVICE_LIST_PATH, DOWNLOAD_CONFIG_PATH, GATE_CATALOG_PATH, QUERY_RESULT_PATH, SUBMIT_PATH,
};
use crate::device_config::{
    ReadoutCalibrationData, download_device_config, download_device_config_full,
};
use crate::{
    CalibrationMode, DeviceType, GateNoise, ReadoutNoise, SubmitOptions, TaskHandle, TianyanConfig,
    TianyanError, TianyanNoiseModel, TianyanPlatform,
};
use cqlib_core::circuit::{Instruction, StandardGate};
use cqlib_core::device::result::{ExecutionResult, Outcome};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Local HTTP fixture: records requests and serves queued response data.
/// Unexpected requests receive a non-retryable error, including config downloads
/// during simulator execution. Never reads real credentials or contacts the cloud.
struct MockApi {
    client: Arc<TianyanClient>,
    requests: Arc<Mutex<Vec<(String, Value)>>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl MockApi {
    fn new(data: Vec<Value>) -> Self {
        Self::with_responses(data.into_iter().map(sdk_response).collect())
    }

    fn with_responses(responses: Vec<Value>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let config = TianyanConfig {
            scheme: "http".into(),
            domain: listener.local_addr().unwrap().to_string(),
            save_credentials: false,
            auto_refresh: false,
            ..TianyanConfig::default()
        };
        let credentials = Credentials {
            api_key: "test-key".into(),
            access_token: "test-token".into(),
            token_obtained_at: time::OffsetDateTime::now_utc().unix_timestamp(),
        };
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let worker = {
            let requests = requests.clone();
            let stop = stop.clone();
            thread::spawn(move || {
                let mut responses: VecDeque<_> = responses.into();
                while !stop.load(Ordering::Relaxed) {
                    let (mut stream, _) = match listener.accept() {
                        Ok(connection) => connection,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                            continue;
                        }
                        Err(e) => panic!("mock accept failed: {e}"),
                    };
                    // On BSD/macOS the accepted socket inherits O_NONBLOCK from the
                    // listener, which would make reads fail with EAGAIN and render the
                    // read timeout inert; force blocking mode before setting it.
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
                        if let Some((name, value)) = line.split_once(':') {
                            if name.eq_ignore_ascii_case("content-length") {
                                content_length = value.trim().parse().unwrap();
                            }
                        }
                    }
                    let mut body = vec![0; content_length];
                    reader.read_exact(&mut body).unwrap();
                    requests.lock().unwrap().push((
                        first_line.trim().to_string(),
                        serde_json::from_slice(&body).unwrap_or(Value::Null),
                    ));
                    let (status, response) = match responses.pop_front() {
                        Some(value) => ("200 OK", value),
                        None => (
                            "400 Bad Request",
                            json!({"code": 1, "message": "unexpected request"}),
                        ),
                    };
                    let response = response.to_string();
                    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap();
                }
            })
        };
        Self {
            client: Arc::new(TianyanClient::new(config, credentials).unwrap()),
            requests,
            stop,
            worker: Some(worker),
        }
    }

    fn platform(&self) -> TianyanPlatform {
        TianyanPlatform {
            client: self.client.clone(),
        }
    }

    fn assert_paths(&self, expected: &[String]) {
        let actual: Vec<_> = self
            .requests
            .lock()
            .unwrap()
            .iter()
            .map(|(line, _)| line.clone())
            .collect();
        assert_eq!(actual, expected);
    }
}

impl Drop for MockApi {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.worker.take().unwrap().join().unwrap();
    }
}

fn sdk_response(data: Value) -> Value {
    json!({"code": 0, "data": data})
}

fn gate_response(data: Value) -> Value {
    json!({"code": 200, "msg": "操作成功", "data": data})
}

fn devices() -> Value {
    json!([
        {"code": "tianyan_sw", "status": 0},
        {"code": "tianyan_swn", "status": 0},
        {"code": "tianyan-p2000", "status": 0},
        {"code": "tianyan-ion12", "status": 0},
        {"code": "tianyan504", "status": 0}
    ])
}

fn config_data() -> Value {
    json!({
        "overview": {"qubits": ["Q0"], "couplers": [], "coupler_map": {}},
        "readout": {"readoutArray": {
            "|0> readout fidelity": {"qubit_used": ["Q0"], "param_list": [0.8]},
            "|1> readout fidelity": {"qubit_used": ["Q0"], "param_list": [0.9]}
        }}
    })
}

fn result_data() -> Value {
    json!({"experimentResultModelList": [{
        "query_id": "test-task", "resultStatus": [[0], [0], [0], [0], [1]]
    }]})
}

fn handle(api: &MockApi, name: &str, mode: CalibrationMode) -> TaskHandle {
    TaskHandle {
        task_ids: vec!["test-task".into()],
        device_name: name.into(),
        shots: 4,
        submitted_at: time::OffsetDateTime::now_utc(),
        calibration_mode: mode,
        client: api.client.clone(),
    }
}

fn calibration_data() -> ReadoutCalibrationData {
    crate::device_config::extract_readout_calibration(&config_data()).unwrap()
}

fn assert_raw(results: &[ExecutionResult]) {
    assert_eq!(results.len(), 1);
    assert_eq!(
        results[0].counts()[&Outcome::from_bitstring("0").unwrap()],
        3
    );
    assert_eq!(
        results[0].counts()[&Outcome::from_bitstring("1").unwrap()],
        1
    );
}

#[test]
fn non_superconducting_config_access_never_sends_download_requests() {
    let api = MockApi::new(vec![devices()]);
    for backend in api.platform().list_backends().unwrap() {
        if backend.device_type == DeviceType::Superconducting {
            continue;
        }
        assert!(matches!(
            backend.num_qubits(),
            Err(TianyanError::InvalidInput(_))
        ));
        assert!(matches!(
            backend.with_device(|_| ()),
            Err(TianyanError::InvalidInput(_))
        ));
        assert!(matches!(
            backend.readout_calibration_data(),
            Err(TianyanError::InvalidInput(_))
        ));
    }
    for name in [
        "tianyan_sw",
        "tianyan-p2000",
        "tianyan-ion12",
        "supremacy_sample",
    ] {
        assert!(matches!(
            download_device_config(&api.client, name),
            Err(TianyanError::InvalidInput(_))
        ));
        assert!(matches!(
            download_device_config_full(&api.client, name),
            Err(TianyanError::InvalidInput(_))
        ));
    }
    api.assert_paths(&[format!("GET {DEVICE_LIST_PATH} HTTP/1.1")]);
}

#[test]
fn superconducting_config_is_downloaded_and_cached() {
    let api = MockApi::new(vec![devices(), config_data()]);
    let backend = api.platform().get_backend("tianyan504").unwrap();
    assert_eq!(backend.num_qubits().unwrap(), 1);
    assert!(backend.readout_calibration_data().unwrap().is_some());
    api.assert_paths(&[
        format!("GET {DEVICE_LIST_PATH} HTTP/1.1"),
        format!("GET {DOWNLOAD_CONFIG_PATH}/tianyan504 HTTP/1.1"),
    ]);
}

#[test]
fn native_gates_follow_the_platform_catalog() {
    for (base_gate, expected) in [
        (
            json!([{"qcis": "H", "bitWidth": 1, "type": 0}]),
            vec![Instruction::Standard(StandardGate::H)],
        ),
        (
            // The live catalog gives RZ and CZ the same width despite different arities.
            json!([
                {"qcis": "RZ", "bitWidth": 504, "type": 0},
                {"qcis": "CZ", "bitWidth": 504, "type": 0},
                {"qcis": "FSIM", "bitWidth": 105, "type": 0}
            ]),
            vec![
                Instruction::Standard(StandardGate::RZ),
                Instruction::Standard(StandardGate::CZ),
                Instruction::Standard(StandardGate::FSIM),
            ],
        ),
    ] {
        let api = MockApi::with_responses(vec![
            sdk_response(Value::String(config_data().to_string())),
            gate_response(json!([{
                "code": "tianyan504",
                "baseGate": base_gate,
                "derivativeGate": [{"qcis": "CX", "bitWidth": 504, "type": 1}]
            }])),
        ]);
        let (device, calibration) = download_device_config_full(&api.client, "tianyan504").unwrap();
        assert_eq!(device.native_gates(), expected);
        assert!(calibration.is_some());
        api.assert_paths(&[
            format!("GET {DOWNLOAD_CONFIG_PATH}/tianyan504 HTTP/1.1"),
            format!("GET {GATE_CATALOG_PATH} HTTP/1.1"),
        ]);
    }
}

#[test]
fn gate_catalog_is_loaded_once_for_concurrent_backend_config_reads() {
    let api = MockApi::with_responses(vec![
        sdk_response(json!([
            {"code": "tianyan504", "status": 0},
            {"code": "tianyan176", "status": 0}
        ])),
        sdk_response(config_data()),
        sdk_response(config_data()),
        gate_response(json!([
            {"code": "tianyan504", "baseGate": [
                {"qcis": "H", "bitWidth": 1, "type": 0},
                {"qcis": "M", "bitWidth": 1, "type": 0},
                {"qcis": "unknown-composite", "bitWidth": 2, "type": 2}
            ]},
            {"code": "tianyan176", "baseGate": [
                {"qcis": "SD", "bitWidth": 1, "type": 0},
                {"qcis": "SDG", "bitWidth": 1, "type": 0},
                {"qcis": "TD", "bitWidth": 1, "type": 0}
            ]}
        ])),
    ]);
    let backends = api.platform().list_backends().unwrap();
    api.assert_paths(&[format!("GET {DEVICE_LIST_PATH} HTTP/1.1")]);

    // Preload hardware so both concurrent calls start with a cold catalog.
    let [first, second] = backends.as_slice() else {
        panic!("expected two backends");
    };
    for backend in &backends {
        assert_eq!(backend.num_qubits().unwrap(), 1);
    }
    let start = std::sync::Barrier::new(2);
    thread::scope(|scope| {
        let first = scope.spawn(|| {
            start.wait();
            first
                .with_device(|device| device.native_gates().to_vec())
                .unwrap()
        });
        let second = scope.spawn(|| {
            start.wait();
            second
                .with_device(|device| device.native_gates().to_vec())
                .unwrap()
        });
        assert_eq!(
            first.join().unwrap(),
            vec![Instruction::Standard(StandardGate::H)]
        );
        assert_eq!(
            second.join().unwrap(),
            vec![
                Instruction::Standard(StandardGate::SDG),
                Instruction::Standard(StandardGate::TDG)
            ]
        );
    });
    api.assert_paths(&[
        format!("GET {DEVICE_LIST_PATH} HTTP/1.1"),
        format!("GET {DOWNLOAD_CONFIG_PATH}/tianyan504 HTTP/1.1"),
        format!("GET {DOWNLOAD_CONFIG_PATH}/tianyan176 HTTP/1.1"),
        format!("GET {GATE_CATALOG_PATH} HTTP/1.1"),
    ]);
}

#[test]
fn failed_gate_catalog_download_can_be_retried_without_redownloading_hardware() {
    let api = MockApi::with_responses(vec![
        sdk_response(devices()),
        sdk_response(config_data()),
        json!({"code": 0, "msg": "wrong success code", "data": []}),
        gate_response(json!([{"code": "tianyan504", "baseGate": [
            {"qcis": "CZ", "bitWidth": 2, "type": 0}
        ]}])),
    ]);
    let backend = api.platform().get_backend("tianyan504").unwrap();
    assert!(matches!(
        backend.with_device(|_| ()),
        Err(TianyanError::Api { code: 0, message }) if message == "wrong success code"
    ));
    assert_eq!(backend.num_qubits().unwrap(), 1);
    for backend in [&backend, &backend.clone()] {
        let gates = backend
            .with_device(|device| device.native_gates().to_vec())
            .unwrap();
        assert_eq!(gates, vec![Instruction::Standard(StandardGate::CZ)]);
    }
    api.assert_paths(&[
        format!("GET {DEVICE_LIST_PATH} HTTP/1.1"),
        format!("GET {DOWNLOAD_CONFIG_PATH}/tianyan504 HTTP/1.1"),
        format!("GET {GATE_CATALOG_PATH} HTTP/1.1"),
        format!("GET {GATE_CATALOG_PATH} HTTP/1.1"),
    ]);
}

#[test]
fn invalid_native_gate_data_identifies_the_device() {
    let api = MockApi::with_responses(vec![gate_response(json!([
        {"code": "tianyan-empty", "baseGate": []},
        {"code": "tianyan-no-gates"},
        {"code": "tianyan-unknown-gate", "baseGate": [
            {"qcis": "UNKNOWN", "bitWidth": 1, "type": 0}
        ]},
        {"code": "tianyan-malformed-gates", "baseGate": {}},
        {"code": "tianyan-three-qubit-gate", "baseGate": [
            {"qcis": "CCX", "bitWidth": 3, "type": 0}
        ]}
    ]))]);
    for (device, cause) in [
        ("tianyan-missing", "missing from the gate catalog"),
        ("tianyan-empty", "no standard native gates"),
        ("tianyan-no-gates", "missing baseGate"),
        ("tianyan-unknown-gate", "UNKNOWN"),
        ("tianyan-malformed-gates", "invalid baseGate"),
        ("tianyan-three-qubit-gate", "unsupported arity 3"),
    ] {
        let error = api.client.native_gates_for(device).unwrap_err().to_string();
        assert!(error.contains(device) && error.contains(cause), "{error}");
    }
    api.assert_paths(&[format!("GET {GATE_CATALOG_PATH} HTTP/1.1")]);
}

#[test]
fn unsupported_submissions_fail_before_http_in_all_modes() {
    let api = MockApi::new(vec![devices()]);
    let platform = api.platform();
    for backend in platform.list_backends().unwrap() {
        if backend.device_type == DeviceType::Superconducting {
            continue;
        }
        for mode in [
            CalibrationMode::Auto,
            CalibrationMode::Enabled,
            CalibrationMode::Disabled,
        ] {
            if backend.device_type == DeviceType::Simulator && mode != CalibrationMode::Enabled {
                continue;
            }
            let error = backend
                .run_with_mode(vec!["M Q0".into()], 4, mode)
                .unwrap_err();
            assert!(matches!(error, TianyanError::InvalidInput(_)));
            assert!(error.to_string().contains(&backend.name));
        }
    }
    for name in ["tianyan-p2000", "tianyan-ion12", "supremacy_sample"] {
        assert!(platform.submit(vec!["M Q0".into()], 4, name).is_err());
    }
    api.assert_paths(&[format!("GET {DEVICE_LIST_PATH} HTTP/1.1")]);
}

#[test]
fn simulator_submission_and_wait_skip_configuration_download() {
    for mode in [CalibrationMode::Auto, CalibrationMode::Disabled] {
        let api = MockApi::new(vec![
            devices(),
            json!({"query_ids": ["test-task"]}),
            result_data(),
        ]);
        let backend = api.platform().get_backend("tianyan_sw").unwrap();
        let task = backend.run_with_mode(vec!["M Q0".into()], 4, mode).unwrap();
        assert_eq!(task.calibration_mode, mode);
        assert_raw(&task.wait(Duration::from_secs(1), Duration::ZERO).unwrap());
        api.assert_paths(&[
            format!("GET {DEVICE_LIST_PATH} HTTP/1.1"),
            format!("POST {SUBMIT_PATH} HTTP/1.1"),
            format!("POST {QUERY_RESULT_PATH} HTTP/1.1"),
        ]);
        assert_eq!(
            api.requests.lock().unwrap()[1].1["computerCode"],
            "tianyan_sw"
        );
    }
}

#[test]
fn superconducting_wait_downloads_and_applies_calibration() {
    for mode in [CalibrationMode::Auto, CalibrationMode::Enabled] {
        let api = MockApi::new(vec![
            json!({"query_ids": ["test-task"]}),
            config_data(),
            result_data(),
        ]);
        let mut task = api
            .platform()
            .submit(vec!["M Q0".into()], 4, "tianyan504")
            .unwrap();
        task.calibration_mode = mode;
        let results = task.wait(Duration::from_secs(1), Duration::ZERO).unwrap();
        assert_eq!(
            results[0].counts()[&Outcome::from_bitstring("0").unwrap()],
            4
        );
        api.assert_paths(&[
            format!("POST {SUBMIT_PATH} HTTP/1.1"),
            format!("GET {DOWNLOAD_CONFIG_PATH}/tianyan504 HTTP/1.1"),
            format!("POST {QUERY_RESULT_PATH} HTTP/1.1"),
        ]);
    }
}

#[test]
fn explicit_calibration_apis_respect_type_and_disabled_mode() {
    for (name, mode) in [
        ("tianyan_sw", CalibrationMode::Auto),
        ("tianyan-p2000", CalibrationMode::Auto),
        ("tianyan-ion12", CalibrationMode::Auto),
        ("tianyan504", CalibrationMode::Disabled),
    ] {
        let api = MockApi::new(vec![result_data(); 3]);
        let task = handle(&api, name, mode);
        assert_raw(&task.status_with_calibration(&calibration_data()).unwrap());
        assert_raw(
            &task
                .wait_with_calibration(Duration::from_secs(1), Duration::ZERO, &calibration_data())
                .unwrap(),
        );
        assert_raw(
            &task
                .wait_calibrated(Duration::from_secs(1), Duration::ZERO)
                .unwrap(),
        );
        api.assert_paths(&vec![format!("POST {QUERY_RESULT_PATH} HTTP/1.1"); 3]);
    }
}

#[test]
fn enabling_calibration_on_existing_non_superconducting_tasks_fails_before_http() {
    let api = MockApi::new(vec![]);
    for name in ["tianyan_sw", "tianyan-p2000", "tianyan-ion12"] {
        let mut task = handle(&api, name, CalibrationMode::Auto);
        task.calibration_mode = CalibrationMode::Enabled;
        assert!(matches!(
            task.wait(Duration::ZERO, Duration::ZERO),
            Err(TianyanError::InvalidInput(_))
        ));
        assert!(matches!(
            task.wait_calibrated(Duration::ZERO, Duration::ZERO),
            Err(TianyanError::InvalidInput(_))
        ));
        assert!(matches!(
            task.status_with_calibration(&calibration_data()),
            Err(TianyanError::InvalidInput(_))
        ));
        assert!(matches!(
            task.wait_with_calibration(Duration::ZERO, Duration::ZERO, &calibration_data()),
            Err(TianyanError::InvalidInput(_))
        ));
    }
    api.assert_paths(&[]);
}

#[test]
fn superconducting_missing_calibration_falls_back_only_in_auto_mode() {
    let config = json!({"overview": {"qubits": ["Q0"], "couplers": [], "coupler_map": {}}});
    let api = MockApi::new(vec![config.clone(), result_data(), config]);
    let mut task = handle(&api, "tianyan504", CalibrationMode::Auto);
    assert_raw(&task.wait(Duration::from_secs(1), Duration::ZERO).unwrap());
    task.calibration_mode = CalibrationMode::Enabled;
    assert!(matches!(
        task.wait(Duration::ZERO, Duration::ZERO),
        Err(TianyanError::InvalidInput(_))
    ));
    api.assert_paths(&[
        format!("GET {DOWNLOAD_CONFIG_PATH}/tianyan504 HTTP/1.1"),
        format!("POST {QUERY_RESULT_PATH} HTTP/1.1"),
        format!("GET {DOWNLOAD_CONFIG_PATH}/tianyan504 HTTP/1.1"),
    ]);
}

fn sample_noise_model() -> TianyanNoiseModel {
    let mut model = TianyanNoiseModel::new();
    model
        .add_gate_noise(GateNoise::bit_flip(0.1).unwrap(), ["X"], [0])
        .unwrap()
        .add_readout_noise(ReadoutNoise::single_qubit(0.1, 0.2).unwrap(), [0])
        .unwrap();
    model
}

#[test]
fn tianyan_swn_submission_sends_noise_and_nm_and_skips_config_download() {
    let api = MockApi::new(vec![
        devices(),
        json!({"query_ids": ["swn-task-1"]}),
        result_data(),
        json!({"query_ids": ["swn-task-2"]}),
        result_data(),
    ]);
    let platform = api.platform();
    let backend = platform.get_backend("tianyan_swn").unwrap();
    assert_eq!(backend.device_type, DeviceType::Simulator);

    let model = sample_noise_model();
    let task1 = backend
        .run_with_noise(vec!["X Q0\nM Q0".into()], 4, model.clone())
        .unwrap();
    assert_raw(&task1.wait(Duration::from_secs(1), Duration::ZERO).unwrap());

    let task2 = platform
        .submit_with_noise(vec!["X Q0\nM Q0".into()], 4, "tianyan_swn", model)
        .unwrap();
    assert_raw(&task2.wait(Duration::from_secs(1), Duration::ZERO).unwrap());

    api.assert_paths(&[
        format!("GET {DEVICE_LIST_PATH} HTTP/1.1"),
        format!("POST {SUBMIT_PATH} HTTP/1.1"),
        format!("POST {QUERY_RESULT_PATH} HTTP/1.1"),
        format!("POST {SUBMIT_PATH} HTTP/1.1"),
        format!("POST {QUERY_RESULT_PATH} HTTP/1.1"),
    ]);

    let requests = api.requests.lock().unwrap();
    for idx in [1, 3] {
        let body = &requests[idx].1;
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
}

#[test]
fn tianyan_swn_batch_split_repeats_noise_payload_across_chunks() {
    let first_ids: Vec<String> = (0..50).map(|i| format!("q-{i}")).collect();
    let api = MockApi::new(vec![
        json!({"query_ids": first_ids}),
        json!({"query_ids": ["q-50"]}),
    ]);
    let circuits: Vec<crate::CircuitInput> = (0..51).map(|_| "X Q0\nM Q0".into()).collect();
    let task = api
        .platform()
        .submit_with_noise(circuits, 100, "tianyan_swn", sample_noise_model())
        .unwrap();
    assert_eq!(task.task_ids.len(), 51);
    api.assert_paths(&[
        format!("POST {SUBMIT_PATH} HTTP/1.1"),
        format!("POST {SUBMIT_PATH} HTTP/1.1"),
    ]);
    let requests = api.requests.lock().unwrap();
    assert!(requests[0].1["noise"].is_array());
    assert!(requests[0].1["nm"].is_array());
    assert_eq!(requests[0].1["noise"], requests[1].1["noise"]);
    assert_eq!(requests[0].1["nm"], requests[1].1["nm"]);
}

#[test]
fn tianyan_swn_requires_non_empty_noise_model_before_http() {
    let api = MockApi::new(vec![devices()]);
    let platform = api.platform();
    let backend = platform.get_backend("tianyan_swn").unwrap();

    // Missing noise model (language-neutral error wording for Rust/C/Python bindings)
    let err = backend.run(vec!["X Q0\nM Q0".into()], 100).unwrap_err();
    assert!(matches!(err, TianyanError::InvalidInput(_)));
    let err_msg = err.to_string();
    assert!(err_msg.contains("requires a non-empty TianyanNoiseModel"));
    assert!(!err_msg.contains("run_with_noise"));
    assert!(!err_msg.contains("submit_with_noise"));

    let err = platform
        .submit(vec!["X Q0\nM Q0".into()], 100, "tianyan_swn")
        .unwrap_err();
    assert!(matches!(err, TianyanError::InvalidInput(_)));
    assert!(
        err.to_string()
            .contains("requires a non-empty TianyanNoiseModel")
    );

    // Empty noise model
    let err = backend
        .run_with_noise(vec!["X Q0\nM Q0".into()], 100, TianyanNoiseModel::new())
        .unwrap_err();
    assert!(matches!(err, TianyanError::InvalidInput(_)));
    assert!(err.to_string().contains("at least one noise rule"));

    let err = platform
        .submit_with_noise(
            vec!["X Q0\nM Q0".into()],
            100,
            "tianyan_swn",
            TianyanNoiseModel::new(),
        )
        .unwrap_err();
    assert!(matches!(err, TianyanError::InvalidInput(_)));
    assert!(err.to_string().contains("at least one noise rule"));

    // Enabled calibration mode rejected even when a valid noise model is supplied
    let opts = SubmitOptions::new()
        .with_calibration_mode(CalibrationMode::Enabled)
        .with_noise(sample_noise_model());
    let err = backend
        .run_with_options(vec!["X Q0\nM Q0".into()], 100, opts)
        .unwrap_err();
    assert!(matches!(err, TianyanError::InvalidInput(_)));
    assert!(err.to_string().contains("superconducting"));

    // Only the initial list_backends request should have occurred.
    api.assert_paths(&[format!("GET {DEVICE_LIST_PATH} HTTP/1.1")]);
}

#[test]
fn tianyan_swn_accepts_disabled_calibration_mode_with_noise() {
    let api = MockApi::new(vec![json!({"query_ids": ["swn-dis-1"]}), result_data()]);
    let opts = SubmitOptions::new()
        .with_calibration_mode(CalibrationMode::Disabled)
        .with_noise(sample_noise_model());
    let task = api
        .platform()
        .submit_with_options(vec!["X Q0\nM Q0".into()], 4, "tianyan_swn", opts)
        .unwrap();
    assert_eq!(task.calibration_mode, CalibrationMode::Disabled);
    assert_raw(&task.wait(Duration::from_secs(1), Duration::ZERO).unwrap());
    api.assert_paths(&[
        format!("POST {SUBMIT_PATH} HTTP/1.1"),
        format!("POST {QUERY_RESULT_PATH} HTTP/1.1"),
    ]);
}

#[test]
fn noise_model_is_rejected_on_non_noisy_backends_before_http() {
    let api = MockApi::new(vec![devices()]);
    let platform = api.platform();
    let model = sample_noise_model();

    for backend in platform.list_backends().unwrap() {
        if backend.name == "tianyan_swn" {
            continue;
        }
        let err = backend
            .run_with_noise(vec!["X Q0\nM Q0".into()], 100, model.clone())
            .unwrap_err();
        assert!(matches!(err, TianyanError::InvalidInput(_)));
        assert!(err.to_string().contains(&backend.name));
    }

    for name in ["tianyan_sw", "tianyan504", "tianyan-p2000", "tianyan-ion12"] {
        assert!(matches!(
            platform.submit_with_noise(vec!["X Q0\nM Q0".into()], 100, name, model.clone()),
            Err(TianyanError::InvalidInput(_))
        ));
    }

    // Standard non-noisy submission omits `noise` and `nm` keys completely.
    let api2 = MockApi::new(vec![json!({"query_ids": ["sw-1"]})]);
    api2.platform()
        .submit(vec!["M Q0".into()], 10, "tianyan_sw")
        .unwrap();
    let body = &api2.requests.lock().unwrap()[0].1;
    assert!(body.get("noise").is_none());
    assert!(body.get("nm").is_none());

    api.assert_paths(&[format!("GET {DEVICE_LIST_PATH} HTTP/1.1")]);
}

#[test]
fn tianyan_swn_native_gates_and_five_qubit_grover_compile_submit() {
    use cqlib_core::circuit::{Circuit, MCGate, Qubit};
    use cqlib_core::compile::resource::ResourcePolicy;
    use cqlib_core::compile::{CompileConfig, CompileMode, CompileTarget, compile};

    let swn_catalog = gate_response(json!([{
        "code": "tianyan_swn",
        "baseGate": [
            {"qcis": "RZ", "bitWidth": 16, "type": 0},
            {"qcis": "X2P", "bitWidth": 16, "type": 0},
            {"qcis": "X2M", "bitWidth": 16, "type": 0},
            {"qcis": "Y2P", "bitWidth": 16, "type": 0},
            {"qcis": "Y2M", "bitWidth": 16, "type": 0},
            {"qcis": "XY2P", "bitWidth": 16, "type": 0},
            {"qcis": "XY2M", "bitWidth": 16, "type": 0},
            {"qcis": "I", "bitWidth": 16, "type": 0},
            {"qcis": "CZ", "bitWidth": 16, "type": 0},
            {"qcis": "M", "bitWidth": 16, "type": 0}
        ]
    }]));

    let api = MockApi::with_responses(vec![
        sdk_response(devices()),
        swn_catalog,
        sdk_response(json!({"query_ids": ["swn-grover-1"]})),
    ]);
    let backend = api.platform().get_backend("tianyan_swn").unwrap();
    let native_gates = backend.native_gates().unwrap();
    assert_eq!(
        native_gates,
        vec![
            Instruction::Standard(StandardGate::RZ),
            Instruction::Standard(StandardGate::X2P),
            Instruction::Standard(StandardGate::X2M),
            Instruction::Standard(StandardGate::Y2P),
            Instruction::Standard(StandardGate::Y2M),
            Instruction::Standard(StandardGate::XY2P),
            Instruction::Standard(StandardGate::XY2M),
            Instruction::Standard(StandardGate::CZ),
        ]
    );

    // Build a 5-qubit Grover search circuit targeting |10101> (4 iterations).
    let n_qubits = 5usize;
    let target = "10101";
    let iterations =
        ((std::f64::consts::FRAC_PI_4) * ((1usize << n_qubits) as f64).sqrt()).floor() as usize;
    assert_eq!(iterations, 4);

    let qubits: Vec<Qubit> = (0..n_qubits as u32).map(Qubit::new).collect();
    let mcz = Instruction::McGate(Box::new(MCGate::new((n_qubits - 1) as u8, StandardGate::Z)));

    let mut qc = Circuit::new(n_qubits);
    for &q in &qubits {
        qc.h(q).unwrap();
    }
    for _ in 0..iterations {
        for (q, bit) in qubits.iter().zip(target.chars().rev()) {
            if bit == '0' {
                qc.x(*q).unwrap();
            }
        }
        qc.append(mcz.clone(), qubits.clone(), std::iter::empty(), None)
            .unwrap();
        for (q, bit) in qubits.iter().zip(target.chars().rev()) {
            if bit == '0' {
                qc.x(*q).unwrap();
            }
        }
        for &q in &qubits {
            qc.h(q).unwrap();
            qc.x(q).unwrap();
        }
        qc.append(mcz.clone(), qubits.clone(), std::iter::empty(), None)
            .unwrap();
        for &q in &qubits {
            qc.x(q).unwrap();
            qc.h(q).unwrap();
        }
    }
    for &q in &qubits {
        qc.measure(q).unwrap();
    }

    // Compile the Grover circuit to the backend's native gate set.
    let compiled = compile(
        &qc,
        CompileConfig {
            mode: CompileMode::Normal,
            target: CompileTarget::Basis(native_gates.clone()),
            resource_policy: ResourcePolicy::default(),
        },
    )
    .unwrap();

    // Build TianyanNoiseModel dynamically from the backend's native 1Q and 2Q gates.
    let one_q: Vec<StandardGate> = native_gates
        .iter()
        .filter_map(|inst| match inst {
            Instruction::Standard(g) if g.num_qubits() == 1 => Some(*g),
            _ => None,
        })
        .collect();
    let two_q: Vec<StandardGate> = native_gates
        .iter()
        .filter_map(|inst| match inst {
            Instruction::Standard(g) if g.num_qubits() == 2 => Some(*g),
            _ => None,
        })
        .collect();

    let mut model = TianyanNoiseModel::new();
    model
        .add_all_qubit_gate_noise(GateNoise::depolarizing(0.002, 1).unwrap(), one_q)
        .unwrap()
        .add_all_qubit_gate_noise(GateNoise::depolarizing(0.01, 2).unwrap(), two_q)
        .unwrap();
    let per_qubit_readout = [
        (0.02, 0.01),
        (0.021, 0.01),
        (0.022, 0.01),
        (0.023, 0.01),
        (0.024, 0.01),
    ];
    for (q, &(p01, p10)) in per_qubit_readout.iter().enumerate() {
        model
            .add_readout_noise(ReadoutNoise::single_qubit(p01, p10).unwrap(), [q as u32])
            .unwrap();
    }

    let task = backend
        .run_with_noise(vec![compiled.circuit.into()], 2000, model)
        .unwrap();
    assert_eq!(task.task_ids, vec!["swn-grover-1"]);

    // Verify no hardware config download was attempted for tianyan_swn.
    api.assert_paths(&[
        format!("GET {DEVICE_LIST_PATH} HTTP/1.1"),
        format!("GET {GATE_CATALOG_PATH} HTTP/1.1"),
        format!("POST {SUBMIT_PATH} HTTP/1.1"),
    ]);
    let submit_body = &api.requests.lock().unwrap()[2].1;
    let qcis = submit_body["circuit"][0].as_str().unwrap();
    assert!(qcis.contains("CZ "));
    assert!(!qcis.contains("CCX "));
    assert_eq!(submit_body["computerCode"], "tianyan_swn");
    assert!(submit_body["noise"].is_array());
    assert!(submit_body["nm"].is_array());
}
