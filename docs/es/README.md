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
  <strong>Español</strong> ·
  <a href="../fr/README.md">Français</a> ·
  <a href="../de/README.md">Deutsch</a> ·
  <a href="../pt-BR/README.md">Português (Brasil)</a>
</p>

# racepin — Reproduce una condición de carrera en Linux sin recompilar

`racepin` permite probar un intercalado de hilos sospechado en un binario Linux x86_64 existente: elige dónde se encuentran dos hilos, cuál reanuda primero y comprueba el resultado.

[Inicio rápido](https://runtwice.github.io/racepin/es/) · [v0.1.3](https://github.com/RunTwice/racepin/releases/tag/v0.1.3) · [CI](https://github.com/RunTwice/racepin/actions/workflows/ci.yml) · [MIT](../../LICENSE) · [Guía agente](../../llms.txt) · [Ejecutar ejemplo](#quick-start)

## ¿Por qué dos retiradas de 80 dejan un saldo de −60?

Una cuenta empieza con 100. Un hilo comprueba el saldo, suelta el bloqueo y espera; el segundo retira 80; el primero descuenta otros 80 con su dato obsoleto ([ejemplo C++](../../examples/01-cpp-check-then-act/README.md)):

| Pregunta | Evidencia en el ejemplo |
| --- | --- |
| ¿Llegaron ambos hilos a los puntos elegidos? | `verdict` es `triggered` y `rendezvous_count` ≥ 1. |
| ¿Se rompió la regla del saldo? | Imprime `OVERDRAFT_BUG` y sale con código `42`. |

## Instalación

Requiere Linux x86_64 con permiso para trazar tus propios hijos. Binario estático `musl` de [v0.1.3](https://github.com/RunTwice/racepin/releases/tag/v0.1.3) con SHA-256:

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

O compila con Rust 1.85+ y Cargo:

```sh
cargo install --locked --git https://github.com/RunTwice/racepin --tag v0.1.3
```

**Nota de versión**: los ejemplos usan [v0.1.3](https://github.com/RunTwice/racepin/blob/v0.1.3/skills/racepin/SKILL.md); la [rama de desarrollo](../../skills/racepin/SKILL.md) añade `--receipt`, `--exit-policy` y `child_outcome` ([comparar](https://github.com/RunTwice/racepin/compare/v0.1.3...main)).

<a id="quick-start"></a>

## Inicio rápido y ejemplos

Con `racepin` en tu `PATH`, busca `OVERDRAFT_BUG balance=-60` y `EXAMPLE_01_OK`:

```sh
git clone --depth 1 --branch v0.1.3 https://github.com/RunTwice/racepin.git
cd racepin
bash examples/01-cpp-check-then-act/run.sh
```

| Tarea | Comando |
| --- | --- |
| Buscar símbolos | `racepin symbols` |
| Ampliar una ventana puntual | `racepin delay` |
| Coordinar dos hilos | `racepin barrier` · [ejemplo C++](../../examples/01-cpp-check-then-act/README.md) |
| Coordinar con otro proceso | `racepin hold` · [ejemplo worker](../../examples/02-cross-process-hold/run.sh) |
| Observar un proceso en ejecución | `racepin attach` |

## ¿Por qué `racepin` en lugar de ...?

- **Bucles de estrés**: muestrean al azar; usa `racepin` si ya conoces los dos eventos.
- **[ThreadSanitizer](https://clang.llvm.org/docs/ThreadSanitizer.html)**: detecta accesos no sincronizados, no carreras lógicas bajo bloqueos separados.
- **[rr](https://rr-project.org/)**: reproduce grabaciones; usa `racepin` para probar un orden antes de tener un fallo grabado.

## FAQ

### ¿Cómo reproducir sin recompilar ni root?
Usa `racepin barrier` en un host que permita trazar tus procesos hijos y verifica el resultado de forma independiente.

### ¿Cómo manejar códigos de salida en CI?
En **v0.1.3** revisa `verdict` y `exit_code`/`exit_signal` por separado. En **main** existen `--exit-policy tool|child|strict` y `child_outcome`.

### ¿Cómo separar JSON de stdout?
En **main** usa `--receipt <FILE>`; en **v0.1.3** el ejemplo envía el diagnóstico a stderr.

### ¿Cómo evita falsos verdes?
`not_triggered` deja el horario sin probar; `triggered` solo confirma el encuentro.

## Limitaciones

- **Solo Linux x86_64** (`ptrace`, 4 ranuras `DR0–DR3`).
- **Binarios nativos** (PIE y no-PIE, DWARF para línea, sin JIT).
- **Solo puntos elegidos**: el resto depende del planificador del SO.

## Proyectos relacionados

[RunTwice](https://github.com/RunTwice) ayuda a verificar cambios con pruebas que ejercitan el riesgo real.

- [runtwice](https://github.com/RunTwice/runtwice): comprueba si tus pruebas atrapan una regresión.
- [subsim](https://github.com/RunTwice/subsim): pruebas de simulación determinista para módulos C++17.

## Licencia

MIT · [LICENSE](../../LICENSE).
