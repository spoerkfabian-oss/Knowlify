# Workflows

- `ci.yml`: on every push, runs the formatter, clippy (warnings
  are errors) and all tests on Windows and Linux.
- `installer.yml`: on every push to the default branch that changes more than `.md` files, builds the Windows installer, the portable ZIP
  and the Linux packages, installs them once as a test, and publishes them as release `build-<run number>`.

This repo uses SHA-256 git ids: `actions/checkout` must be v6.0.3 or newer.
