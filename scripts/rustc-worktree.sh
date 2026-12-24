#!/usr/bin/env bash
# Cargo includes this checkout's wrapper path in its workspace artifact hash.
set -euo pipefail
exec "$@"
