/*
 * This code is part of Cqlib.
 *
 * (C) Copyright China Telecom Quantum Group 2026
 *
 * This code is licensed under the Apache License, Version 2.0.
 *
 * test_api.c — Offline (no network) tests for the Tianyan C API.
 *
 * Tests covered:
 *   1. NULL-safety: all API functions tolerate NULL arguments.
 *   2. Error paths: invalid API key and FFI boundary checks set last_error.
 *   3. String lifecycle: tianyan_string_free and native_gates_free handle NULL safely.
 *   4. Result list bounds: out-of-bounds index returns safe defaults.
 *   5. Noise models: all 7 channels, 3 rule types, IEEE-754 readout checks,
 *      wire JSON serialization, borrowed-clone ownership, and submit options.
 *
 * Build and run (after `cargo build -p binding-c`):
 *
 *   cc -I../include test_api.c \
 *      ../../../target/debug/libcqlib_tianyan_c.a \
 *      -o test_api && ./test_api
 *
 * All tests must print "PASS" for the suite to succeed.
 */

#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "../include/cqlib_tianyan.h"

/* ── Minimal test harness ───────────────────────────────────────────────── */

static int tests_run = 0;
static int tests_failed = 0;

#define TEST(name)                \
    do {                          \
        printf("  %-60s ", name); \
        tests_run++;              \
    } while (0)

#define PASS()            \
    do {                  \
        printf("PASS\n"); \
    } while (0)

#define FAIL(msg)                   \
    do {                            \
        printf("FAIL — %s\n", msg); \
        tests_failed++;             \
    } while (0)

#define EXPECT_NULL(expr, msg) \
    do {                       \
        if ((expr) != NULL) {  \
            FAIL(msg);         \
        } else {               \
            PASS();            \
        }                      \
    } while (0)

#define EXPECT_NOT_NULL(expr, msg) \
    do {                           \
        if ((expr) == NULL) {      \
            FAIL(msg);             \
        } else {                   \
            PASS();                \
        }                          \
    } while (0)

#define EXPECT_ZERO(expr, msg) \
    do {                       \
        if ((expr) != 0) {     \
            FAIL(msg);         \
        } else {               \
            PASS();            \
        }                      \
    } while (0)

#define EXPECT_FALSE(expr, msg) \
    do {                        \
        if ((expr) != 0) {      \
            FAIL(msg);          \
        } else {                \
            PASS();             \
        }                       \
    } while (0)

/* ── Test sections ──────────────────────────────────────────────────────── */

static void test_null_safety(void) {
    printf("\n[NULL-safety tests]\n");

    /* Platform */
    TEST("tianyan_platform_free(NULL)");
    tianyan_platform_free(NULL);
    PASS();

    TEST("tianyan_platform_login(NULL) returns NULL");
    EXPECT_NULL(tianyan_platform_login(NULL), "should be NULL");

    TEST("tianyan_platform_from_credentials() with no cred file (error path)");
    TianyanPlatformC* p = tianyan_platform_from_credentials();
    /* May succeed if creds exist on disk; we just check it doesn't crash. */
    if (p) {
        tianyan_platform_free(p);
    }
    PASS();

    TEST("tianyan_platform_list_backends(NULL, ...) returns NULL");
    size_t len = 99;
    EXPECT_NULL(tianyan_platform_list_backends(NULL, &len), "should be NULL");

    TEST("tianyan_platform_get_backend(NULL, ...) returns NULL");
    EXPECT_NULL(tianyan_platform_get_backend(NULL, "x"), "should be NULL");

    TEST("tianyan_platform_submit(NULL, ...) returns NULL");
    EXPECT_NULL(tianyan_platform_submit(NULL, NULL, 0, 0, "x"), "should be NULL");

    TEST("tianyan_platform_submit_with_options(NULL, ...) returns NULL");
    EXPECT_NULL(tianyan_platform_submit_with_options(NULL, NULL, 0, 0, "x", NULL),
                "should be NULL");

    TEST("tianyan_platform_submit_with_noise(NULL, ...) returns NULL");
    EXPECT_NULL(tianyan_platform_submit_with_noise(NULL, NULL, 0, 0, "x", NULL), "should be NULL");

    /* Backend */
    TEST("tianyan_backend_free(NULL)");
    tianyan_backend_free(NULL);
    PASS();

    TEST("tianyan_backend_list_free(NULL, 0)");
    tianyan_backend_list_free(NULL, 0);
    PASS();

    TEST("tianyan_backend_name(NULL) returns NULL");
    EXPECT_NULL(tianyan_backend_name(NULL), "should be NULL");

    TEST("tianyan_backend_display_name(NULL) returns NULL");
    EXPECT_NULL(tianyan_backend_display_name(NULL), "should be NULL");

    TEST("tianyan_backend_device_type(NULL) returns -1");
    {
        int type = tianyan_backend_device_type(NULL);
        if (type != -1) {
            FAIL("expected -1");
        } else {
            PASS();
        }
    }

    TEST("tianyan_backend_status(NULL) returns -1");
    {
        int s = tianyan_backend_status(NULL);
        if (s != -1) {
            FAIL("expected -1");
        } else {
            PASS();
        }
    }

    TEST("tianyan_backend_toll(NULL) returns -1");
    {
        int t = tianyan_backend_toll(NULL);
        if (t != -1) {
            FAIL("expected -1");
        } else {
            PASS();
        }
    }

    TEST("tianyan_backend_is_available(NULL) returns false");
    EXPECT_FALSE(tianyan_backend_is_available(NULL), "should be false");

    TEST("tianyan_backend_num_qubits(NULL, &out) returns false");
    {
        size_t n = 123;
        EXPECT_FALSE(tianyan_backend_num_qubits(NULL, &n), "should be false");
    }

    TEST("tianyan_backend_num_qubits(NULL, NULL) returns false");
    EXPECT_FALSE(tianyan_backend_num_qubits(NULL, NULL), "should be false");

    TEST("tianyan_backend_native_gates(NULL, ...) returns NULL");
    size_t n_gates = 0;
    EXPECT_NULL(tianyan_backend_native_gates(NULL, &n_gates), "should be NULL");

    TEST("tianyan_backend_native_gates_free(NULL, 0)");
    tianyan_backend_native_gates_free(NULL, 0);
    PASS();

    TEST("tianyan_backend_run(NULL, ...) returns NULL");
    EXPECT_NULL(tianyan_backend_run(NULL, NULL, 0, 0), "should be NULL");

    TEST("tianyan_backend_run_raw(NULL, ...) returns NULL");
    EXPECT_NULL(tianyan_backend_run_raw(NULL, NULL, 0, 0), "should be NULL");

    TEST("tianyan_backend_run_with_mode(NULL, ...) returns NULL");
    EXPECT_NULL(tianyan_backend_run_with_mode(NULL, NULL, 0, 0, 0), "should be NULL");

    TEST("tianyan_backend_run_with_options(NULL, ...) returns NULL");
    EXPECT_NULL(tianyan_backend_run_with_options(NULL, NULL, 0, 0, NULL), "should be NULL");

    TEST("tianyan_backend_run_with_noise(NULL, ...) returns NULL");
    EXPECT_NULL(tianyan_backend_run_with_noise(NULL, NULL, 0, 0, NULL), "should be NULL");

    /* Task */
    TEST("tianyan_task_free(NULL)");
    tianyan_task_free(NULL);
    PASS();

    TEST("tianyan_task_device_name(NULL) returns NULL");
    EXPECT_NULL(tianyan_task_device_name(NULL), "should be NULL");

    TEST("tianyan_task_shots(NULL) returns 0");
    EXPECT_ZERO(tianyan_task_shots(NULL), "should be 0");

    TEST("tianyan_task_num_circuits(NULL) returns 0");
    EXPECT_ZERO(tianyan_task_num_circuits(NULL), "should be 0");

    TEST("tianyan_task_ids(NULL, ...) returns NULL");
    size_t n = 0;
    EXPECT_NULL(tianyan_task_ids(NULL, &n), "should be NULL");

    TEST("tianyan_task_wait(NULL, ...) returns NULL");
    EXPECT_NULL(tianyan_task_wait(NULL, 1.0, 1.0), "should be NULL");

    TEST("tianyan_task_wait_raw(NULL, ...) returns NULL");
    EXPECT_NULL(tianyan_task_wait_raw(NULL, 1.0, 1.0), "should be NULL");

    TEST("tianyan_task_status_snapshot(NULL) returns NULL");
    EXPECT_NULL(tianyan_task_status_snapshot(NULL), "should be NULL");

    /* ResultList */
    TEST("tianyan_result_list_free(NULL)");
    tianyan_result_list_free(NULL);
    PASS();

    TEST("tianyan_result_list_len(NULL) returns 0");
    EXPECT_ZERO(tianyan_result_list_len(NULL), "should be 0");

    TEST("tianyan_result_task_id(NULL, 0) returns NULL");
    EXPECT_NULL(tianyan_result_task_id(NULL, 0), "should be NULL");

    TEST("tianyan_result_shots(NULL, 0) returns 0");
    EXPECT_ZERO(tianyan_result_shots(NULL, 0), "should be 0");

    TEST("tianyan_result_num_qubits(NULL, 0) returns 0");
    EXPECT_ZERO(tianyan_result_num_qubits(NULL, 0), "should be 0");

    TEST("tianyan_result_counts_json(NULL, 0) returns NULL");
    EXPECT_NULL(tianyan_result_counts_json(NULL, 0), "should be NULL");

    /* Noise handles */
    TEST("tianyan_gate_noise_free(NULL)");
    tianyan_gate_noise_free(NULL);
    PASS();

    TEST("tianyan_readout_noise_free(NULL)");
    tianyan_readout_noise_free(NULL);
    PASS();

    TEST("tianyan_readout_noise_num_qubits(NULL) returns 0");
    EXPECT_ZERO(tianyan_readout_noise_num_qubits(NULL), "should be 0");

    TEST("tianyan_noise_model_free(NULL)");
    tianyan_noise_model_free(NULL);
    PASS();

    TEST("tianyan_noise_model_len(NULL) returns 0");
    EXPECT_ZERO(tianyan_noise_model_len(NULL), "should be 0");

    TEST("tianyan_noise_model_is_empty(NULL) returns true");
    if (tianyan_noise_model_is_empty(NULL)) {
        PASS();
    } else {
        FAIL("should be true");
    }

    TEST("tianyan_noise_model_to_json(NULL) returns NULL");
    EXPECT_NULL(tianyan_noise_model_to_json(NULL), "should be NULL");

    TEST("tianyan_noise_model_add_gate_noise(NULL, ...) returns false");
    EXPECT_FALSE(tianyan_noise_model_add_gate_noise(NULL, NULL, NULL, 0, NULL, 0),
                 "should be false");

    TEST("tianyan_noise_model_add_all_qubit_gate_noise(NULL, ...) returns false");
    EXPECT_FALSE(tianyan_noise_model_add_all_qubit_gate_noise(NULL, NULL, NULL, 0),
                 "should be false");

    TEST("tianyan_noise_model_add_readout_noise(NULL, ...) returns false");
    EXPECT_FALSE(tianyan_noise_model_add_readout_noise(NULL, NULL, NULL, 0), "should be false");
}

static void test_error_handling(void) {
    printf("\n[Error-handling tests]\n");

    TEST("tianyan_last_error() is NULL initially");
    tianyan_error_clear();
    EXPECT_NULL(tianyan_last_error(), "no error yet");

    TEST("login with obviously invalid key sets last_error");
    tianyan_error_clear();
    TianyanPlatformC* p = tianyan_platform_login("obviously_invalid_key_xyz_123");
    /* We don't know if we have network; just check the contract: if NULL, error is set */
    if (p == NULL) {
        char* err = tianyan_last_error();
        if (err && strlen(err) > 0) {
            tianyan_string_free(err);
            PASS();
        } else {
            FAIL("expected a non-empty last_error after failed login");
        }
    } else {
        /* Unexpectedly succeeded (very unlikely) — still a valid result */
        tianyan_platform_free(p);
        PASS();
    }

    TEST("login(NULL) sets last_error");
    tianyan_error_clear();
    p = tianyan_platform_login(NULL);
    if (p != NULL) {
        tianyan_platform_free(p);
        FAIL("expected NULL");
    } else {
        char* err = tianyan_last_error();
        if (err && strlen(err) > 0) {
            tianyan_string_free(err);
            PASS();
        } else {
            FAIL("expected non-empty last_error");
        }
    }

    TEST("tianyan_error_clear() clears the error");
    tianyan_platform_login(NULL); /* generate an error */
    tianyan_error_clear();
    EXPECT_NULL(tianyan_last_error(), "error should be cleared");
}

static void test_string_lifecycle(void) {
    printf("\n[String-lifecycle tests]\n");

    TEST("tianyan_string_free(NULL) is safe");
    tianyan_string_free(NULL);
    PASS();

    TEST("tianyan_task_ids_free(NULL, 0) is safe");
    tianyan_task_ids_free(NULL, 0);
    PASS();
}

static void expect_err_contains(const char* needle, const char* label) {
    char* err = tianyan_last_error();
    if (err != NULL && strstr(err, needle) != NULL) {
        tianyan_string_free(err);
        PASS();
    } else {
        FAIL(err ? err : label);
        tianyan_string_free(err);
    }
}

static void test_noise_model(void) {
    printf("\n[Noise model tests]\n");

    TEST("tianyan_submit_options_default() sets struct_size, Auto, NULL noise");
    TianyanSubmitOptionsC opts = tianyan_submit_options_default();
    if (opts.struct_size == sizeof(TianyanSubmitOptionsC) && opts.calibration_mode == 0 &&
        opts.noise == NULL) {
        PASS();
    } else {
        FAIL("unexpected default options");
    }

    TEST("bit_flip >3 decimals returns NULL and sets last_error");
    assert(tianyan_gate_noise_bit_flip(0.1234) == NULL);
    expect_err_contains("3 decimal", "expected 3 decimal error");

    TEST("depolarizing num_qubits=3 returns NULL and sets last_error");
    assert(tianyan_gate_noise_depolarizing(0.1, 3) == NULL);
    expect_err_contains("num_qubits", "expected num_qubits error");

    TEST("pauli FFI edge cases (n_ops=0, NULL, invalid UTF-8, bad sum)");
    const char* valid_ops[] = {"x"};
    double valid_probs[] = {0.3};
    const char* null_elem_ops[] = {NULL};
    const char bad_utf8[] = {(char)0xff, '\0'};
    const char* bad_utf8_ops[] = {bad_utf8};
    assert(tianyan_gate_noise_pauli(1, valid_ops, valid_probs, 0) == NULL);
    assert(tianyan_gate_noise_pauli(1, NULL, valid_probs, 1) == NULL);
    assert(tianyan_gate_noise_pauli(1, valid_ops, NULL, 1) == NULL);
    assert(tianyan_gate_noise_pauli(1, null_elem_ops, valid_probs, 1) == NULL);
    assert(tianyan_gate_noise_pauli(1, bad_utf8_ops, valid_probs, 1) == NULL);
    assert(tianyan_gate_noise_pauli(1, valid_ops, valid_probs, (size_t)-1) == NULL);
    assert(tianyan_gate_noise_pauli(1, valid_ops, valid_probs, 1) == NULL);
    expect_err_contains("sum to 1.0", "expected pauli sum error");

    TEST("readout FFI edge cases (NULL, dim=3, overflow, IEEE-754 drift)");
    double dummy[4] = {0.8, 0.2, 0.1, 0.9};
    double bad_row[4] = {0.2, 0.7, 0.1, 0.9};
    double ieee_drift[16] = {
        0.7,   0.1,   0.1, 0.1,  0.125, 0.5,   0.25,  0.125,
        0.125, 0.125, 0.5, 0.25, 0.25,  0.125, 0.125, 0.5,
    };
    assert(tianyan_readout_noise_from_matrix(NULL, 2) == NULL);
    assert(tianyan_readout_noise_from_matrix(dummy, 0) == NULL);
    assert(tianyan_readout_noise_from_matrix(dummy, 1) == NULL);
    assert(tianyan_readout_noise_from_matrix(dummy, 3) == NULL);
    assert(tianyan_readout_noise_from_matrix(dummy, (size_t)1 << (sizeof(size_t) * 4)) == NULL);
    assert(tianyan_readout_noise_from_matrix(bad_row, 2) == NULL);
    assert(tianyan_readout_noise_from_matrix(ieee_drift, 4) == NULL);
    expect_err_contains("IEEE-754", "expected IEEE-754 row sum error");

    TEST("empty TianyanNoiseModelC reports empty and rejects to_json");
    TianyanNoiseModelC* model = tianyan_noise_model_new();
    EXPECT_NOT_NULL(model, "model should be allocated");
    assert(tianyan_noise_model_is_empty(model));
    assert(tianyan_noise_model_len(model) == 0);
    assert(tianyan_noise_model_to_json(model) == NULL);

    TEST("add_* rejects NULL channel/arrays and 2q arity mismatches");
    TianyanGateNoiseC* dp2 = tianyan_gate_noise_depolarizing(0.2, 2);
    const char* g_x[] = {"x"};
    const char* g_cz[] = {"cz"};
    uint32_t q0[] = {0};
    assert(!tianyan_noise_model_add_gate_noise(model, NULL, g_x, 1, q0, 1));
    assert(!tianyan_noise_model_add_all_qubit_gate_noise(model, NULL, g_x, 1));
    assert(!tianyan_noise_model_add_readout_noise(model, NULL, q0, 1));
    assert(!tianyan_noise_model_add_gate_noise(model, dp2, NULL, 1, q0, 1));
    assert(!tianyan_noise_model_add_gate_noise(model, dp2, g_cz, 1, NULL, 1));
    assert(!tianyan_noise_model_add_gate_noise(model, dp2, g_x, 1, q0, 1));
    assert(!tianyan_noise_model_add_gate_noise(model, dp2, g_cz, 1, q0, 1));
    expect_err_contains("at least 2", "expected 2-qubit arity error");

    TEST("all 7 noise channels + 3 rules match exact JSON & survive channel free");
    TianyanGateNoiseC* bf = tianyan_gate_noise_bit_flip(0.1);
    TianyanGateNoiseC* pf = tianyan_gate_noise_phase_flip(0.025);
    TianyanGateNoiseC* pbf = tianyan_gate_noise_phase_bit_flip(0.05);
    const char* pauli_ops[] = {"XX", "II"};
    double pauli_probs[] = {0.3, 0.7};
    TianyanGateNoiseC* pauli = tianyan_gate_noise_pauli(2, pauli_ops, pauli_probs, 2);
    TianyanGateNoiseC* damp = tianyan_gate_noise_damping(0.3, 0.4, 0.0);
    TianyanReadoutNoiseC* ro1 = tianyan_readout_noise_single_qubit(0.1, 0.2);
    double ro2_mat[16] = {
        0.5,   0.25,  0.125, 0.125, 0.125, 0.5,   0.25,  0.125,
        0.125, 0.125, 0.5,   0.25,  0.25,  0.125, 0.125, 0.5,
    };
    TianyanReadoutNoiseC* ro2 = tianyan_readout_noise_from_matrix(ro2_mat, 4);

    assert(bf && pf && pbf && dp2 && pauli && damp && ro1 && ro2);
    assert(tianyan_readout_noise_num_qubits(ro1) == 1);
    assert(tianyan_readout_noise_num_qubits(ro2) == 2);

    const char* gates_hx[] = {"H", "X"};
    const char* gates_rz[] = {"rz"};
    const char* gates_cz[] = {"CZ"};
    uint32_t q01[] = {0, 1};

    bool ok = tianyan_noise_model_add_gate_noise(model, bf, gates_hx, 2, q01, 2) &&
              tianyan_noise_model_add_gate_noise(model, pf, gates_rz, 1, q0, 1) &&
              tianyan_noise_model_add_all_qubit_gate_noise(model, pbf, gates_rz, 1) &&
              tianyan_noise_model_add_all_qubit_gate_noise(model, dp2, gates_cz, 1) &&
              tianyan_noise_model_add_gate_noise(model, pauli, gates_cz, 1, q01, 2) &&
              tianyan_noise_model_add_gate_noise(model, damp, gates_rz, 1, q0, 1) &&
              tianyan_noise_model_add_readout_noise(model, ro1, q0, 1) &&
              tianyan_noise_model_add_readout_noise(model, ro2, q01, 2);

    /* Arity mismatch: 1-qubit readout on 2 qubits must fail */
    bool mismatch_ok = !tianyan_noise_model_add_readout_noise(model, ro1, q01, 2);

    /* Free channels immediately before to_json to verify borrowed-clone ownership */
    tianyan_gate_noise_free(bf);
    tianyan_gate_noise_free(pf);
    tianyan_gate_noise_free(pbf);
    tianyan_gate_noise_free(dp2);
    tianyan_gate_noise_free(pauli);
    tianyan_gate_noise_free(damp);
    tianyan_readout_noise_free(ro1);
    tianyan_readout_noise_free(ro2);

    const char* expected_json =
        "{\"nm\":["
        "{\"add_type\":0,\"gates\":[\"h\",\"x\"],\"noise_id\":0,\"qubits\":[0,1]},"
        "{\"add_type\":0,\"gates\":[\"rz\"],\"noise_id\":1,\"qubits\":[0]},"
        "{\"add_type\":1,\"gates\":[\"rz\"],\"noise_id\":2},"
        "{\"add_type\":1,\"gates\":[\"cz\"],\"noise_id\":3},"
        "{\"add_type\":0,\"gates\":[\"cz\"],\"noise_id\":4,\"qubits\":[0,1]},"
        "{\"add_type\":0,\"gates\":[\"rz\"],\"noise_id\":5,\"qubits\":[0]},"
        "{\"add_type\":2,\"noise_id\":6,\"qubits\":[0]},"
        "{\"add_type\":2,\"noise_id\":7,\"qubits\":[0,1]}"
        "],\"noise\":["
        "{\"data\":{\"prob\":0.1},\"id\":0,\"noise_type\":\"bitflip\"},"
        "{\"data\":{\"prob\":0.025},\"id\":1,\"noise_type\":\"phaseflip\"},"
        "{\"data\":{\"prob\":0.05},\"id\":2,\"noise_type\":\"phasebitflip\"},"
        "{\"data\":{\"num_qubits\":2,\"prob\":0.2},\"id\":3,\"noise_type\":\"depolarizing\"},"
        "{\"data\":{\"num_qubits\":2,\"ops\":[[\"xx\",0.3],[\"ii\",0.7]]},\"id\":4,\"noise_type\":"
        "\"pauli\"},"
        "{\"data\":{\"amplitude_prob\":0.3,\"dissipation_state\":0.0,\"phase_prob\":0.4},\"id\":5,"
        "\"noise_type\":\"damping\"},"
        "{\"data\":{\"prob\":[[0.8,0.2],[0.1,0.9]]},\"id\":6,\"noise_type\":\"readout\"},"
        "{\"data\":{\"prob\":[[0.5,0.25,0.125,0.125],[0.125,0.5,0.25,0.125],"
        "[0.125,0.125,0.5,0.25],[0.25,0.125,0.125,0.5]]},\"id\":7,\"noise_type\":\"readout\"}"
        "]}";

    char* json = tianyan_noise_model_to_json(model);
    if (ok && mismatch_ok && !tianyan_noise_model_is_empty(model) &&
        tianyan_noise_model_len(model) == 8 && json != NULL && strcmp(json, expected_json) == 0) {
        PASS();
    } else {
        FAIL(json ? json : "noise model serialization mismatch");
    }

    tianyan_string_free(json);
    tianyan_noise_model_free(model);
}

/* ── Main ───────────────────────────────────────────────────────────────── */

int main(void) {
    printf("=== Tianyan C API offline tests ===\n");

    test_null_safety();
    test_error_handling();
    test_string_lifecycle();
    test_noise_model();

    printf("\n=== Results: %d/%d passed ===\n", tests_run - tests_failed, tests_run);
    return (tests_failed == 0) ? 0 : 1;
}
