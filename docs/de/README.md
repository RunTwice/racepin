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
  <a href="../ko/README.md">한국어</a> ·
  <a href="../es/README.md">Español</a> ·
  <a href="../fr/README.md">Français</a> ·
  <strong>Deutsch</strong> ·
  <a href="../pt-BR/README.md">Português (Brasil)</a>
</p>

# racepin — Linux Race Conditions ohne Neukompilierung reproduzieren

`racepin` prüft ein vermutetes Thread-Interleaving in einem vorhandenen Linux-x86_64-Binary: Treffpunkt wählen, Reihenfolge festlegen und Ergebnis prüfen.

[Schnellstart](https://runtwice.github.io/racepin/de/) · [v0.1.3](https://github.com/RunTwice/racepin/releases/tag/v0.1.3) · [CI](https://github.com/RunTwice/racepin/actions/workflows/ci.yml) · [MIT](../../LICENSE) · [Agent-Leitfaden](../../llms.txt) · [Beispiel starten](#quick-start)

## Warum ergeben zwei Abhebungen von 80 einen Kontostand von −60?

Startstand ist 100. Thread A prüft, gibt das Lock frei und wartet; B hebt 80 ab; A zieht weitere 80 anhand des veralteten Werts ab ([C++-Beispiel](../../examples/01-cpp-check-then-act/README.md)):

| Frage | Nachweis im Beispiel |
| --- | --- |
| Haben beide Threads die gewählten Punkte erreicht? | `verdict` ist `triggered` und `rendezvous_count` ≥ 1. |
| Wurde die Kontoregel verletzt? | Ausgabe `OVERDRAFT_BUG` und Exit-Code `42`. |

## Installation

Linux x86_64 mit Trace-Recht für eigene Kindprozesse. Statisches `musl`-Binary [v0.1.3](https://github.com/RunTwice/racepin/releases/tag/v0.1.3):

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

Oder mit Rust 1.85+ und Cargo bauen:

```sh
cargo install --locked --git https://github.com/RunTwice/racepin --tag v0.1.3
```

**Version**: Beispiele nutzen [v0.1.3](https://github.com/RunTwice/racepin/blob/v0.1.3/skills/racepin/SKILL.md); [main](../../skills/racepin/SKILL.md) ergänzt `--receipt`, `--exit-policy` und `child_outcome` ([Vergleich](https://github.com/RunTwice/racepin/compare/v0.1.3...main)).

<a id="quick-start"></a>

## Schnellstart & Beispiele

Mit `racepin` im `PATH` auf `OVERDRAFT_BUG balance=-60` und `EXAMPLE_01_OK` prüfen:

```sh
git clone --depth 1 --branch v0.1.3 https://github.com/RunTwice/racepin.git
cd racepin
bash examples/01-cpp-check-then-act/run.sh
```

| Aufgabe | Befehl |
| --- | --- |
| Symbole finden | `racepin symbols` |
| Zeitfenster aufweiten | `racepin delay` |
| Zwei Threads koordinieren | `racepin barrier` · [C++-Beispiel](../../examples/01-cpp-check-then-act/README.md) |
| Mit eigenem Prozess abstimmen | `racepin hold` · [Worker-Beispiel](../../examples/02-cross-process-hold/run.sh) |
| Laufenden Prozess beobachten | `racepin attach` |

## Warum `racepin`?

- **Stressschleifen**: zufällige Schedules; `racepin` koordiniert gezielt zwei benannte Ereignisse.
- **[ThreadSanitizer](https://clang.llvm.org/docs/ThreadSanitizer.html)**: erkennt unsynchronisierte Zugriffe, keine logischen Races trotz einzelner Locks.
- **[rr](https://rr-project.org/)**: spielt Aufzeichnungen ab; `racepin` testet eine Hypothese vor einer Aufzeichnung.

## FAQ

### Ohne Neukompilierung und Root reproduzieren?
`racepin barrier` im Spawn-Modus nutzen und die Invariante unabhängig prüfen.

### Exit-Codes in CI?
In **v0.1.3** `verdict` und `exit_code`/`exit_signal` getrennt auswerten. Auf **main** gibt es `--exit-policy tool|child|strict` und `child_outcome`.

### JSON von stdout trennen?
Auf **main** `--receipt <FILE>` nutzen; das **v0.1.3**-Beispiel schreibt Diagnosen nach stderr.

### Wie werden False Greens verhindert?
`not_triggered` bedeutet ungetestet; `triggered` beweist nur das Zusammentreffen.

## Einschränkungen

- **Nur Linux x86_64** (`ptrace`, max. 4 Slots `DR0–DR3`).
- **Native Binaries** (PIE/Non-PIE, DWARF für Zeilen, kein JIT).
- **Nur gewählte Punkte**: Rest hängt vom OS-Scheduler ab.

## Verwandte Projekte

[RunTwice](https://github.com/RunTwice) hilft Änderungen gezielt gegen Risiken zu testen.

- [runtwice](https://github.com/RunTwice/runtwice): prüft, ob Tests eine vorgegebene Regression fangen.
- [subsim](https://github.com/RunTwice/subsim): deterministische Simulation für C++17-Module.

## Lizenz

MIT · [LICENSE](../../LICENSE).
