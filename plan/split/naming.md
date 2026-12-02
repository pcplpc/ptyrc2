# Split: naming

The rule [decided]: what confetti owns is named confetti; what a plain
ptyrc session has keeps its name. Nothing is released: no alias, no
compatibility reading of an old name.

## Keeps its name

- `ptyrc`, `ptyrc-python`; the crates `ptyrc-vt`, `ptyrc-core`,
  `ptyrc-proto`, `ptyrc-server`, `ptyrc-cli`, `ptyrc-tui-*`,
  `ptyrc-draw-shapes`, `ptyrc-draw-bigtext`; the package `ptyrc`.
- The wire: methods, events, error codes, `PROTOCOL`.
- `PTYRC_SESSION`, `PTYRC_SOCKET`, `PTYRC_APP`, `PTYRC_CLOCK_RATE`.
- `$XDG_RUNTIME_DIR/ptyrc/<session>.sock`: a confetti session is found
  by `ptyrc ls`.
- The tmux option `@ptyrc`.
- The app `confetti`, the identity prefix `native/`.

## Renamed

| today | becomes |
|---|---|
| `ptyrc-rules`, `ptyrc-store`, `ptyrc-probe`, `ptyrc-box` | `confetti-rules`, `confetti-store`, `confetti-probe`, `confetti-box` |
| (new, from `ptyrc-server`) | `confetti-driver` |
| (new, from `ptyrc-cli`) | `confetti-cli`, bin `confetti` |
| `ptyrc-draw-{sand,rain,snow,borders}` | `confetti-draw-{sand,rain,snow,borders}` |
| bin `ptyrc-box` | `confetti-box` |
| `sdk/rust/ptyrc-app` | `sdk/rust/confetti-app` |
| `ptyrc-app.toml` | `confetti-app.toml` |
| the import module `ptyrc` of a guest (`abi.rs`, `MODULE`) | `confetti`; ABI stays 1 |
| the script modules `ptyrc`, `ptyrc/deck`; `ptyrc.d.ts` | `confetti`, `confetti/deck`; `confetti.d.ts` |
| origin `ptyrc/<name>` | `confetti/<name>` |
| `plugins/store-apps/` | `apps/` |
| `PTYRC_TOKEN` | `CONFETTI_TOKEN` |
| `PTYRC_BOX`, `PTYRC_JS`, `PTYRC_STORE_APPS`, `PTYRC_HTTP`, `PTYRC_REQUIRE_*`, `PTYRC_TEST_*` of the store | `CONFETTI_*` |
| `<data>/ptyrc/apps/` | `<data>/confetti/apps/` |
| `<state>/ptyrc/storage/` | `<state>/confetti/storage/` |
| `permissions.toml` and the store's files under a `ptyrc` directory | the same under `confetti` |
| `ptyrc store`, `ptyrc dev`, `ptyrc app`, the menu of `ptyrc manage` | `confetti store`, `dev`, `app`, `manage` |
| `ptyrc-registry.service`, `ptyrc-builder.service`, `PTYRC_REGISTRY_*` | `confetti-registry.service`, `confetti-builder.service`, `CONFETTI_REGISTRY_*` |

## Dropped

`ptyrc-apps`, `ptyrc-app` (the Python twins and their program).

## Notes

- The shipped demo is then `confetti/confetti`, started by `confetti
  app confetti` [decided].
- The store's address stays `store.ptyrc.top` [decided, for the time
  being].
- The registry holds archives named by the old manifest. The deployed
  data is rebuilt or migrated at phase 5: an owner's step
  (`DEPLOY.md`), written out with its checks.
- `Cargo.toml` names `gitlab.com/plcp/ptyrc` as the repository: set to
  `github.com/pcplpc/ptyrc2` and `.../confetti`.
- A user's installed apps, answers and storage under the old
  directories are not carried over: a prototype. Said in the README.
