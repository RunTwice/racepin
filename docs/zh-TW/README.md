<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../assets/logo-dark.svg">
    <img alt="racepin" src="../../assets/logo-light.svg" width="184">
  </picture>
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="../zh-CN/README.md">简体中文</a> ·
  <strong>繁體中文</strong> ·
  <a href="../ja/README.md">日本語</a> ·
  <a href="../ko/README.md">한국어</a> ·
  <a href="../es/README.md">Español</a> ·
  <a href="../fr/README.md">Français</a> ·
  <a href="../de/README.md">Deutsch</a> ·
  <a href="../pt-BR/README.md">Português (Brasil)</a>
</p>

# racepin — 免重編譯重現 Linux 競態條件

`racepin` 協助你在既有的 Linux x86_64 二進位檔上測試可疑的執行緒交錯：指定兩個執行緒的會合點、決定誰先恢復執行，再檢查程式結果。

[快速開始](https://runtwice.github.io/racepin/zh-TW/) · [版本 v0.1.3](https://github.com/RunTwice/racepin/releases/tag/v0.1.3) · [CI](https://github.com/RunTwice/racepin/actions/workflows/ci.yml) · [MIT](../../LICENSE) · [Agent 指南](../../llms.txt) · [執行範例](#quick-start)

## 為什麼兩次扣款 80 會讓餘額變成 −60？

帳戶起始餘額為 100。執行緒 A 檢查餘額後釋放鎖並等待；執行緒 B 扣款 80；執行緒 A 再依舊結果扣款 80。每次存取都持鎖，但組合操作仍會透支。詳見 [C++ check-then-act 範例](../../examples/01-cpp-check-then-act/README.md)：

| 問題 | 範例中的證據 |
| --- | --- |
| 兩個執行緒是否都到達指定位置？ | `verdict` 為 `triggered`，且 `rendezvous_count` ≥ 1。 |
| 程式是否違反餘額不變量？ | 範例印出 `OVERDRAFT_BUG` 並以結束碼 `42` 結束。 |

## 安裝

需要允許追蹤自有子程序的 Linux x86_64 環境。[v0.1.3](https://github.com/RunTwice/racepin/releases/tag/v0.1.3) 提供靜態 `musl` 二進位檔（附 SHA-256）：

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

或使用 Rust 1.85+ 與 Cargo 建置標籤版本：

```sh
cargo install --locked --git https://github.com/RunTwice/racepin --tag v0.1.3
```

**版本說明**：範例使用 [v0.1.3](https://github.com/RunTwice/racepin/blob/v0.1.3/skills/racepin/SKILL.md)；[開發分支](../../skills/racepin/SKILL.md) 新增 `--receipt`、`--exit-policy` 與 `child_outcome`（[版本差異](https://github.com/RunTwice/racepin/compare/v0.1.3...main)）。

<a id="quick-start"></a>

## 快速開始與可執行範例

將 `racepin` 加入 `PATH` 後，以 Git、Bash、Python 3 與支援 C++17 的 g++ 執行範例，確認出現 `OVERDRAFT_BUG balance=-60` 與 `EXAMPLE_01_OK`：

```sh
git clone --depth 1 --branch v0.1.3 https://github.com/RunTwice/racepin.git
cd racepin
bash examples/01-cpp-check-then-act/run.sh
```

| 任務 | 命令 |
| --- | --- |
| 搜尋既有程式的符號 | `racepin symbols` |
| 拉寬單一位置的時間視窗 | `racepin delay` |
| 協調兩個執行緒並決定放行順序 | `racepin barrier` · [C++ 範例](../../examples/01-cpp-check-then-act/README.md) |
| 與獨立程序協同 | `racepin hold` · [worker 範例](../../examples/02-cross-process-hold/run.sh) |
| 在權限允許時觀測執行中程序 | `racepin attach` |

## 與其他方法的比較

- **壓力迴圈**：隨機抽樣排程；若已能點名兩個關鍵事件，用 `racepin` 更直接。
- **[ThreadSanitizer](https://clang.llvm.org/docs/ThreadSanitizer.html)**：偵測未同步記憶體存取；銀行範例每次存取都持鎖，仍會發生邏輯競態。
- **[rr](https://rr-project.org/)**：重播已錄製執行；尚未取得失敗錄影時，可用 `racepin` 主動驗證可疑順序。

## 常見問題

### 如何在無 root、不重編譯下重現競態？
對既有二進位檔的可疑事件使用 `racepin barrier`，並獨立檢查程式結果。

### 為什麼無 root 時 `attach --pid` 會失敗？
Linux 政策可能限制 attach 無關的執行中程序；請改用 spawn 模式。

### CI 如何處理結束碼？
**v0.1.3** 請分別檢查 `verdict` 與 `exit_code`/`exit_signal`；**main** 支援 `--exit-policy tool|child|strict` 與 `child_outcome`。

### 如何分離 JSON 回執與 stdout？
**main** 支援 `--receipt <FILE>`；**v0.1.3** 範例將診斷訊息導向 stderr。

### 如何避免假綠？
`not_triggered` 代表未測到目標排程；`triggered` 僅代表執行緒會合，是否出錯須由業務斷言判定。

## 限制

- **僅限 Linux x86_64**（`ptrace` 與最多 4 個 `DR0–DR3` 硬體中斷點）。
- **原生二進位檔**：支援 PIE 與非 PIE；行號定位需 DWARF 資訊；不涵蓋 JIT。
- **僅控制指定點**：其餘排程仍由作業系統決定。

## 相關專案

[RunTwice](https://github.com/RunTwice) 協助開發者與程式開發 Agent 驗證風險行為。

- [runtwice](https://github.com/RunTwice/runtwice)：驗證測試是否能抓住你指定的回歸。
- [subsim](https://github.com/RunTwice/subsim)：C++17 模組的確定性模擬測試（DST）與種子重播。

## 授權

MIT · [LICENSE](../../LICENSE).
