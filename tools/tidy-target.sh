#!/bin/sh
# Keep the cargo build directory from eating the disk. Cargo never deletes
# old build outputs (every change to dependencies or features leaves a new
# copy under a new hash), so target/ only grows: past TIDY_LIMIT_GB
# (default 25) it is cleaned outright. Everything rebuilds on demand.
# Measured: a day of full builds (workspace, tests, browser) from clean is
# ~15 GB, so 25 cleans every few days of heavy work, not every session.
#   tools/tidy-target.sh            # clean if over the limit
#   TIDY_LIMIT_GB=10 tools/tidy-target.sh
set -e
cd "$(dirname "$0")/.."
limit=${TIDY_LIMIT_GB:-25}
[ -d target ] || { echo "tidy: no target/ yet"; exit 0; }
kb=$(du -sk target | cut -f1)
gb=$((kb / 1024 / 1024))
if [ "$gb" -ge "$limit" ]; then
    echo "tidy: target/ is ${gb} GB (limit ${limit} GB): cleaning"
    cargo clean
else
    echo "tidy: target/ is ${gb} GB (limit ${limit} GB): fine"
fi
