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
  <a href="../ja/README.md">日本語</a> ·
  <strong>한국어</strong> ·
  <a href="../es/README.md">Español</a> ·
  <a href="../fr/README.md">Français</a> ·
  <a href="../de/README.md">Deutsch</a> ·
  <a href="../pt-BR/README.md">Português (Brasil)</a>
</p>

# racepin — 재컴파일 없이 Linux 레이스 컨디션 재현

`racepin`은 기존 Linux x86_64 바이너리에서 의심되는 스레드 인터리빙을 검증합니다. 두 스레드가 만날 지점과 먼저 재개할 스레드를 지정하고 결과를 확인하세요.

[빠른 시작](https://runtwice.github.io/racepin/ko/) · [v0.1.3](https://github.com/RunTwice/racepin/releases/tag/v0.1.3) · [CI](https://github.com/RunTwice/racepin/actions/workflows/ci.yml) · [MIT](../../LICENSE) · [Agent 가이드](../../llms.txt) · [예제 실행](#quick-start)

## 왜 80 출금 두 번으로 잔액이 −60이 될까요?

잔액 100에서 스레드 A가 확인 후 잠금을 풀고 대기하는 사이 스레드 B가 80을 출금하고, A가 오래된 판단으로 다시 80을 차감합니다([C++ 예제](../../examples/01-cpp-check-then-act/README.md)):

| 질문 | 예제 증거 |
| --- | --- |
| 두 스레드가 지정 지점에 도달했나요? | `verdict`=`triggered` 및 `rendezvous_count` ≥ 1. |
| 잔액 규칙을 위반했나요? | `OVERDRAFT_BUG` 출력 및 종료 코드 `42`. |

## 설치

자식 프로세스 추적이 허용되는 Linux x86_64 환경이 필요합니다. [v0.1.3](https://github.com/RunTwice/racepin/releases/tag/v0.1.3) 정적 `musl` 바이너리(SHA-256 포함):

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

또는 Rust 1.85+ / Cargo로 빌드:

```sh
cargo install --locked --git https://github.com/RunTwice/racepin --tag v0.1.3
```

**버전 안내**: 예제는 [v0.1.3](https://github.com/RunTwice/racepin/blob/v0.1.3/skills/racepin/SKILL.md) 기준이며 [개발 브랜치](../../skills/racepin/SKILL.md)에 `--receipt`, `--exit-policy`, `child_outcome`이 추가되었습니다([비교](https://github.com/RunTwice/racepin/compare/v0.1.3...main)).

<a id="quick-start"></a>

## 빠른 시작 및 예제

`racepin`을 `PATH`에 추가한 뒤 실행하여 `OVERDRAFT_BUG balance=-60`과 `EXAMPLE_01_OK`를 확인하세요:

```sh
git clone --depth 1 --branch v0.1.3 https://github.com/RunTwice/racepin.git
cd racepin
bash examples/01-cpp-check-then-act/run.sh
```

| 작업 | 명령 |
| --- | --- |
| 기존 바이너리 심볼 찾기 | `racepin symbols` |
| 단일 지점 타이밍 윈도우 확장 | `racepin delay` |
| 두 스레드 동기화 및 순서 제어 | `racepin barrier` · [C++ 예제](../../examples/01-cpp-check-then-act/README.md) |
| 별도 프로세스와 조율 | `racepin hold` · [worker 예제](../../examples/02-cross-process-hold/run.sh) |
| 실행 중인 프로세스 관찰 | `racepin attach` |

## 다른 도구와의 비교

- **스트레스 루프**: 스케줄을 반복 샘플링합니다. 두 이벤트를 지정할 수 있다면 `racepin`이 직접적입니다.
- **[ThreadSanitizer](https://clang.llvm.org/docs/ThreadSanitizer.html)**: 비동기 접근을 찾지만 개별 락이 걸린 논리 레이스는 잡지 못합니다.
- **[rr](https://rr-project.org/)**: 기록된 실행을 리플레이합니다. 실패 기록이 없을 때 가설을 시험하려면 `racepin`을 사용하세요.

## FAQ

### 재컴파일·root 없이 재현하려면?
자식 추적이 가능한 호스트에서 `racepin barrier`를 사용하고 결과를 독립적으로 검증하세요.

### 비-root에서 `attach --pid`가 실패하는 이유는?
Linux 추적 정책 때문입니다. spawn 모드를 사용하세요.

### CI 종료 코드 처리는?
**v0.1.3**에서는 `verdict`와 `exit_code`/`exit_signal`을 분리 검사하며 **main**은 `--exit-policy tool|child|strict`와 `child_outcome`을 지원합니다.

### stdout과 JSON 영수증을 분리하려면?
**main**의 `--receipt <FILE>` 옵션을 사용하세요.

### 가짜 통과 방지 방식은?
`not_triggered`는 미검증 상태를 의미하며 `triggered`는 합류만 증명합니다.

## 제한 사항

- **Linux x86_64 전용** (`ptrace`, `DR0–DR3` 최대 4슬롯).
- **네이티브 바이너리 대상** (PIE/비-PIE, DWARF 필요, JIT 제외).
- **선택 지점만 제어**하며 나머지는 호스트 스케줄러에 따릅니다.

## 관련 프로젝트

[RunTwice](https://github.com/RunTwice)는 위험 동작을 실제로 건드리는 테스트로 변경 사항을 검증합니다.

- [runtwice](https://github.com/RunTwice/runtwice): 지정한 회귀를 테스트가 잡는지 확인.
- [subsim](https://github.com/RunTwice/subsim): C++17 모듈 결정론적 시뮬레이션(DST) 및 시드 리플레이.

## 라이선스

MIT · [LICENSE](../../LICENSE).
