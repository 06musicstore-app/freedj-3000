#!/bin/sh
# Keep the cargo build directory from eating the disk. Cargo never deletes
# old build outputs (every change to dependencies or features leaves a new
# copy under a new hash), so target/ only grows: past TIDY_LIMIT_GB
# (default 20) it is cleaned outright. Everything rebuilds on demand.
#   tools/tidy-target.sh            # clean if over the limit
#   TIDY_LIMIT_GB=10 tools/tidy-target.sh
set -e
cd "$(dirname "$0")/.."
limit=${TIDY_LIMIT_GB:-20}
[ -d target ] || { echo "tidy: no target/ yet"; exit 0; }
kb=$(du -sk target | cut -f1)
gb=$((kb / 1024 / 1024))
if [ "$gb" -ge "$limit" ]; then
    echo "tidy: target/ is ${gb} GB (limit ${limit} GB): cleaning"
    cargo clean
else
    echo "tidy: target/ is ${gb} GB (limit ${limit} GB): fine"
fi
