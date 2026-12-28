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
  <a href="../de/README.md">Deutsch</a> ·
  <strong>Português (Brasil)</strong>
</p>

# racepin — Reproduza corridas no Linux sem recompilar

`racepin` testa um intercalamento suspeito de threads em um binário Linux x86_64 existente: escolha o ponto de encontro, quem retoma primeiro e confira o resultado.

[Início rápido](https://runtwice.github.io/racepin/pt-BR/) · [v0.1.3](https://github.com/RunTwice/racepin/releases/tag/v0.1.3) · [CI](https://github.com/RunTwice/racepin/actions/workflows/ci.yml) · [MIT](../../LICENSE) · [Guia agente](../../llms.txt) · [Rodar exemplo](#quick-start)

## Por que dois saques de 80 deixam saldo de −60?

A conta começa com 100. Uma thread checa o saldo, solta o lock e aguarda; outra saca 80; a primeira desconta mais 80 com o valor antigo ([exemplo C++](../../examples/01-cpp-check-then-act/README.md)):

| Pergunta | Evidência no exemplo |
| --- | --- |
| As duas threads chegaram aos pontos escolhidos? | `verdict` é `triggered` e `rendezvous_count` ≥ 1. |
| A regra de saldo foi violada? | Imprime `OVERDRAFT_BUG` e sai com código `42`. |

## Instalação

Linux x86_64 com permissão para rastrear seus próprios processos filhos. Binário estático `musl` [v0.1.3](https://github.com/RunTwice/racepin/releases/tag/v0.1.3):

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

Ou compile com Rust 1.85+ e Cargo:

```sh
cargo install --locked --git https://github.com/RunTwice/racepin --tag v0.1.3
```

**Versão**: exemplos em [v0.1.3](https://github.com/RunTwice/racepin/blob/v0.1.3/skills/racepin/SKILL.md); [main](../../skills/racepin/SKILL.md) adiciona `--receipt`, `--exit-policy` e `child_outcome` ([comparar](https://github.com/RunTwice/racepin/compare/v0.1.3...main)).

<a id="quick-start"></a>

## Início rápido e exemplos

Com `racepin` no `PATH`, procure por `OVERDRAFT_BUG balance=-60` e `EXAMPLE_01_OK`:

```sh
git clone --depth 1 --branch v0.1.3 https://github.com/RunTwice/racepin.git
cd racepin
bash examples/01-cpp-check-then-act/run.sh
```

| Tarefa | Comando |
| --- | --- |
| Buscar símbolos | `racepin symbols` |
| Ampliar janela pontual | `racepin delay` |
| Coordenar duas threads | `racepin barrier` · [exemplo C++](../../examples/01-cpp-check-then-act/README.md) |
| Coordenar com outro processo | `racepin hold` · [exemplo worker](../../examples/02-cross-process-hold/run.sh) |
| Observar processo em execução | `racepin attach` |

## Por que `racepin`?

- **Loops de estresse**: amostram ao acaso; `racepin` coordena diretamente dois eventos.
- **[ThreadSanitizer](https://clang.llvm.org/docs/ThreadSanitizer.html)**: encontra acessos sem sincronização, não corridas lógicas com locks separados.
- **[rr](https://rr-project.org/)**: reproduz gravações; `racepin` testa uma hipótese antes de haver gravação.

## FAQ

### Reproduzir sem recompilar nem root?
Use `racepin barrier` no modo spawn e valide o invariante separadamente.

### Códigos de saída no CI?
Na **v0.1.3** verifique `verdict` e `exit_code`/`exit_signal` separados. Na **main** existem `--exit-policy tool|child|strict` e `child_outcome`.

### Separar JSON do stdout?
Na **main** use `--receipt <FILE>`; o exemplo **v0.1.3** escreve diagnósticos em stderr.

### Evitar falsos verdes?
`not_triggered` significa não testado; `triggered` confirma apenas o encontro.

## Limitações

- **Apenas Linux x86_64** (`ptrace`, até 4 slots `DR0–DR3`).
- **Binários nativos** (PIE e não-PIE, DWARF para linhas, sem JIT).
- **Apenas pontos escolhidos**: o resto depende do escalonador do SO.

## Projetos relacionados

[RunTwice](https://github.com/RunTwice) ajuda a verificar mudanças com testes reais.

- [runtwice](https://github.com/RunTwice/runtwice): verifica se seus testes capturam uma regressão.
- [subsim](https://github.com/RunTwice/subsim): simulação determinística para módulos C++17.

## Licença

MIT · [LICENSE](../../LICENSE).
