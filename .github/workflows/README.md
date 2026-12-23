# Workflows

- `ci.yml`: on every push, runs the formatter, clippy (warnings
  are errors) and all tests on Windows and Linux.

This repo uses SHA-256 git ids: `actions/checkout` must be v6.0.3 or newer.
