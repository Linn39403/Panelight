# Working on Panelight

Panelight is a Linux-first Rust desktop reader. Keep the same controls, file formats and reading behavior on Windows x64 and macOS Apple Silicon. Use shared code unless an OS requires a different implementation.

- Keep Lite independent of ONNX Runtime. Gate AI code behind the `ai` feature.
- Keep archive reads and detection off the UI thread. Bound queued work and image caches. Preserve instant panel changes.
- Check both editions with the bundled sample. Use generated fixtures for tests and screenshots. Keep personal comics, local reading history, weights and build outputs out of Git.
- Update [the journal](docs/JOURNAL.md) for user-visible changes and [the guide](docs/GUIDE.md) for new controls or build requirements.
- Never commit or push directly to `main`; always work on a feature branch and open a pull request.

Run these checks from the repository root. Use Git Bash on Windows.

```sh
cargo fmt --check
cargo test --locked --release
./scripts/fetch-model.sh
cargo test --locked --release --features ai
cargo clippy --locked --release --all-targets --all-features -- -D warnings
```

CI runs both editions on Linux and Windows. The default Mac jobs run Lite tests on Intel, cross-compile both Apple Silicon binaries and test executables, and check the packaged architecture. Select `native_mac` under Run workflow to execute both test suites on Apple Silicon when hosted runners are available.

A push of a `v*` tag publishes all six packages and SHA-256 checksums after the matrix passes. Only tag an approved release.
