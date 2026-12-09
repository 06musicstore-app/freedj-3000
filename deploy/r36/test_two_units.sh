#!/bin/sh
# Two handhelds on one network, each dialling this computer: R36SH_PORT
# reaches the one asked for, never the other.  Runs remote.sh itself (its
# folder pointed at a temp dir) as two fake units on 127.0.0.1.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
t=$(mktemp -d); pids=""
trap 'for p in $pids; do kill $p 2>/dev/null || true; done; rm -rf "$t"' EXIT
for unit in 1 2; do
  d="$t/unit$unit"; mkdir -p "$d"
  echo 127.0.0.1 > "$d/dial-hosts.txt"
  [ $unit = 2 ] && echo 4446 > "$d/dial-port"        # unit 1: the default, 4444
  sed "s|^OD=.*|OD=$d|" "$here/remote.sh" > "$d/remote.sh"
  UNIT=$unit sh "$d/remote.sh" >/dev/null 2>&1 & pids="$pids $!"
done
for round in 1 2 3; do
  for want in "4444 1" "4446 2"; do
    set -- $want
    got=$(R36SH_HOST=127.0.0.1 R36SH_PORT=$1 python3 "$here/r36sh.py" 'echo $UNIT')
    [ "$got" = "$2" ] || { echo "FAIL: R36SH_PORT=$1 reached unit '$got', wanted $2"; exit 1; }
  done
done
echo "ok: R36SH_PORT=4444 reaches unit 1 and 4446 unit 2, 3 rounds each"
