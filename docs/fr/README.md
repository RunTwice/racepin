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
  <strong>Français</strong> ·
  <a href="../de/README.md">Deutsch</a> ·
  <a href="../pt-BR/README.md">Português (Brasil)</a>
</p>

# racepin — Reproduire une condition de course Linux sans recompiler

`racepin` teste un entrelacement de threads suspecté dans un binaire Linux x86_64 existant : choisissez le rendez-vous, l'ordre de reprise, puis vérifiez le résultat.

[Démarrage rapide](https://runtwice.github.io/racepin/fr/) · [v0.1.3](https://github.com/RunTwice/racepin/releases/tag/v0.1.3) · [CI](https://github.com/RunTwice/racepin/actions/workflows/ci.yml) · [MIT](../../LICENSE) · [Guide agent](../../llms.txt) · [Lancer l'exemple](#quick-start)

## Pourquoi deux retraits de 80 laissent-ils un solde de −60 ?

Le compte démarre à 100. Un thread vérifie le solde, relâche le verrou et attend ; un second retire 80 ; le premier déduit encore 80 sur sa donnée obsolète ([exemple C++](../../examples/01-cpp-check-then-act/README.md)) :

| Question | Preuve dans l'exemple |
| --- | --- |
| Les deux threads ont-ils atteint les points choisis ? | `verdict` vaut `triggered` et `rendezvous_count` ≥ 1. |
| La règle de solde a-t-elle été violée ? | `OVERDRAFT_BUG` et code de sortie `42`. |

## Installation

Linux x86_64 avec permission de tracer vos propres processus enfants. Binaire statique `musl` [v0.1.3](https://github.com/RunTwice/racepin/releases/tag/v0.1.3) :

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

Ou avec Rust 1.85+ et Cargo :

```sh
cargo install --locked --git https://github.com/RunTwice/racepin --tag v0.1.3
```

**Version** : exemples sur [v0.1.3](https://github.com/RunTwice/racepin/blob/v0.1.3/skills/racepin/SKILL.md) ; [main](../../skills/racepin/SKILL.md) ajoute `--receipt`, `--exit-policy` et `child_outcome` ([comparer](https://github.com/RunTwice/racepin/compare/v0.1.3...main)).

<a id="quick-start"></a>

## Démarrage rapide et exemples

Avec `racepin` dans votre `PATH`, vérifiez `OVERDRAFT_BUG balance=-60` et `EXAMPLE_01_OK` :

```sh
git clone --depth 1 --branch v0.1.3 https://github.com/RunTwice/racepin.git
cd racepin
bash examples/01-cpp-check-then-act/run.sh
```

| Tâche | Commande |
| --- | --- |
| Trouver un symbole | `racepin symbols` |
| Élargir une fenêtre | `racepin delay` |
| Coordonner deux threads | `racepin barrier` · [exemple C++](../../examples/01-cpp-check-then-act/README.md) |
| Coordonner un autre processus | `racepin hold` · [exemple worker](../../examples/02-cross-process-hold/run.sh) |
| Observer un processus actif | `racepin attach` |

## Pourquoi `racepin` ?

- **Boucles de stress** : échantillonnage aléatoire ; `racepin` cible directement deux événements nommés.
- **[ThreadSanitizer](https://clang.llvm.org/docs/ThreadSanitizer.html)** : trouve les accès non protégés, pas une course logique avec verrous séparés.
- **[rr](https://rr-project.org/)** : rejoue un enregistrement ; `racepin` teste une hypothèse avant d'en avoir un.

## FAQ

### Reproduire sans recompiler ni root ?
Utilisez `racepin barrier` en mode spawn et vérifiez l'invariant indépendamment.

### Codes de sortie en CI ?
En **v0.1.3**, inspectez `verdict` et `exit_code`/`exit_signal` séparément. Sur **main**, utilisez `--exit-policy tool|child|strict` et `child_outcome`.

### Séparer le JSON de stdout ?
Utilisez `--receipt <FILE>` sur **main** ; l'exemple **v0.1.3** écrit sur stderr.

### Éviter les faux verts ?
`not_triggered` signifie non testé ; `triggered` confirme seulement le rendez-vous.

## Limites

- **Linux x86_64 uniquement** (`ptrace`, 4 slots `DR0–DR3`).
- **Binaires natifs** (PIE / non-PIE, DWARF requis pour les lignes, hors JIT).
- **Points choisis uniquement** : le reste dépend de l'ordonnanceur OS.

## Projets liés

[RunTwice](https://github.com/RunTwice) aide à vérifier les changements critiques.

- [runtwice](https://github.com/RunTwice/runtwice) : vérifie si vos tests attrapent une régression.
- [subsim](https://github.com/RunTwice/subsim) : simulation déterministe pour modules C++17.

## Licence

MIT · [LICENSE](../../LICENSE).
