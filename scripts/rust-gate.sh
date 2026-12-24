#!/usr/bin/env bash
# Rust validation (rules/A01 §5).
set -euo pipefail

if [ "$#" -ne 0 ]; then
  echo "usage: $0" >&2
  exit 2
fi

cd "$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"

# Normalize GNU time's KiB and macOS time's bytes to MiB.
time_flags=(-l -p)
rss_per_mib=1048576
if [ "$(uname -s)" = Linux ]; then
  time_flags=(-f 'real %e\nuser %U\nsys %S\n%M maximum resident set size')
  rss_per_mib=1024
fi

metrics=$(mktemp)
step_rows=()
row_format='%-22s %10s %9s %15s %6s\n'

print_summary() {
  rm -f "$metrics"
  printf '\nGate step summary\n'
  printf "$row_format" Step 'Wall (s)' 'CPU (%)' 'Peak RSS (MiB)' Exit
  printf '%s\n' "${step_rows[@]}"
}
trap print_summary EXIT

step() {
  local label=$1 status=0 row
  shift
  printf '\n==> %s\n' "$label"
  LC_ALL=C /usr/bin/time "${time_flags[@]}" -o "$metrics" "$@" || status=$?
  row=$(LC_ALL=C awk -v step="$label" -v status="$status" -v unit="$rss_per_mib" -v format="$row_format" '
    $1 == "real" { wall = $2 }
    $1 == "user" { user_cpu = $2 }
    $1 == "sys" { system_cpu = $2 }
    /maximum resident set size/ { rss = $1 }
    END {
      elapsed = wall == "" ? "n/a" : wall
      cpu = wall > 0 && user_cpu != "" && system_cpu != "" ? sprintf("%.0f", 100 * (user_cpu + system_cpu) / wall) : "n/a"
      peak = rss == "" ? "n/a" : sprintf("%.1f", rss / unit)
      printf format, step, elapsed, cpu, peak, status
    }
  ' "$metrics")
  step_rows+=("$row")
  return "$status"
}

# Compare against the working tree (rules/B01 §7).
typescript_is_current() {
  exported=$(mktemp -d)
  trap 'rm -rf "$exported"' EXIT
  ./no-parallel cargo run --quiet -- export-ts --output "$exported"
  if ! diff -ru typescript "$exported"; then
    echo 'typescript/ is out of date. Run ./no-parallel cargo run -- export-ts' >&2
    return 1
  fi
}
export -f typescript_is_current

step 'Formatting' ./no-parallel cargo fmt --all --check
step 'Code size' scripts/check-size.sh
step 'Clippy' scripts/lint.sh
step 'Tests' ./no-parallel cargo nextest run --workspace --profile all
step 'Doctests' ./no-parallel cargo test --workspace --doc
step 'TypeScript types' bash -euo pipefail -c typescript_is_current
step 'Dependencies' ./no-parallel cargo deny check

printf '\nGate passed.\n'
