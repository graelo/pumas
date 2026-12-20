#!/bin/bash

set -e

CRATE=pumas
MSRV=1.95

get_rust_version() {
  local array=($(rustc --version));
  echo "${array[1]}";
  return 0;
}
RUST_VERSION=$(get_rust_version)

check_version() {
  IFS=. read -ra rust <<< "$RUST_VERSION"
  IFS=. read -ra want <<< "$1"
  [[ "${rust[0]}" -gt "${want[0]}" ||
   ( "${rust[0]}" -eq "${want[0]}" &&
     "${rust[1]}" -ge "${want[1]}" )
  ]]
}

echo "Testing $CRATE on rustc $RUST_VERSION"
if ! check_version $MSRV ; then
  echo "The minimum for $CRATE is rustc $MSRV"
  exit 1
fi

# List crate-specific features here (none for pumas today).
FEATURES=()
echo "Testing supported features: ${FEATURES[*]}"

NEXTEST_PROFILE=""
if [ -n "$CI" ]; then
  NEXTEST_PROFILE="--profile ci"
fi

set -x

# Test all workspace members with each feature configuration.
cargo build --locked --workspace
cargo nextest run --locked --workspace $NEXTEST_PROFILE

cargo build --locked --workspace --no-default-features
cargo nextest run --locked --workspace $NEXTEST_PROFILE --no-default-features

for feature in "${FEATURES[@]}"; do
  cargo build --locked --workspace --no-default-features --features="$feature"
  cargo nextest run --locked --workspace $NEXTEST_PROFILE --no-default-features --features="$feature"
done

cargo build --locked --workspace --features="${FEATURES[*]}"
cargo nextest run --locked --workspace $NEXTEST_PROFILE --features="${FEATURES[*]}"

# CLI smoke tests (release binaries, target-aware path)
cargo build --locked --workspace --release

BIN_DIR="target/${CARGO_BUILD_TARGET:+${CARGO_BUILD_TARGET}/}release"
for binary in pumas pumas-collector pumas-prometheus pumas-web; do
  case "${OSTYPE:-}" in
    msys*|cygwin*) binary="${binary}.exe" ;;
  esac
  "${BIN_DIR}/${binary}" --help
done

# doc tests (not supported by nextest)
cargo test --locked --workspace --doc
