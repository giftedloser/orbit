#!/bin/bash
# Runs inside the terminal under test. inner.sh <data dir> <result file>
data=$1; out=$2
now() { /usr/bin/perl -MTime::HiRes=time -e 'printf "%.4f\n", time'; }
sleep 2
for f in plain colour unicode redraw; do
  size=$(stat -f %z "$data/$f.txt")
  t0=$(now); cat "$data/$f.txt"; t1=$(now)
  printf '\033[0m\033[2J\033[H'
  awk -v n="$f" -v s="$size" -v a="$t0" -v b="$t1" \
    'BEGIN{printf "%-8s %7.1f MB/s\n", n, s/1048576/(b-a)}' >> "$out"
done
echo done >> "$out"
# Stay open for the idle measurement.
sleep "${IDLE_SECS:-0}"
