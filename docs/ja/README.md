<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../assets/logo-dark.svg">
    <img alt="racepin" src="../../assets/logo-light.svg" width="184">
  </picture>
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="../zh-CN/README.md">简体中文</a> ·
  <a href="../zh-TW/README.md">繁體中文</a> ·
  <strong>日本語</strong> ·
  <a href="../ko/README.md">한국어</a> ·
  <a href="../es/README.md">Español</a> ·
  <a href="../fr/README.md">Français</a> ·
  <a href="../de/README.md">Deutsch</a> ·
  <a href="../pt-BR/README.md">Português (Brasil)</a>
</p>

# racepin — 再コンパイルなしで Linux 競合状態を再現

`racepin` は既存の Linux x86_64 バイナリで疑わしいスレッド交錯を検証します。2 スレッドの合流点と再開順序を指定し、プログラムの結果を確認してください。

[クイックスタート](https://runtwice.github.io/racepin/ja/) · [v0.1.3](https://github.com/RunTwice/racepin/releases/tag/v0.1.3) · [CI](https://github.com/RunTwice/racepin/actions/workflows/ci.yml) · [MIT](../../LICENSE) · [Agent ガイド](../../llms.txt) · [例を実行](#quick-start)

## なぜ 80 の引き出し 2 回で残高が −60 になるのか？

初期残高 100 に対し、スレッド A が残高確認後にロックを離して待機し、B が 80 を引き出し、A が古い判断でさらに 80 を引きます。各アクセスはロックされていますが全体で過引き出しになります（[C++ 例](../../examples/01-cpp-check-then-act/README.md)）：

| 確認事項 | 例での証拠 |
| --- | --- |
| 両スレッドが指定点に到達したか？ | `verdict` が `triggered` かつ `rendezvous_count` ≥ 1。 |
| 残高ルールに違反したか？ | `OVERDRAFT_BUG` を出力し終了コード `42`。 |

## インストール

自分の子プロセスをトレース可能な Linux x86_64 環境が必要です。[v0.1.3](https://github.com/RunTwice/racepin/releases/tag/v0.1.3) の静的 `musl` バイナリ（SHA-256 検証付き）：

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

または Rust 1.85+ / Cargo でビルド：

```sh
cargo install --locked --git https://github.com/RunTwice/racepin --tag v0.1.3
```

**バージョン注意**：例は [v0.1.3](https://github.com/RunTwice/racepin/blob/v0.1.3/skills/racepin/SKILL.md) 準拠。[開発ブランチ](../../skills/racepin/SKILL.md) では `--receipt`、`--exit-policy`、`child_outcome` を追加（[差分](https://github.com/RunTwice/racepin/compare/v0.1.3...main)）。

<a id="quick-start"></a>

## クイックスタートと実行例

`racepin` を `PATH` に通し、`OVERDRAFT_BUG balance=-60` と `EXAMPLE_01_OK` を確認します：

```sh
git clone --depth 1 --branch v0.1.3 https://github.com/RunTwice/racepin.git
cd racepin
bash examples/01-cpp-check-then-act/run.sh
```

| 用途 | コマンド |
| --- | --- |
| 既存バイナリのシンボル検索 | `racepin symbols` |
| 単一地点の時間窓を拡張 | `racepin delay` |
| 2 スレッドの同期と順序制御 | `racepin barrier` · [C++ 例](../../examples/01-cpp-check-then-act/README.md) |
| 別プロセスと協調 | `racepin hold` · [worker 例](../../examples/02-cross-process-hold/run.sh) |
| 実行中プロセスの観測 | `racepin attach` |

## 他手法との違い

- **負荷ループ**：スケジュールを確率的に試します。2 イベントを特定できるなら `racepin` が直接的です。
- **[ThreadSanitizer](https://clang.llvm.org/docs/ThreadSanitizer.html)**：未同期アクセスを検出しますが、個別ロック付きの論理競合は見逃します。
- **[rr](https://rr-project.org/)**：記録済み実行を再生します。失敗記録がない段階で仮説を試す際に `racepin` を使えます。

## FAQ

### 再コンパイル・root なしで競合を再現するには？
自分の子プロセスをトレースできる環境で `racepin barrier` を使い、プログラムの結果を独立に検証してください。

### 非 root で `attach --pid` が失敗する理由は？
Linux の `ptrace` ポリシーによる制限です。spawn モードを使用してください。

### CI の終了コードはどう扱いますか？
**v0.1.3** では `verdict` と `exit_code`/`exit_signal` を個別に確認。**main** では `--exit-policy tool|child|strict` と `child_outcome` に対応しています。

### JSON レシートを stdout と分離するには？
**main** は `--receipt <FILE>` に対応。**v0.1.3** の例では診断を stderr に出力します。

### 偽グリーンをどう防ぎますか？
`not_triggered` は未テストです。`triggered` は合流成功を示し、不変条件違反は別途確認します。

## 制限

- **Linux x86_64 専用**（`ptrace` と `DR0–DR3` 最大 4 スロット）。
- **ネイティブバイナリ対象**（PIE / 非 PIE 対応、行番号には DWARF が必要、JIT 対象外）。
- **指定点のみ制御**：その他の処理は OS スケジューラ次第です。

## 関連プロジェクト

[RunTwice](https://github.com/RunTwice) はリスクある挙動に触れるテストで変更を検証します。

- [runtwice](https://github.com/RunTwice/runtwice)：指定したリグレッションをテストが検知するか確認。
- [subsim](https://github.com/RunTwice/subsim)：C++17 モジュール向け決定論的シミュレーションとシード再実行。

## ライセンス

MIT · [LICENSE](../../LICENSE).
