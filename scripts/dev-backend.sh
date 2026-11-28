#!/bin/sh
set -eu

cd "$(dirname "$0")/.."

# Replace the shell so Watchexec handles Ctrl+C and stops Cargo.
exec watchexec --restart --watch src --watch-non-recursive . --exts rs,toml,lock \
  --shell=none -- cargo run "$@"
