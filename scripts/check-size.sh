#!/usr/bin/env bash
# File size limits (rules/A00 §4): rows per file and characters per line. Also fails on an inline
# `#[cfg(test)] mod <name> {` in a production file: unit tests live in their own files (rules/A01 §6).
#   scripts/check-size.sh            check every .rs file
#   scripts/check-size.sh --baseline print the current over-limit files (for scripts/size-baseline.txt)
set -euo pipefail
cd "$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"

MAX_ROWS=300
MAX_TEST_ROWS=500
MAX_WIDTH=120
BASELINE=scripts/size-baseline.txt

is_test() { [[ "$1" == tests/* || "$1" == */tests/* || "$1" == */tests.rs || "$1" == *_tests.rs || "$1" == */test_builders.rs ]]; }

# path rows long_lines, for files over a limit
measure() {
  git ls-files '*.rs' | while read -r file; do
    local limit=$MAX_ROWS rows long
    is_test "$file" && limit=$MAX_TEST_ROWS
    rows=$(wc -l < "$file" | tr -d ' ')
    long=$(awk -v w="$MAX_WIDTH" 'length($0) > w' "$file" | wc -l | tr -d ' ')
    if (( rows > limit || long > 0 )); then echo "$file $rows $long"; fi
  done
}

if [ "${1:-}" = "--baseline" ]; then measure; exit 0; fi
if [ "$#" -ne 0 ]; then echo "usage: $0 [--baseline]" >&2; exit 2; fi

failed=0
while read -r file rows long; do
  read -r base_rows base_long < <(awk -v f="$file" '$1 == f { print $2, $3; found = 1 } END { if (!found) print 0, 0 }' "$BASELINE")
  limit=$MAX_ROWS
  is_test "$file" && limit=$MAX_TEST_ROWS
  if (( rows > limit && rows > base_rows )); then
    echo "$file: $rows rows (limit $limit, baseline $base_rows); split it" >&2
    failed=1
  fi
  if (( long > base_long )); then
    echo "$file: $long lines over $MAX_WIDTH characters (baseline $base_long)" >&2
    failed=1
  fi
done < <(measure)

# path:line of inline test modules in production files
inline_tests() {
  git ls-files 'src/*.rs' 'crates/*.rs' | while read -r file; do
    is_test "$file" && continue
    awk -v f="$file" '
      /^[[:space:]]*(pub(\([a-z]+\))? )?mod [A-Za-z0-9_]+[[:space:]]*\{/ && prev ~ /#\[cfg\(test\)\]/ { print f ":" FNR }
      NF { prev = $0 }' "$file"
  done
}

while read -r location; do
  echo "$location: inline test module; move it to tests.rs (rules/A01 §6)" >&2
  failed=1
done < <(inline_tests)
exit "$failed"
