#!/usr/bin/env bash
set -euo pipefail

cargo doc --locked --workspace --no-deps --all-features --jobs "${CARGO_BUILD_JOBS:-5}" --target-dir target
sphinx-build -b html -W --keep-going docs target/site
test -s target/doc/rte_core/index.html
test -s target/doc/rte_text/index.html
test -s target/doc/rte/index.html
mkdir -p target/site/rustdoc
cp -R target/doc/. target/site/rustdoc/
