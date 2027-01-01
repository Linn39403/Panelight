# Working on Panelight

Panelight is a Linux-first Rust desktop reader. Keep the same controls, file formats and reading behavior on Windows x64 and macOS Apple Silicon. Use shared code unless an OS requires a different implementation.

- Keep Lite independent of ONNX Runtime. Gate AI code behind the `ai` feature.
- Keep archive reads and detection off the UI thread. Bound queued work and image caches. Preserve instant panel changes.
- Check both editions with the bundled sample. Use generated fixtures for tests and screenshots. Keep personal comics, local reading history, weights and build outputs out of Git.
- Update [the journal](docs/JOURNAL.md) for user-visible changes and [the guide](docs/GUIDE.md) for new controls or build requirements.

## Shared development workflow

- Keep `main` stable. Work on the shared `dev` branch and never commit or push directly to `main`. Avoid per-issue and temporary test branches.
- Before starting a batch, fetch both branches and check for unmerged work and an open `dev` → `main` pull request. Fast-forward `dev` to `main` when possible. Preserve other contributors’ commits and local edits. Never force-push the shared branch.
- Group closely related issues into one reviewable batch. Keep critical fixes isolated. Use focused commits and one pull request from `dev` to `main` per batch. Reuse the open draft for that batch.
- Use a draft pull request when cloud CI is needed during development. List the tests and results in the description. Add a separate closing line such as `Closes #123` for each fully resolved issue.
- Run the checks below and relevant regression tests before marking the pull request ready. Report skipped or blocked checks. CodeRabbit skips drafts and reviews the ready pull request once. Automatic incremental reviews are disabled. Address findings on `dev`, rerun affected tests and request another review manually only when needed.
- Wait for explicit maintainer approval before merging, tagging or publishing a release. Keep `dev` for the next batch and sync it with `main` after merging.

## Verification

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
