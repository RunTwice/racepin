<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../assets/logo-dark.svg">
    <img alt="racepin" src="../../assets/logo-light.svg" width="184">
  </picture>
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <strong>简体中文</strong> ·
  <a href="../zh-TW/README.md">繁體中文</a> ·
  <a href="../ja/README.md">日本語</a> ·
  <a href="../ko/README.md">한국어</a> ·
  <a href="../es/README.md">Español</a> ·
  <a href="../fr/README.md">Français</a> ·
  <a href="../de/README.md">Deutsch</a> ·
  <a href="../pt-BR/README.md">Português (Brasil)</a>
</p>

# racepin — 免重编译复现 Linux 竞态条件

`racepin` 帮你在已有的 Linux x86_64 二进制上验证可疑的线程交错：指定两个线程的会合点、设置谁先恢复执行，再检查程序结果。前提是你对竞态可能发生的位置有假设。

[快速开始](https://runtwice.github.io/racepin/zh-CN/) · [版本 v0.1.3](https://github.com/RunTwice/racepin/releases/tag/v0.1.3) · [CI](https://github.com/RunTwice/racepin/actions/workflows/ci.yml) · [MIT](../../LICENSE) · [Agent 指南](../../llms.txt) · [运行示例](#quick-start)

## 为什么两次扣款 80 会让余额变成 −60？

账户初始余额为 100。线程 A 检查余额后释放锁并等待；线程 B 扣款 80；线程 A 再用过期判断扣款 80。每次余额访问都持锁，但组合操作仍会透支。在 [C++ check-then-act 示例](../../examples/01-cpp-check-then-act/README.md) 中，普通运行预期 5 次全通过，而受控运行会分别核对两个事实：

| 问题 | 示例中的证据 |
| --- | --- |
| 两个线程是否都到达了指定位置？ | `verdict` 为 `triggered`，且 `rendezvous_count` ≥ 1。 |
| 程序是否违反了余额不变量？ | 示例输出 `OVERDRAFT_BUG`，退出码为 `42`。 |

## 安装

需要支持追踪自有子进程的 Linux x86_64 环境。[v0.1.3](https://github.com/RunTwice/racepin/releases/tag/v0.1.3) 提供静态 `musl` 二进制（含 SHA-256 校验）：

```sh
(
  set -e
  pkg=racepin-v0.1.3-x86_64-unknown-linux-musl
  url=https://github.com/RunTwice/racepin/releases/download/v0.1.3
  curl -fLO "$url/$pkg.tar.gz"
  curl -fLO "$url/$pkg.tar.gz.sha256"
  sha256sum -c "$pkg.tar.gz.sha256"
  tar -xzf "$pkg.tar.gz"
  install -Dm755 "$pkg/racepin" "$HOME/.local/bin/racepin"
)
export PATH="$HOME/.local/bin:$PATH"
```

或使用 Rust 1.85+ 与 Cargo 构建指定标签：

```sh
cargo install --locked --git https://github.com/RunTwice/racepin --tag v0.1.3
```

**版本说明**：示例基于 [v0.1.3](https://github.com/RunTwice/racepin/blob/v0.1.3/skills/racepin/SKILL.md)。[开发分支](../../skills/racepin/SKILL.md) 新增了 `--receipt`、`--exit-policy` 与 `child_outcome`，请以 `racepin --help` 为准（[版本差异](https://github.com/RunTwice/racepin/compare/v0.1.3...main)）。

<a id="quick-start"></a>

## 快速开始与可运行示例

将 `racepin` 加入 `PATH` 后，使用 Git、Bash、Python 3 和支持 C++17 的 g++ 运行银行示例，确认输出 `OVERDRAFT_BUG balance=-60` 与 `EXAMPLE_01_OK`：

```sh
git clone --depth 1 --branch v0.1.3 https://github.com/RunTwice/racepin.git
cd racepin
bash examples/01-cpp-check-then-act/run.sh
```

| 任务 | 命令 |
| --- | --- |
| 查找已有程序中的符号 | `racepin symbols` |
| 拉宽单点时间窗口 | `racepin delay` |
| 协调两个线程并指定放行顺序 | `racepin barrier` · [C++ 扣款示例](../../examples/01-cpp-check-then-act/README.md) |
| 与独立进程协同 | `racepin hold` · [worker 示例](../../examples/02-cross-process-hold/run.sh) |
| 在权限允许时观测运行中进程 | `racepin attach` |

## 与其他手段的对比

- **压力循环**：反复随机采样调度；当你已经能指出两个关键事件时，用 `racepin` 更直接。
- **[ThreadSanitizer](https://clang.llvm.org/docs/ThreadSanitizer.html)**：擅长发现未同步内存访问；银行示例中每次访问都持锁，但检查与扣款之间仍存在逻辑竞态。
- **[rr](https://rr-project.org/)**：擅长重放已录制执行；在还没有失败录像时，用 `racepin` 主动验证可疑交错。

## 常见问题

### 如何在不重编译、无 root 时复现 Linux C++ 或 Rust 竞态？
在允许追踪自有子进程的主机上，对已有二进制的疑似事件使用 `racepin barrier`（参考 [示例](../../examples/01-cpp-check-then-act/README.md)），并独立检查程序结果。

### 为什么 `racepin attach --pid <PID>` 无 root 会失败？
Linux 策略（如 `yama.ptrace_scope=1`）通常允许追踪自己启动的子进程，但会限制 attach 到无关的运行中进程。

### CI 或回归脚本应如何处理退出码？
在 **v0.1.3** 中，请分别检查 JSON 的调度 `verdict` 与子进程的 `exit_code`/`exit_signal`。在 **main** 上，`delay`/`barrier`/`hold` 新增 `--exit-policy tool|child|strict`（默认 `tool`；`child` 透传退出码；`strict` 在漏命中时返回 `3`）及 `child_outcome` 字段。

### 如何分离 JSON 回执与子进程 stdout？
在 **main** 上使用 `--receipt <FILE>`（同时加 `--json` 会两处输出）；在 **v0.1.3** 中，示例将诊断输出到 stderr。

### `racepin` 如何防假绿？
`not_triggered` 说明目标调度未被测到。对 `barrier` 而言，`triggered` 只代表两线程已会合，是否触发业务错误需由独立断言判断。

## 限制

- **仅限 Linux x86_64**：使用 `ptrace` 和最多 4 个硬件断点槽位（`DR0–DR3`），静态二进制仍受内核策略限制。
- **原生二进制**：面向 C/C++/Rust/Go（支持 PIE 与非 PIE）；文件/行号定位需要 DWARF 调试信息；不支持动态重定位代码的 JIT。
- **仅控制选定位置**：其余工作仍由宿主机调度器决定，通过只覆盖你实际演练过的顺序。

## 相关项目

[RunTwice](https://github.com/RunTwice) 帮助开发者与编程 Agent 用真正触达风险行为的测试验证改动。

- [runtwice](https://github.com/RunTwice/runtwice)：验证测试套是否能抓住你指定的回归。
- [subsim](https://github.com/RunTwice/subsim)：面向 C++17 模块的确定性仿真测试（DST）与种子重放。

## 许可证

MIT · [LICENSE](../../LICENSE).
