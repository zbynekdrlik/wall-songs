#!/usr/bin/env bash
# For CI. `crashed.sh watch` before the tests: a program that ends with a memory fault leaves its
# memory in a file. `crashed.sh tell` after a failed job: where each of them was in all its threads.
# The software graphics card is C, so a fault in it says nothing by itself.
set -euo pipefail
cores=/tmp/cores
case "${1:-}" in
  watch)
    mkdir -p "$cores"
    sudo sysctl -w kernel.core_pattern="$cores/%p.%E"
    ;;
  tell)
    shopt -s nullglob
    files=("$cores"/*)
    echo "${#files[@]} programs crashed"
    [ "${#files[@]}" -gt 0 ] || exit 0
    sudo apt-get install -qy gdb > /dev/null
    export DEBUGINFOD_URLS=https://debuginfod.ubuntu.com
    for core in "${files[@]}"; do
      # The kernel writes the path of the program with ! instead of /.
      program=$(basename "$core")
      program=${program#*.}
      program=${program//!//}
      echo "::group::$program"
      gdb -batch -iex "set debuginfod enabled on" -ex "info registers rip rdi rsi rdx rax" \
        -ex "x/3i \$pc" -ex "bt 40" -ex "thread apply all bt 25" "$program" -c "$core" 2>&1 \
        | grep -v "^\[New LWP\|^Downloading\|^warning: "
      echo "::endgroup::"
    done
    ;;
  *)
    echo "crashed.sh watch | tell" >&2
    exit 2
    ;;
esac
