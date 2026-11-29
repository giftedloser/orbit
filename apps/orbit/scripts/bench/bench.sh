#!/bin/bash
# Black-box numbers from a release binary, with its shell swapped for a
# workload script, so nothing here runs through a test hook.
#   scripts/bench/bench.sh <orbit binary> [work dir]
# Prints throughput per workload, then idle CPU and memory.
set -eu
bin=$1
here=$(cd "$(dirname "$0")" && pwd)
work=${2:-$(mktemp -d)}
data=$work/data
[ -f "$data/plain.txt" ] || python3 "$here/gen.py" "$data" 64
cat "$data"/*.txt > /dev/null  # the page cache, not the disk, is under test
cfg=$work/cfg; rm -rf "$cfg"; mkdir -p "$cfg"
result=$work/result.txt; : > "$result"
idle=${IDLE_SECS:-20}
cat > "$cfg/settings.toml" <<T
[shell]
program = "/bin/bash"
args = ["$here/inner.sh", "$data", "$result"]
[terminal]
shell_integration = false
restore_session = false
T
ORBIT_FLOAT=1 ORBIT_CONFIG_DIR=$cfg ORBIT_WINDOW_SIZE=${WINDOW:-1280x800} IDLE_SECS=$((idle + 4)) "$bin" &
pid=$!
trap 'kill $pid 2>/dev/null || true' EXIT
# PROFILE=<file>: sample the app (macOS) through the first workloads.
if [ -n "${PROFILE:-}" ]; then
  sleep 2.5
  sample "$pid" "${PROFILE_SECS:-4}" 1 -file "$PROFILE" > /dev/null 2>&1 &
fi
until grep -q '^done' "$result" 2>/dev/null; do sleep 0.5; kill -0 $pid; done
grep -v '^done' "$result"
cpu() { ps -o time= -p "$pid" | awk -F'[:.]' '{print ($1*60+$2)+$3/100}'; }
sleep 2
a=$(cpu); sleep "$idle"; b=$(cpu)
awk -v a="$a" -v b="$b" -v t="$idle" 'BEGIN{printf "idle cpu %.2f%%\n", (b-a)/t*100}'
ps -o rss= -p "$pid" | awk '{printf "rss %.0f MB\n", $1/1024}'
footprint "$pid" 2>/dev/null | awk '/phys_footprint:/{print "footprint", $2, $3}' || true
