# Development

Use stable Rust and Rustlings 6.5.0. The checked-in interface allows a Cargo-only install. When changing files under ui, rebuild with Node and commit the matching dist files. The editor uses CodeMirror and the terminal uses xterm.js.

```sh
npm ci
npm run build
cargo build --locked --release
cargo test --locked --release
cargo clippy --locked --release --all-targets -- -D warnings
python3 tests/course.py
node tests/workflow.mjs
```

Use python on Windows. The browser test needs Chrome. Tests create disposable courses in the system temp directory. Never run tests against a learner’s exercises.

Rust owns course discovery, file checks, the terminal, local HTTP server and desktop windows. The GUI launches the installed Rustlings with its manual run flag. A save sends R. If the compiler is busy, the latest save is checked when the prompt returns. The GUI uses Rustlings’ interactive list to change exercises. Only Rustlings writes progress. Retest the prompt handling when upgrading Rustlings.

The macOS bundle can be built with the packaging script after npm ci. It uses the first available Developer ID Application identity or an ad hoc signature for local development.

```sh
./package-mac.sh
```

Cargo users update by rerunning cargo install with --force. There is no public automatic update feed. Local Mac bundles check for a newer copy with the same Developer ID. Windows and Linux builds can check a local Updates folder for an executable, a version file and an Ed25519 signature. Only a matching version, platform and binary signed for that build can be offered. Installation always needs an explicit click.
