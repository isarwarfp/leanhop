# Releasing LeanHop

## Verify the candidate

Run [the test suite](../tests/README.md) with an isolated PostgreSQL instance. Rebuild the offline demo after changes with `leanhop demo -o /tmp/new-demo.html` and compare it with the committed example. Check that the generated content is synthetic. Review the browser output at both phone and desktop sizes and update the preview image.

Run `cargo build --release --locked` and use the binary from outside the checkout. Check a fresh Cargo consumer against the exact release commit. Publish only after the [release checks](../.github/workflows/checks.yml) pass on the same commit.

## Distribute

Create a short-lived branch, open a pull request and merge it after the checks pass. Both Rust configurations, a disposable PostgreSQL instance and the browser suite run on pull requests and main. Only a main build can supply the release artifact.

Push a lightweight version tag such as `v0.1.0` on the exact tested main commit. The [release workflow](../.github/workflows/release.yml) checks the version in the manifest and looks up a successful main workflow for that commit. It packages that Linux archive and the offline demo into a draft. If the artifact expired, rebuild the commit on main before tagging. The draft step never executes the downloaded binary.

Before publishing, build the Apple Silicon archive on a trusted macOS machine from the same commit using `cargo build --release --locked`. Compare its demo against the committed copy and include the executable and license. Add that archive to the draft, refresh SHA256SUMS to include every distributed file and prepare release notes. Verify downloads and the Rust consumer before publishing. Update the maintainer's tap to the version and matching checksums, then run the formula test. Never move an existing published tag. Use a patch release for corrections.

## Compatibility

This release is a local pilot. It uses event schema 0.1. Back up personal databases and keep the encryption key separately before changing versions. Run `leanhop init` after updating. A single local database should have one owning user. Team sharing is limited to the explicit loopback pilot.
