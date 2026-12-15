#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
bin=$(realpath "${1:-target/release/luar}")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
expect() {
  local label=$1 want=$2 got
  shift 2
  got=$("$@")
  if [[ $got != "$want" ]]; then printf 'FAIL %s: got %q expected %q\n' "$label" "$got" "$want" >&2; exit 1; fi
  printf 'PASS %s\n' "$label"
}
expect_fail() {
  local label=$1 reason=$2
  shift 2
  if "$@" >"$work/reject.log" 2>&1 || ! grep -Fq "$reason" "$work/reject.log"; then cat "$work/reject.log" >&2; printf 'FAIL %s\n' "$label" >&2; exit 1; fi
  printf 'PASS %s (rejected as expected)\n' "$label"
}
expect version 'luar 0.1.0' "$bin" version
expect demo01 'Hello from LuaR!' "$bin" run examples/01_hello.luar
expect demo02 $'25\tAlex\ttrue' "$bin" run examples/02_inference.luar
expect_fail demo03 'mismatched types' "$bin" check examples/03_strict.fail.luar
expect demo04 $'100\nhello' "$bin" run examples/04_adaptive.luar
expect demo05 'Alex' "$bin" run examples/05_struct.luar
expect demo06 'Alex' "$bin" run examples/06_ownership.luar
expect_fail demo06-moved 'borrow of moved value' "$bin" check examples/06_ownership.fail.luar
expect demo07 $'Alex\tAlex\n90' "$bin" run examples/07_borrowing.luar
expect_fail demo07-conflict 'cannot borrow' "$bin" check examples/07_borrowing.fail.luar
for profile in debug release; do
  "$bin" build "--$profile" -o "$work/$profile" examples/08_optimize.luar
  expect "demo08-$profile" '671627' "$work/$profile"
  "$bin" build "--$profile" --emit=llvm-ir -o "$work/$profile.ll" examples/08_optimize.luar
  grep -q '^target triple =' "$work/$profile.ll"
  grep -q '^define ' "$work/$profile.ll"
done
! cmp -s "$work/debug.ll" "$work/release.ll"
grep -q '!DICompileUnit' "$work/debug.ll"
"$bin" build --emit=obj -o "$work/program.o" examples/08_optimize.luar
readelf -h "$work/program.o" | grep -q 'REL (Relocatable file)'
host=$(rustc -vV | sed -n 's/^host: //p')
"$bin" build --target "$host" -o "$work/host" examples/01_hello.luar
expect explicit-target 'Hello from LuaR!' "$work/host"
"$bin" build --release --native-cpu -o "$work/cpu" examples/01_hello.luar
expect native-cpu 'Hello from LuaR!' "$work/cpu"
"$bin" build --emit=rust -o "$work/generated.rs" examples/01_hello.luar
grep -q 'fn main()' "$work/generated.rs"
"$bin" check examples/05_struct.luar
"$bin" test
"$bin" test examples
printf 'if true then\nprint("yes")\nend\n' > "$work/fmt.luar"
expect_fail format-check 'needs formatting' "$bin" fmt --check "$work/fmt.luar"
"$bin" lint "$work/fmt.luar" 2>"$work/lint"
grep -q 'warning: run' "$work/lint"
"$bin" fmt "$work/fmt.luar"
"$bin" fmt --check "$work/fmt.luar"
grep -q '^    print' "$work/fmt.luar"
"$bin" doc examples/05_struct.luar > "$work/api.md"
grep -q 'struct Player' "$work/api.md"
mkdir "$work/project"
(cd "$work/project"; "$bin" build "$root/examples/01_hello.luar"; test -x .luar-build/debug/01_hello; "$bin" clean; test ! -d .luar-build; mkdir .luar-build; if "$bin" clean; then exit 1; fi; test -d .luar-build)
printf 'import "b"\n' > "$work/a.luar"
printf 'import "a"\n' > "$work/b.luar"
expect_fail module-cycle 'circular import' "$bin" check "$work/a.luar"
printf 'local x: i8 = 127\nx = x + 1\nprint(x)\n' > "$work/overflow.luar"
printf 'local x = [1]\nlocal i = 2\nprint(x[i])\n' > "$work/index.luar"
for profile in debug release; do
  expect_fail "checked-overflow-$profile" 'overflow' "$bin" run "--$profile" "$work/overflow.luar"
  expect_fail "checked-index-$profile" 'index out of bounds' "$bin" run "--$profile" "$work/index.luar"
done
expect qualified-module 'modules ok' "$bin" run tests/fixtures/modules/entry.luar
printf 'import "status"\nlocal n = status.unknown()\n' > "$work/unknown.luar"
cp tests/fixtures/modules/status.luar "$work/status.luar"
expect_fail missing-module-member 'error[E0425]' "$bin" check "$work/unknown.luar"
grep -Fq ":2:18: error[E0425]" "$work/reject.log"
printf 'local f = fn ()\n    import "status"\nend\n' > "$work/nested-import.luar"
expect_fail nested-import 'imports must be at module scope' "$bin" check "$work/nested-import.luar"
printf 'local a = ;\nlocal b : = 2\nlocal c = 3\n' > "$work/recovery.luar"
expect_fail multi-error 'expected expression' "$bin" check "$work/recovery.luar"
grep -Fq 'expected identifier' "$work/reject.log"
[[ $(grep -c 'error\[frontend\]' "$work/reject.log") -eq 2 ]]
printf 'PASS parser recovery reports two errors\n'
printf 'unsafe do end\n' > "$work/unsafe.luar"
expect_fail unsafe-disabled 'error[frontend]' "$bin" check "$work/unsafe.luar"
python3 - "$work/deep.luar" <<'PYTHON'
from pathlib import Path
import sys
Path(sys.argv[1]).write_text('local x = ' + '(' * 5000 + '1' + ')' * 5000)
PYTHON
expect_fail deep-syntax 'syntax nesting limit exceeded' "$bin" check "$work/deep.luar"
python3 tools/test_lsp.py "$bin" "$work"
printf 'All end-to-end checks passed.\n'
