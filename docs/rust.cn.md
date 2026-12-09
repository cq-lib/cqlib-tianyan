# cqlib-tianyan — Rust 教程

本教程是使用 **cqlib-tianyan** Rust 库与**天衍量子云平台**（`qc.zdxlz.com`）交互的完整指南，涵盖认证、线路提交、结果获取、读取错误矫正以及带噪声仿真等核心功能。

---

## 目录

1. [安装](#1-安装)
2. [认证](#2-认证)
3. [列举与检查后端](#3-列举与检查后端)
4. [提交线路](#4-提交线路)
5. [获取结果](#5-获取结果)
6. [读取误差矫正](#6-读取误差矫正)
7. [批量提交](#7-批量提交)
8. [进阶：CalibrationMode](#8-进阶calibrationmode)
9. [带噪声仿真（`tianyan_swn`）](#9-带噪声仿真tianyan_swn)
10. [错误处理](#10-错误处理)

---

## 1. 安装

```sh
cargo add cqlib-tianyan
```

本库采用**同步（阻塞）I/O**，基于 `reqwest::blocking` 实现，无需 Tokio 异步运行时。

---

## 2. 认证

### 2.1 首次登录

使用您的 API Key（OpenID）调用 `TianyanPlatform::login`。默认情况下，认证凭据会持久化存储至 `~/.cqlib/tianyan/credentials.json`（macOS/Linux）或 `%APPDATA%\cqlib\tianyan\credentials.json`（Windows），以供后续复用。

```rust
use cqlib_tianyan::TianyanPlatform;

let api_key = std::env::var("TIANYAN_API_KEY").expect("set TIANYAN_API_KEY");
let platform = TianyanPlatform::login(&api_key)?;
```

### 2.2 复用已保存的凭据

后续运行时可直接从文件加载凭据，若 Token 已过期，库会自动刷新：

```rust
let platform = TianyanPlatform::from_credentials()?;
```

### 2.3 自定义认证选项

通过 `TianyanConfig` 控制凭据保存、自动刷新和存储路径：

```rust
use cqlib_tianyan::{TianyanPlatform, config::TianyanConfig};

// 仅在内存中保存，不写入磁盘
let cfg = TianyanConfig::default()
    .with_save_credentials(false)
    .with_auto_refresh(false);

let platform = TianyanPlatform::login_with_config(&api_key, cfg)?;
```

| 选项 | 默认值 | 说明 |
|------|--------|------|
| `with_save_credentials(bool)` | `true` | 登录或刷新后是否将凭据写入磁盘 |
| `with_auto_refresh(bool)` | `true` | Token 过期时是否自动重新登录 |
| `with_credentials_path(path)` | `~/.cqlib/tianyan/credentials.json` | 自定义凭据文件路径 |

### 2.4 从自定义路径加载凭据

```rust
use std::path::PathBuf;
use cqlib_tianyan::{TianyanPlatform, config::TianyanConfig};

let cfg = TianyanConfig::default()
    .with_credentials_path(PathBuf::from("/secure/vault/creds.json"));

let platform = TianyanPlatform::from_credentials_with_config(cfg)?;
```

---

## 3. 列举与检查后端

### 3.1 列举所有后端

```rust
let backends = platform.list_backends()?;

for b in &backends {
    println!("{:30} type={:?} status={:?}", b.name, b.device_type, b.status);
}
```

`backend.device_type` 返回设备的 `DeviceType`。

| `DeviceType` | 设备列表 |
|---|---|
| `Simulator`（仿真机） | `tianyan_sw`, `tianyan_s`, `tianyan_tn`, `tianyan_tnn`, `tianyan_sa`, `tianyan_swn` |
| `Photonic`（光量子） | `tianyan-p2000` |
| `Superconducting`（超导） | `tianyan176`, `tianyan176-2`, `tianyan24`, `tianyan504`, `tianyan-287`|

仅 `Superconducting` 支持下载配置和读取误差校准；依赖配置的比特数查询也仅支持超导设备。

仅 `Superconducting` 和 `Simulator` 可提交任务，`Photonic` 和 `IonTrap` 在提交前报错。其中 `tianyan_swn` 是密度矩阵带噪声仿真机，提交时必须通过 `run_with_noise()` / `run_with_options()`（或 `platform.submit_with_*()`）携带非空的 `TianyanNoiseModel`（见[第 9 节](#9-带噪声仿真tianyan_swn)）。

`Auto` 对非超导设备跳过配置下载和校准，返回原始计数；非超导设备显式设置 `Enabled` 会在提交前报错。`Disabled` 始终返回原始计数。`is_available` 只反映运行状态，不代表设备支持提交任务。

### 3.2 获取指定后端与原生门集

```rust
let backend = platform.get_backend("tianyan-287")?;
println!("已选择: {} ({:?})", backend.name, backend.status);

// 查询平台目录中该后端支持的原生门集（超导真机与 tianyan_swn 等仿真机均支持）
let native_gates = backend.native_gates()?;
println!("原生门集: {:?}", native_gates);
```

### 3.3 查看设备拓扑

仅超导设备支持以下配置查询。校准配置中包含量子比特/耦合器拓扑及硬件特性参数：

```rust
println!("物理比特数: {}", backend.num_qubits()?);

backend.with_device(|device| {
    let topo = device.topology();
    println!("可用拓扑比特数: {}", topo.num_qubits());
    println!("耦合数        : {}", topo.num_couplings());

    if let Some(t) = device.calibration_time() {
        println!("校准时间      : {}", t);
    }
})?;
```

---

## 4. 提交线路

线路使用 **QCIS 字符串**表示，门操作和测量之间用 `\n` 分隔。

### 4.1 Bell 态示例

```rust
use std::time::Duration;

// Bell 态 |Φ+⟩ = (|00⟩ + |11⟩) / √2
// CZ 是天衍原生双比特门；CNOT(控制=Q1, 目标=Q8) 分解为 H(Q8)·CZ(Q1,Q8)·H(Q8)
// H  Q1      — 对控制比特施加 Hadamard（制造叠加态）
// H  Q8      — 基变换（开始 CNOT 分解）
// CZ Q1 Q8   — 原生 CZ 门
// H  Q8      — 基变换回（完成 CNOT）
// M  Q1 / M Q8 — 分别测量两个比特
let circuit = "H Q1\nH Q8\nCZ Q1 Q8\nH Q8\nM Q1\nM Q8";
let shots = 1000;

let task = backend.run(vec![circuit.into()], shots)?;
println!("任务 ID: {:?}", task.task_ids());
```

`backend.run()` 立即返回 [`TaskHandle`]，线路已在云端排队，结果通过轮询获取。

### 4.2 使用 cqlib-core 中的 Circuit 对象

`CircuitInput` 也可以直接接受 `cqlib_core::circuit::Circuit` 对象：

```rust
use cqlib_tianyan::device::CircuitInput;
use cqlib_core::circuit::Circuit;

let circuit: Circuit = /* 编程构建 */;
let task = backend.run(vec![CircuitInput::from(circuit)], 1000)?;
```

---

## 5. 获取结果

### 5.1 阻塞等待

轮询直到所有线路完成（或超时）：

```rust
use std::time::Duration;

let results = task.wait(
    Duration::from_secs(120), // 最大等待时间
    Duration::from_secs(5),   // 轮询间隔
)?;

for r in &results {
    println!("任务 : {}", r.task_id());
    println!("计数 : {:?}", r.counts());
    if let Some(probs) = r.probabilities() {
        println!("概率 : {:?}", probs);
    }
}
```

**默认行为**：`wait()` 会对超导设备在有校准数据且被测比特数 ≤ 14 时自动应用读取误差矫正（见第6节）。若需要获取原始计数：

```rust
let raw_results = task.wait_raw(Duration::from_secs(120), Duration::from_secs(5))?;
```

### 5.2 非阻塞状态查询

```rust
let partial = task.status()?; // 可能少于已提交的线路数
println!("{}/{} 已完成", partial.len(), task.task_ids().len());
```

---

## 6. 读取误差矫正

量子测量并非完美。对于处于 `|0⟩`（或 `|1⟩`）态的量子比特 `k`，硬件可能以概率 `ε₀ₖ`（或 `ε₁ₖ`）产生读取错误。校准程序测量：

| 保真度 | 符号 | 含义 |
|--------|------|------|
| `f00[k]` | F(0\|0) | P(测量为 0 \| 制备态 0) |
| `f11[k]` | F(1\|1) | P(测量为 1 \| 制备态 1) |

### 6.1 混淆矩阵

对于单个量子比特，**混淆矩阵** `A_k` 为：

```
           测量为 0          测量为 1
制备态 0 [  f00[k]           1 - f00[k]  ]
制备态 1 [  1 - f11[k]       f11[k]      ]
```

`A_k` 将真实态概率映射到观测概率：

```
p_observed = A_k · p_true
```

### 6.2 多量子比特矫正（Kronecker 积）

对于 N 量子比特系统，完整混淆矩阵是各量子比特矩阵的 **张量（Kronecker）积**：

```
A = A_{N-1} ⊗ A_{N-2} ⊗ … ⊗ A_0
```

这将生成一个 2ᴺ × 2ᴺ 的矩阵，行为"制备态"比特串，列为"观测态"比特串。

### 6.3 逆矩阵矫正

**逆混淆矩阵** `A⁻¹` 将观测概率映射回估计的真实概率：

```
p_true ≈ A⁻¹ · p_observed
```

实现步骤：
1. 计算每个量子比特的 2×2 逆矩阵：`A_k⁻¹ = 1/(f00+f11-1) · [[f11, f11-1], [f00-1, f00]]`
2. 对所有测量比特取 Kronecker 积，构建完整逆矩阵。
3. 对观测概率向量施加完整逆矩阵。
4. 将负值截断为 0，并重新归一化使概率之和为 1。

### 6.4 读取校准数据

```rust
if let Some(cal) = backend.readout_calibration_data()? {
    for (i, name) in cal.qubit_names.iter().enumerate() {
        let f00 = cal.f00[i];
        let f11 = cal.f11[i];
        println!("{}: f00={:.4}  f11={:.4}  误差={:.2}%",
            name, f00, f11, (1.0 - (f00 + f11) / 2.0) * 100.0);
    }
}
```

### 6.5 自动矫正（推荐）

`wait()` 使用 `CalibrationMode::Auto`（默认）策略，仅对超导设备下载配置，并在以下条件**同时**满足时应用矫正：

1. 后端存在可用的校准数据。
2. 本次电路**测量的量子比特数 ≤ `AUTO_CALIBRATION_MAX_QUBITS`（14）**。

> **为何有 14 比特的限制？**
> 逆混淆矩阵的内存占用为 O(4ⁿ)，其中 n 为被测比特数。n = 14 时约 2 GiB；n = 15 时约 8 GiB。超过此阈值，`Auto` 模式会静默回退到原始计数以防止内存溢出（OOM）。如需对较大电路强制应用矫正，请改用 `CalibrationMode::Enabled`（调用方需自行保证内存充足）。

```rust
// 默认 CalibrationMode::Auto — ≤ 14 比特时自动矫正：
let results = task.wait(Duration::from_secs(120), Duration::from_secs(5))?;
```

### 6.6 手动指定校准数据

通过 `backend.readout_calibration_data()` 获取 `ReadoutCalibrationData` 后传入。
库会按实际被测量的比特硬件索引自动过滤，无需手动筛选。

```rust
if let Some(cal) = backend.readout_calibration_data()? {
    let results = task.wait_with_calibration(
        Duration::from_secs(120),
        Duration::from_secs(5),
        &cal,
    )?;
}
```

### 6.7 矫正前后对比

```rust
let cal_r = task.wait(Duration::from_secs(120), Duration::from_secs(5))?;
let raw_r = task.wait_raw(Duration::from_secs(120), Duration::from_secs(5))?;

for (cr, rr) in cal_r.iter().zip(raw_r.iter()) {
    println!("矫正后: {:?}", cr.probabilities());
    println!("原始值: {:?}", rr.probabilities());
}
```

---

## 7. 批量提交

天衍平台每次请求最多接受 **50 条线路**。`cqlib-tianyan` 会自动拆分并按批次顺序提交：

```rust
// 120 条线路 — 自动拆分为 50 + 50 + 20 三批
let circuits: Vec<_> = (0..120)
    .map(|_| "H Q0\nM Q0".into())
    .collect();

let task = backend.run(circuits, 1000)?;
// task.task_ids().len() == 120
```

结果按提交顺序返回。

---

## 8. 进阶：CalibrationMode

`CalibrationMode` 控制 `wait()` 的读取矫正行为：

| 枚举值 | 行为 |
|--------|------|
| `Auto`（**默认**） | 仅超导设备在有校准数据**且**被测比特数 ≤ 14 时应用矫正；否则静默回退到原始计数 |
| `Enabled` | 仅超导设备可强制应用矫正，不受比特数限制；其他类型在提交前报错，缺少校准数据时也报错（调用方需自行保证内存充足） |
| `Disabled` | 始终返回原始计数，不进行任何矫正 |

> **`Auto` 的 14 比特阈值**：混淆矩阵内存为 O(4ⁿ)，n > 14 时超过 2 GiB，`Auto` 会自动回退以防 OOM。详见常量 `AUTO_CALIBRATION_MAX_QUBITS`。

在提交时指定：

```rust
use cqlib_tianyan::task::CalibrationMode;

// 强制矫正 — 无数据时报错
let task = backend.run_with_mode(circuits, 1000, CalibrationMode::Enabled)?;

// 跳过矫正
let task = backend.run_raw(circuits, 1000)?;

// 也可以在提交后修改：
let mut task = backend.run(circuits, 1000)?;
task.calibration_mode = CalibrationMode::Disabled;
let results = task.wait(timeout, interval)?; // 原始计数
```

---

## 9. 带噪声仿真（`tianyan_swn`）

天衍平台的密度矩阵带噪声仿真机（`tianyan_swn`）允许在线路执行过程中同时注入量子门噪声与测量（读取）噪声。可通过 `supports_noise_model(device_name)` 判断某个后端是否支持噪声模型（当前仅 `"tianyan_swn"` 返回 `true`）。

### 9.1 门噪声通道（`GateNoise`）

`GateNoise` 提供 6 种门噪声通道构造器，所有概率参数均需位于 `[0.0, 1.0]` 且最多 3 位小数：

| 构造器 | 通道类型 | 参数说明 |
|--------|----------|----------|
| `GateNoise::bit_flip(prob)` | `bitflip` | 比特翻转通道（施加 Pauli-X 的概率 `prob`） |
| `GateNoise::phase_flip(prob)` | `phaseflip` | 相位翻转通道（施加 Pauli-Z 的概率 `prob`） |
| `GateNoise::phase_bit_flip(prob)` | `phasebitflip` | 相位比特翻转通道（施加 Pauli-Y 的概率 `prob`） |
| `GateNoise::depolarizing(prob, num_qubits)` | `depolarizing` | 去极化通道（Qiskit 约定：`prob = 1.0` 为最大混合态），`num_qubits` 为 `1` 或 `2` |
| `GateNoise::pauli(num_qubits, ops)` | `pauli` | 自定义 Pauli 通道，`num_qubits` 为 `1` 或 `2`，`ops` 为 `[(算符串, 概率)]`（如 `[("x", 0.1), ("i", 0.9)]`），算符长度为 `num_qubits`，仅允许 `i/x/y/z` 且不重复，概率和必须为 `1.0` |
| `GateNoise::damping(amplitude_prob, phase_prob, dissipation_state)` | `damping` | 广义振幅 + 相位阻尼通道：`amplitude_prob` 为振幅阻尼概率、`phase_prob` 为相位阻尼概率、`dissipation_state` 为激发态布居（默认低温弛豫向 `\|0⟩` 时传 `0.0`） |

### 9.2 读取噪声（`ReadoutNoise`）

`ReadoutNoise` 使用 2ⁿ × 2ⁿ 的行主序混淆矩阵描述测量错误，矩阵元素 `matrix[i][j] = P(测量态 j | 真实态 i)`；多比特规则中 `qubits[0]` 对应比特串最高位（MSB）：

| 构造方式 | 说明 |
|----------|------|
| `ReadoutNoise::single_qubit(p_0_given_1, p_1_given_0)` | 单比特便捷构造器（`p_0_given_1 = P(0\|1)`，`p_1_given_0 = P(1\|0)`），生成 `[[1 - p_1_given_0, p_1_given_0], [p_0_given_1, 1 - p_0_given_1]]` |
| `ReadoutNoise::from_matrix(matrix)` | 任意 `n` 比特混淆矩阵（`dim = 2^n`，`n >= 1`），要求方阵、元素在 `[0.0, 1.0]` 且最多 3 位小数、每行和为 `1.0` |
| `ReadoutNoise::try_from(readout_error)` | 从 `cqlib_core::device::ReadoutError` 直接转换 |

> **行求和校验说明**：天衍服务端对读取矩阵行和执行严格 IEEE-754 浮点判等。`ReadoutNoise::from_matrix` 会在提交前同时校验千分位整数和等于 `1000` 以及按从左到右累加的 `f64` 和严格等于 `1.0`，提前拦截类似 `[0.7, 0.1, 0.1, 0.1]`（浮点累加为 `0.9999999999999999`）的矩阵。

### 9.3 组装规则与调试（`TianyanNoiseModel`）

`TianyanNoiseModel` 支持链式添加三类噪声规则，并在序列化时自动对相同通道去重（Pauli 通道会忽略算符排列顺序去重）：

| 方法 | 平台规则类型 | 说明 |
|------|--------------|------|
| `add_gate_noise(noise, gates, qubits)` | 指定比特门噪声（`add_type = 0`） | 将门噪声作用于指定门集合与指定比特索引；同一条规则内门名与比特索引均会自动去重或校验重复 |
| `add_all_qubit_gate_noise(noise, gates)` | 全局门噪声（`add_type = 1`） | 将门噪声作用于全部量子比特上的指定门 |
| `add_readout_noise(noise, qubits)` | 读取噪声（`add_type = 2`） | 将 `n` 比特读取矩阵绑定到 `qubits`（要求 `qubits.len() == noise.num_qubits()`） |

- **门名输入（`IntoGateName`）**：同时接受 `&str`、`String` 与 `cqlib_core::circuit::StandardGate`。客户端会自动转为小写并统一 QCIS 别名（如 `SDG` → `"sd"`、`TDG` → `"td"`、`RXX`/`PAULI_RXX` → `"paulirxx"`），并拒绝 QCIS 不支持的 `StandardGate::I` 与 `StandardGate::GPhase`。
- **双比特通道元数检查**：2-qubit `Depolarizing` / `Pauli` 通道不能绑定到已知非 2-qubit 门（如单比特门 `"h"`、`"x"` 或三比特门 `CCX`），也不能绑定到少于 2 个 qubit 的规则。
- **规则唯一性约束**：天衍服务端既不允许 `noise` 中出现重复通道定义，也不允许同一个 `noise_id` 重复相同 `add_type`。同一通道可跨不同 `add_type`（如 `add_type = 0` 与 `add_type = 1`）自动复用，但在同一 `add_type` 下重复添加相同通道会在本地直接报错（多比特独立读取噪声应使用各比特各自的误差参数，或改用 $2^n \times 2^n$ 联合读取矩阵）。
- **调试线协议载荷**：调用 `model.to_wire_json()?` 可在提交前查看生成的天衍 `noise` / `nm` JSON 载荷。

### 9.4 提交约束与 `SubmitOptions`

在发送任何 HTTP 请求前，客户端会执行以下校验：

- 向 `tianyan_swn` 提交任务**必须**携带非空的 `TianyanNoiseModel`；直接调用 `run()` / `run_raw()` 会返回 `TianyanError::InvalidInput`，需改用 `run_with_noise()` / `run_with_options()`（或 `platform.submit_with_*()`）。
- 向其他后端（如 `tianyan_sw` 或超导芯片）传入噪声模型会直接返回 `TianyanError::InvalidInput`。
- `tianyan_swn` 属于仿真机，不提供硬件校准数据，因此 `CalibrationMode::Enabled` 会被拒绝；使用默认 `Auto` 或 `Disabled` 即可。
- 超过 50 条线路自动拆批时，每个批次都会自动携带相同的 `noise` 与 `nm` 字段。

### 9.5 完整端到端示例：Bernstein–Vazirani 算法（构建 → 按后端原生门集编译 → 挂噪声 → 提交执行）

下面以 **3 比特 Bernstein–Vazirani 算法**（寻找秘密比特串 `s = "101"`，共 3 个数据比特 + 1 个辅助比特；理想情况下 100% 测量到 `"101"`）为例，演示完整的 `cqlib-core` + `cqlib-tianyan` 工作流：先从 `tianyan_swn` 拉取平台原生门集，再用 `cqlib_core::compile::compile` 将逻辑门 `H`/`X`/`CX` 编译为后端原生门集，最后按原生单/双比特门自动配置 `TianyanNoiseModel` 并提交执行：

```rust
use cqlib_core::circuit::{Circuit, Instruction, Qubit, StandardGate};
use cqlib_core::compile::resource::ResourcePolicy;
use cqlib_core::compile::{CompileConfig, CompileMode, CompileTarget, compile};
use cqlib_tianyan::{
    CalibrationMode, GateNoise, ReadoutNoise, SubmitOptions, TianyanNoiseModel,
};
use std::time::Duration;

// 1. 指定密度矩阵带噪声后端，并从平台拉取其原生门集
let backend = platform.get_backend("tianyan_swn")?;
let native_gates = backend.native_gates()?;
println!("tianyan_swn 原生门集: {:?}", native_gates);

// 2. 使用 cqlib-core 构建 3 比特 Bernstein–Vazirani 线路（秘密串 s = "101"）
let secret = "101";
let n = secret.len();
let ancilla = Qubit::new(n as u32);

let mut qc = Circuit::new(n + 1);
qc.x(ancilla)?;
for q in 0..=n as u32 {
    qc.h(Qubit::new(q))?;
}
// Oracle: 对 s 中为 '1' 的位施加 CX(data -> ancilla)
for (idx, bit) in secret.chars().rev().enumerate() {
    if bit == '1' {
        qc.cx(Qubit::new(idx as u32), ancilla)?;
    }
}
for q in 0..n as u32 {
    qc.h(Qubit::new(q))?;
    qc.measure(Qubit::new(q))?;
}

// 3. 按后端原生门集做量子门编译（将 H / X / CX 编译为 RZ / Y2P / Y2M / CZ 等）
let compiled = compile(
    &qc,
    CompileConfig {
        mode: CompileMode::Normal,
        target: CompileTarget::Basis(native_gates.clone()),
        resource_policy: ResourcePolicy::default(),
    },
)?;

// 4. 按后端原生单/双比特门自动构建 TianyanNoiseModel
let one_q_gates: Vec<StandardGate> = native_gates
    .iter()
    .filter_map(|inst| match inst {
        Instruction::Standard(g) if g.num_qubits() == 1 => Some(*g),
        _ => None,
    })
    .collect();
let two_q_gates: Vec<StandardGate> = native_gates
    .iter()
    .filter_map(|inst| match inst {
        Instruction::Standard(g) if g.num_qubits() == 2 => Some(*g),
        _ => None,
    })
    .collect();

let mut model = TianyanNoiseModel::new();
model
    .add_all_qubit_gate_noise(GateNoise::depolarizing(0.002, 1)?, one_q_gates)?
    .add_all_qubit_gate_noise(GateNoise::depolarizing(0.01, 2)?, two_q_gates)?;
// 为每个被测比特配置各自独立的读取误差参数
let readout_params = [(0.02, 0.01), (0.025, 0.015), (0.015, 0.01)];
for (q, &(p0_given_1, p1_given_0)) in readout_params.iter().enumerate() {
    model.add_readout_noise(
        ReadoutNoise::single_qubit(p0_given_1, p1_given_0)?,
        [q as u32],
    )?;
}

// 5. 直接传入编译后的 Circuit（CircuitInput 自动转为 QCIS）并提交执行
let task = backend.run_with_noise(vec![compiled.circuit.into()], 2000, model.clone())?;
let results = task.wait(Duration::from_secs(120), Duration::from_secs(5))?;
println!("Bernstein–Vazirani 带噪声仿真结果: {:?}", results[0].counts());

// 如需同时显式指定 CalibrationMode，可使用 SubmitOptions：
let opts = SubmitOptions::new()
    .with_calibration_mode(CalibrationMode::Disabled)
    .with_noise(model);
let _task2 = backend.run_with_options(vec!["H Q0\nM Q0".into()], 1000, opts)?;
```

---

## 10. 错误处理

所有可能失败的操作都返回 `Result<T, TianyanError>`。错误枚举变体如下：

| 变体 | 原因 |
|------|------|
| `Auth(msg)` | 登录失败或 Token 无效 |
| `Http(err)` | 网络或 HTTP 级别错误 |
| `Json(err)` | 响应格式不符合预期 |
| `DeviceNotFound(name)` | 找不到指定名称的后端 |
| `InvalidInput(msg)` | 参数错误（空线路列表、`shots=0`、噪声概率或规则非法、`tianyan_swn` 缺少噪声模型等） |
| `Timeout(duration)` | `wait()` 在 timeout 内未收到全部结果 |
| `Io(err)` | 凭据文件读写失败 |

```rust
use cqlib_tianyan::TianyanError;

match platform.get_backend("nonexistent") {
    Err(TianyanError::DeviceNotFound(name)) => {
        eprintln!("后端 '{}' 不存在，请检查设备列表。", name);
    }
    Err(e) => return Err(e),
    Ok(backend) => { /* 继续操作 */ }
}
```

---

## 完整示例

```rust
use cqlib_tianyan::{TianyanPlatform, TianyanError};
use std::time::Duration;

fn main() -> Result<(), TianyanError> {
    // 1. 认证（凭据保存至 ~/.cqlib/tianyan/）
    let api_key = std::env::var("TIANYAN_API_KEY").expect("set TIANYAN_API_KEY");
let platform = TianyanPlatform::login(&api_key)?;

    // 2. 选择后端
    let backend = platform.get_backend("tianyan-287")?;

    // 3. 查看读取保真度
    if let Some(cal) = backend.readout_calibration_data()? {
        println!("读取保真度：");
        for (i, q) in cal.qubit_names.iter().enumerate() {
            println!("  {} f00={:.4} f11={:.4}", q, cal.f00[i], cal.f11[i]);
        }
    }

    // 4. 提交 Bell 态线路（tianyan-287 上 Q1 ↔ Q8 耦合）
    let task = backend.run(
        vec!["H Q1\nH Q8\nCZ Q1 Q8\nH Q8\nM Q1\nM Q8".into()],
        1000,
    )?;

    // 5. 等待并打印矫正后的结果（默认 CalibrationMode::Auto）
    let results = task.wait(Duration::from_secs(120), Duration::from_secs(5))?;
    for r in &results {
        println!("计数: {:?}", r.counts());
    }

    Ok(())
}
```
