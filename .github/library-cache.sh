#!/usr/bin/env bash
# Names the cache of compiled libraries, and sets how checks compile. The checks and the workflow that fills the cache
# both run this first, because compiled libraries are only used again when everything here is the same.
#
# Usage: library-cache.sh (in GitHub Actions)
set -euo pipefail
{
  echo "CARGO_INCREMENTAL=0"
  echo "CARGO_PROFILE_DEV_DEBUG=0" # quicker to compile, and a failed test still says its line
} >>"$GITHUB_ENV"

rust=$(rustc -Vv | tr -d '\r' | sha256sum | cut -c1-16)
# Our own crates have no source in Cargo.lock. They are left out, because their version changes all the time.
libraries=$(tr -d '\r' <Cargo.lock | awk 'BEGIN { RS = "" } /\nsource = / { print $0 "\n" }')
[ -n "$libraries" ]
settings=$(cat Cargo.toml */Cargo.toml tools/*/Cargo.toml .cargo/config.toml .github/library-cache.sh | tr -d '\r' | grep -v '^version = ')
{
  echo "group=libraries-$RUNNER_OS-$rust-"
  echo "key=libraries-$RUNNER_OS-$rust-$(printf '%s\n' "$libraries" "$settings" | sha256sum | cut -c1-32)"
} >>"$GITHUB_OUTPUT"
