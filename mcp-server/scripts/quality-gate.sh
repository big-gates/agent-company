#!/usr/bin/env bash

set -euo pipefail

cargo fmt --all -- --check
cargo check --workspace --all-targets --all-features
cargo clippy --workspace --all-targets --all-features -- \
  -D warnings \
  -D clippy::unwrap_used \
  -D clippy::expect_used \
  -D clippy::panic \
  -D clippy::await_holding_lock
cargo test --workspace --all-targets --all-features
