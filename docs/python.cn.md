# cqlib-tianyan — Python 教程

本教程是使用 **cqlib-tianyan** Python 库与**天衍量子云平台**（`qc.zdxlz.com`）交互的完整指南，涵盖认证、线路提交、结果获取、读取错误矫正以及带噪声仿真等核心功能。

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
11. [运行测试](#11-运行测试)

---

## 1. 安装

### 通过 pip 安装（推荐）

```bash
pip install cqlib-tianyan
```

需要 CPython 3.11 或更高版本。安装时会自动安装 `cqlib>=2.0.0`，其中的 `cqlib.device` 和 `cqlib.circuit` 用于结果对象和设备配置。

### 从源码安装（开发）

```bash
# 安装 maturin
pip install maturin

# 构建并安装
cd crates/binding-python
maturin develop
```

---

## 2. 认证

### 2.1 首次登录

使用您的 API Key（OpenID）调用 `TianyanPlatform.login`。默认情况下，认证凭据会持久化存储至 `~/.cqlib/tianyan/credentials.json`（macOS/Linux）或 `%APPDATA%\cqlib\tianyan\credentials.json`（Windows），以供后续复用。

```python
import os
from cqlib_tianyan import TianyanPlatform

api_key = os.environ["TIANYAN_API_KEY"]
platform = TianyanPlatform.login(api_key)
```

### 2.2 复用已保存的凭据

后续运行时可直接从文件加载凭据，若 Token 已过期，库会自动刷新：

```python
platform = TianyanPlatform.from_credentials()
```

### 2.3 自定义认证选项

通过关键字参数控制凭据保存、自动刷新和存储路径：

```python
# 仅在内存中保存，不写入磁盘
platform = TianyanPlatform.login(
    api_key,
    save_credentials=False,
    auto_refresh=False,
)
```

| 选项 | 默认值 | 说明 |
|------|--------|------|
| `domain` | `"qc.zdxlz.com"` | 平台域名 |
| `save_credentials` | `True` | 登录或刷新后是否将凭据写入磁盘 |
| `auto_refresh` | `True` | Token 过期时是否自动重新登录 |
| `credentials_path` | `~/.cqlib/tianyan/credentials.json` | 自定义凭据文件路径 |

### 2.4 从自定义路径加载凭据

```python
platform = TianyanPlatform.from_credentials(
    credentials_path="/secure/vault/creds.json"
)
```

---

## 3. 列举与检查后端

### 3.1 列举所有后端

```python
backends = platform.list_backends()

for b in backends:
    print(f"{b.name:30} type={b.device_type} status={b.status}")
```

`backend.device_type` 返回设备的 `DeviceType`。
可使用 `.value` 读取字符串，或直接比较，例如 `backend.device_type == "simulator"`。

| 类型 | `.value` | 设备列表                                                                              |
|---|---|---------------------------------------------------------------------------------------|
| Simulator（仿真机） | `simulator` | `tianyan_sw`, `tianyan_s`, `tianyan_tn`, `tianyan_tnn`, `tianyan_sa`, `tianyan_swn`   |
| Photonic（光量子） | `photonic` | `tianyan-p2000`                                                                       |
| Superconducting（超导） | `superconducting` | `tianyan176`, `tianyan176-2`, `tianyan24`, `tianyan504`, `tianyan-287`, `tianyan-294` |

仅 `Superconducting` 支持下载配置和读取误差校准；依赖配置的比特数查询也仅支持超导设备。

仅 `Superconducting` 和 `Simulator` 可提交任务，`Photonic` 和 `IonTrap` 在提交前报错。其中 `tianyan_swn` 是密度矩阵带噪声仿真机，提交时必须通过关键字参数 `noise` 传入非空的 `TianyanNoiseModel`（见[第 9 节](#9-带噪声仿真tianyan_swn)）。

`Auto` 对非超导设备跳过配置下载和校准，返回原始计数；非超导设备显式设置 `Enabled` 会在提交前报错。`Disabled` 始终返回原始计数。`is_available` 只反映运行状态，不代表设备支持提交任务。

### 3.2 获取指定后端与原生门集

```python
backend = platform.get_backend("tianyan-287")
print(f"已选择: {backend.name} ({backend.status})")

# 查询平台目录中该后端支持的原生门集（超导真机与 tianyan_swn 等仿真机均支持）
native_gates = backend.native_gates()
print("原生门集:", [g.name for g in native_gates])
```

### 3.3 查看设备拓扑

仅超导设备支持以下配置查询。校准配置中包含量子比特/耦合器拓扑及硬件特性参数：

```python
device = backend.device_config()
topo = device.topology

print(f"物理比特数     : {backend.num_qubits()}")
print(f"可用拓扑比特数 : {topo.num_qubits}")
print(f"耦合数         : {topo.num_couplings}")

if device.calibration_time:
    print(f"校准时间 : {device.calibration_time}")
```

---

## 4. 提交线路

线路使用 **QCIS 字符串**表示，门操作和测量之间用 `\n` 分隔。

### 4.1 Bell 态示例

```python
# Bell 态 |Φ+⟩ = (|00⟩ + |11⟩) / √2
circuit = "H Q1\nH Q8\nCZ Q1 Q8\nH Q8\nM Q1\nM Q8"
shots = 1000

task = backend.run([circuit], shots)
print(f"任务 ID: {task.task_ids}")
```

`backend.run()` 立即返回 `TaskHandle`，线路已在云端排队，结果通过轮询获取。

### 4.2 使用快捷方式提交

也可以通过平台对象直接提交，无需先获取后端：

```python
task = platform.submit(
    circuits=[circuit],
    shots=1000,
    device_name="tianyan-287"
)
```

---

## 5. 获取结果

### 5.1 阻塞等待

轮询直到所有线路完成（或超时）：

`wait()` 和 `wait_raw()` 的 `timeout`、`poll_interval` 单位均为秒，
默认值分别为 `120.0` 和 `5.0`。可以直接调用 `task.wait()` 或 `task.wait_raw()`。

```python
results = task.wait(
    timeout=120,  # 最大等待时间（秒）
    poll_interval=5  # 轮询间隔（秒）
)

for r in results:
    print(f"任务 : {r.task_id}")
    print(f"计数 : {r.counts}")
    if r.probabilities:
        print(f"概率 : {r.probabilities}")
```

**默认行为**：`wait()` 会对超导设备在有校准数据且被测比特数 ≤ 14 时自动应用读取误差矫正（见第6节）。若需要获取原始计数：

```python
raw_results = task.wait_raw(timeout=120, poll_interval=5)
```

### 5.2 非阻塞状态查询

```python
partial = task.status()  # 可能少于已提交的线路数
print(f"{len(partial)}/{len(task.task_ids)} 已完成")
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

### 6.4 自动矫正（推荐）

`wait()` 使用 `CalibrationMode.Auto`（默认）策略，仅对超导设备下载配置，并在以下条件**同时**满足时应用矫正：

1. 后端存在可用的校准数据
2. 本次电路**测量的量子比特数 ≤ 14**

> **为何有 14 比特的限制？**
> 逆混淆矩阵的内存占用为 O(4ⁿ)，其中 n 为被测比特数。n = 14 时矩阵约占 2 GiB；n = 15 时约占 8 GiB。超过此阈值，`Auto` 模式会静默回退到原始计数，以防止内存溢出（OOM）。若您确定内存充足，可改用 `CalibrationMode.Enabled` 强制应用矫正。

```python
# 默认 CalibrationMode.Auto — ≤ 14 比特时自动矫正
results = task.wait(timeout=120, poll_interval=5)
```

### 6.5 矫正前后对比

```python
cal_results = task.wait(timeout=120, poll_interval=5)
raw_results = task.wait_raw(timeout=120, poll_interval=5)

for cr, rr in zip(cal_results, raw_results):
    print(f"矫正后: {cr.probabilities}")
    print(f"原始值: {rr.probabilities}")
```

---

## 7. 批量提交

天衍平台每次请求最多接受 **50 条线路**。`cqlib-tianyan` 会自动拆分并按批次顺序提交：

```python
# 120 条线路 — 自动拆分为 50 + 50 + 20 三批
circuits = ["H Q0\nM Q0"] * 120

task = backend.run(circuits, 1000)
# len(task.task_ids) == 120
```

结果按提交顺序返回。

---

## 8. 进阶：CalibrationMode

`CalibrationMode` 控制 `wait()` 的读取矫正行为：

| 枚举值 | 行为 |
|--------|------|
| `"auto"`（**默认**） | 仅超导设备在有校准数据**且**被测比特数 ≤ 14 时应用矫正；否则静默回退到原始计数 |
| `"enabled"` | 仅超导设备可强制应用矫正，不受比特数限制；其他类型在提交前报错，缺少校准数据时也报错（调用方需自行保证内存充足） |
| `"disabled"` | 始终返回原始计数，不进行任何矫正 |

> **`auto` 的 14 比特阈值**：混淆矩阵内存为 O(4ⁿ)，n > 14 时超过 2 GiB，`auto` 模式会自动回退以防 OOM。

在提交时指定矫正模式（接受字符串或 `CalibrationMode` 对象）：

`run(circuits, shots, *, calibration_mode="auto", noise=None)` 的校准与噪声参数只能按关键字传入，
`platform.submit()` 也支持同名参数。以下调用展示不同选项，每次调用都会提交新任务。
旧的 `run_raw()`、`run_with_mode()` 作为兼容别名保留，并发出 `DeprecationWarning`。

```python
from cqlib_tianyan import CalibrationMode

circuits = ["H Q1\nM Q1"]

# 强制矫正 — 无数据时报错
task = backend.run(circuits, 1000, calibration_mode="enabled")

# 跳过矫正
task = backend.run(circuits, 1000, calibration_mode="disabled")

# 传入 CalibrationMode 对象（与字符串等价）
mode = CalibrationMode("disabled")
task = backend.run(circuits, 1000, calibration_mode=mode)  # 直接传对象即可

# CalibrationMode 支持与字符串比较
assert mode == "disabled"   # True
assert mode == CalibrationMode("disabled")  # True
```

---

## 9. 带噪声仿真（`tianyan_swn`）

天衍平台的密度矩阵带噪声仿真机（`tianyan_swn`）支持在线路执行期间同时注入门噪声与测量（读取）噪声。提交时必须通过关键字参数 `noise` 传入非空的 `TianyanNoiseModel`；向其他后端传入 `noise` 会在发送 HTTP 前本地报错。

### 9.1 门噪声通道（`GateNoise`）

`GateNoise` 提供 6 个工厂方法，所有概率均需位于 `[0.0, 1.0]` 且最多 3 位小数，非法参数在构造时即抛出 `ValueError`：

| 工厂方法 | `noise_type` | 说明 |
|----------|--------------|------|
| `GateNoise.bit_flip(prob)` | `"bitflip"` | 比特翻转通道（Pauli-X 错误概率 `prob`） |
| `GateNoise.phase_flip(prob)` | `"phaseflip"` | 相位翻转通道（Pauli-Z 错误概率 `prob`） |
| `GateNoise.phase_bit_flip(prob)` | `"phasebitflip"` | 相位比特翻转通道（Pauli-Y 错误概率 `prob`） |
| `GateNoise.depolarizing(prob, num_qubits=1)` | `"depolarizing"` | 去极化通道（Qiskit 约定：`prob = 1.0` 为最大混合态），`num_qubits` 为 `1` 或 `2` |
| `GateNoise.pauli(ops, num_qubits=1)` | `"pauli"` | 自定义 Pauli 通道，`ops` 为 `[(算符串, 概率)]`（如 `[("x", 0.1), ("i", 0.9)]`），算符长度为 `num_qubits`（`1` 或 `2`），仅允许 `i/x/y/z` 且不重复，概率和必须为 `1.0` |
| `GateNoise.damping(amplitude_prob, phase_prob, dissipation_state=0.0)` | `"damping"` | 广义振幅 + 相位阻尼通道：`amplitude_prob` 为振幅阻尼概率、`phase_prob` 为相位阻尼概率、`dissipation_state` 为激发态布居（默认 `0.0`，向 `\|0⟩` 弛豫） |

### 9.2 读取噪声（`ReadoutNoise`）

`ReadoutNoise` 使用 2ⁿ × 2ⁿ 的行主序混淆矩阵描述测量错误，元素 `matrix[i][j] = P(测量态 j | 真实态 i)`；多比特规则中 `qubits[0]` 为最高位（MSB）：

| 工厂方法 | 说明 |
|----------|------|
| `ReadoutNoise.single_qubit(p_0_given_1, p_1_given_0)` | 单比特快捷构造（`p_0_given_1 = P(0\|1)`，`p_1_given_0 = P(1\|0)`），生成 `[[1 - p_1_given_0, p_1_given_0], [p_0_given_1, 1 - p_0_given_1]]` |
| `ReadoutNoise.from_matrix(matrix)` / `ReadoutNoise(matrix)` | 任意 `n` 比特混淆矩阵（`dim = 2^n`，`n >= 1`），要求方阵、元素在 `[0.0, 1.0]` 且最多 3 位小数、每行和为 `1.0` |

> **严格行求和说明**：天衍服务端按严格 IEEE-754 浮点判等检查读取矩阵每行之和。客户端在 `from_matrix()` 时会同步校验千分位整数和等于 `1000` 及左折叠 `float` 和严格等于 `1.0`，提前拒绝类似 `[0.7, 0.1, 0.1, 0.1]`（浮点累加为 `0.9999999999999999`）的输入。

### 9.3 组装规则与调试（`TianyanNoiseModel`）

`TianyanNoiseModel` 支持三类规则，所有 `add_*` 方法均原地修改模型并返回 `None`，同时支持 `len(model)`、`bool(model)`、`==`、`copy.copy()` / `copy.deepcopy()`：

| 方法 | 说明 |
|------|------|
| `model.add_gate_noise(noise, gates, qubits)` | 指定比特门噪声（`add_type = 0`）；`gates` 自动转小写并归一 QCIS 别名（如 `SDG` → `"sd"`、`TDG` → `"td"`、`RXX`/`PAULI_RXX` → `"paulirxx"`） |
| `model.add_all_qubit_gate_noise(noise, gates)` | 全部比特上的指定门噪声（`add_type = 1`） |
| `model.add_readout_noise(noise, qubits)` | 读取混淆矩阵噪声（`add_type = 2`），要求 `len(qubits) == noise.num_qubits` |
| `model.to_dict()` / `model.to_json()` | 导出天衍线协议 `{"noise": ..., "nm": ...}` 字典或 JSON 字符串（自动对相同通道去重） |

### 9.4 常见校验与异常规则

- **构造与添加阶段**：概率越界、超过 3 位小数、负比特索引、矩阵行和非 1、2-qubit 通道绑定已知非 2-qubit 门（如单比特门或三比特 `CCX`）或少于 2 个比特、以及同一通道重复添加到相同规则类型（`add_type`）均会抛出 `ValueError`（天衍服务端不允许重复通道定义，也不允许同一 `noise_id` 重复相同 `add_type`；为多比特分别添加单比特读取噪声时需提供各自独立的误差参数，或使用 $2^n \times 2^n$ 联合读取矩阵）。
- **提交阶段**：向 `tianyan_swn` 提交未带 `noise` 或传入空模型、向非 `tianyan_swn` 后端传入 `noise`、或在 `tianyan_swn` 上显式指定 `calibration_mode="enabled"`，均会在发送 HTTP 请求前本地报错。
- **批量提交与线程安全**：超过 50 条线路拆批提交时，每批自动携带相同的 `noise` / `nm`；提交网络请求期间会释放 GIL。

### 9.5 完整端到端示例：Bernstein–Vazirani 算法（构建 → 按后端原生门集编译 → 挂噪声 → 提交执行）

下面以 **3 比特 Bernstein–Vazirani 算法**（寻找秘密比特串 `s = "101"`，共 3 个数据比特 + 1 个辅助比特；无噪时 100% 测量到 `"101"`）为例，演示完整的 `cqlib` + `cqlib-tianyan` 工作流：先从 `tianyan_swn` 拉取平台原生门集，再用 `cqlib.compile.compile` 将逻辑门 `H`/`X`/`CX` 编译为原生基础门集，最后按原生单/双比特门自动构建 `TianyanNoiseModel` 并提交执行：

```python
from cqlib import Circuit
from cqlib.compile import compile as cq_compile
from cqlib.ir import qcis
from cqlib_tianyan import GateNoise, ReadoutNoise, TianyanNoiseModel

# 1. 指定密度矩阵带噪声后端，并从平台拉取原生门集
backend = platform.get_backend("tianyan_swn")
native_gates = backend.native_gates()
print("tianyan_swn 原生门集:", [g.name for g in native_gates])

# 2. 使用 cqlib 构建 3 比特 Bernstein–Vazirani 线路（秘密串 s = "101"）
secret = "101"
n = len(secret)
qc = Circuit(n + 1)
qc.x(n)
for q in range(n + 1):
    qc.h(q)
# Oracle：对 s 中为 '1' 的位施加 CX(数据比特 -> 辅助比特)
for q, bit in enumerate(reversed(secret)):
    if bit == "1":
        qc.cx(q, n)
for q in range(n):
    qc.h(q)
    qc.measure(q)

# 3. 按后端原生门集做量子门编译，并导出 QCIS
compiled = cq_compile(qc, target_basis=native_gates)
qcis_str = qcis.dumps(compiled.circuit)

# 4. 按后端原生单/双比特门自动构建 TianyanNoiseModel
one_q_gates = [g.name for g in native_gates if g.standard_gate.num_qubits == 1]
two_q_gates = [g.name for g in native_gates if g.standard_gate.num_qubits == 2]

model = TianyanNoiseModel()
model.add_all_qubit_gate_noise(
    GateNoise.depolarizing(0.002, num_qubits=1), one_q_gates
)
model.add_all_qubit_gate_noise(
    GateNoise.depolarizing(0.01, num_qubits=2), two_q_gates
)
# 为每个被测比特配置各自独立的读取误差参数
readout_params = [(0.02, 0.01), (0.025, 0.015), (0.015, 0.01)]
for q, (p0_given_1, p1_given_0) in enumerate(readout_params):
    model.add_readout_noise(ReadoutNoise.single_qubit(p0_given_1, p1_given_0), [q])

# 5. 提交到 tianyan_swn 并查看测量结果（也可使用 platform.submit(..., noise=model)）
task = backend.run([qcis_str], shots=2000, noise=model)
results = task.wait(timeout=120.0, poll_interval=5.0)
print("Bernstein–Vazirani 带噪声仿真结果:", results[0].counts)
```

---

## 10. 错误处理

认证、网络请求和任务操作的天衍平台错误会抛出 `TianyanError`，它继承自 `RuntimeError`。噪声参数或规则校验失败时会抛出 `ValueError`。

```python
from cqlib_tianyan import TianyanError, TianyanPlatform

try:
    platform = TianyanPlatform.login("invalid_key")
except TianyanError as e:
    print(f"登录失败: {e}")
```

常见错误：

| 场景 | 异常信息 |
|------|----------|
| 登录失败或 Token 无效 | 认证相关错误 |
| 网络或 HTTP 错误 | 连接超时等 |
| 找不到指定后端 | 设备不存在 |
| 噪声参数或规则不合法 | `ValueError`（概率越界、超过 3 位小数、行和非 1、元数不匹配等） |
| 提交参数错误 | 空线路列表、`shots=0`、`tianyan_swn` 缺少噪声模型等 |
| 超时 | `wait()` 在 timeout 内未收到全部结果 |

---

## 11. 运行测试

### 环境变量

| 变量 | 必需 | 说明 |
|------|------|------|
| `TIANYAN_API_KEY` | 集成测试 | 天衍平台 API Key |
| `TIANYAN_DOMAIN` | 可选 | 自定义域名 |
| `TIANYAN_DEVICE` | 可选 | 目标设备名称（如 "tianyan-287"） |

### 运行测试

```bash
# 运行所有测试（需要 API Key）
TIANYAN_API_KEY="your_key" pytest tests/ -v

# 指定设备运行测试
TIANYAN_API_KEY="your_key" TIANYAN_DEVICE="tianyan-287" pytest tests/ -v

# 仅运行单元测试（无需 API Key）
pytest tests/ -v -m "not integration"

# 包含慢测试（长超时）
TIANYAN_API_KEY="your_key" PYTEST_RUN_SLOW=1 pytest tests/ -v
```

---

## 完整示例

```python
import os
from cqlib_tianyan import TianyanPlatform, CalibrationMode

# 1. 认证（凭据保存至 ~/.cqlib/tianyan/）
api_key = os.environ["TIANYAN_API_KEY"]
platform = TianyanPlatform.login(api_key)

# 2. 选择后端
backend = platform.get_backend("tianyan-287")

# 3. 查看设备信息
print(f"设备: {backend.name}")
print(f"状态: {backend.status}")
print(f"物理比特数: {backend.num_qubits()}")

# 4. 提交 Bell 态线路（tianyan-287 上 Q1 ↔ Q8 耦合）
circuit = "H Q1\nH Q8\nCZ Q1 Q8\nH Q8\nM Q1\nM Q8"
task = backend.run([circuit], 1000)

# 5. 等待并打印矫正后的结果（默认 CalibrationMode.Auto）
results = task.wait(timeout=120, poll_interval=5)
for r in results:
    print(f"任务 ID: {r.task_id}")
    print(f"计数: {r.counts}")
    print(f"概率: {r.probabilities}")
```
