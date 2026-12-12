# Releasing LeanHop

## Verify the candidate

Run [the test suite](../tests/README.md) with an isolated PostgreSQL instance. Rebuild the offline demo after changes with `leanhop demo -o /tmp/new-demo.html` and compare it with the committed example. Check that the generated content is synthetic. Review the browser output at both phone and desktop sizes and update the preview image.

Run `cargo build --release --locked` and use the binary from outside the checkout. Check a fresh Cargo consumer against the exact release commit. Publish only after the [release checks](../.github/workflows/checks.yml) pass on the same commit.

## Distribute

Tag the tested commit with a new version. Build archives containing the executable and Apache license. Upload the release notes, archives and SHA-256 manifest to GitHub. Verify the public downloads. Update the maintainer's tap to the version and matching checksums, then run the formula test. Never move an existing published tag. Use a patch release for corrections.

## Compatibility

This release is a local pilot. It uses event schema 0.1. Back up personal databases and keep the encryption key separately before changing versions. Run `leanhop init` after updating. A single local database should have one owning user. Team sharing is limited to the explicit loopback pilot.
