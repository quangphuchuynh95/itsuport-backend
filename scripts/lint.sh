#!/usr/bin/env bash
# Clippy for production code and for tests, which get looser limits (rules/A01 §7).
#   scripts/lint.sh
set -euo pipefail
if [ "$#" -ne 0 ]; then echo "usage: $0" >&2; exit 2; fi
cd "$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"

./no-parallel cargo clippy --workspace --lib --bins -- -D warnings
CLIPPY_CONF_DIR=clippy/tests ./no-parallel cargo clippy --workspace --tests -- -D warnings \
  -A clippy::unnecessary_wraps -A clippy::assert_is_empty
