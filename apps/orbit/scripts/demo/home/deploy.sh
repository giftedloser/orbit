#!/bin/sh
s() { sleep "$1"; }
echo "→ building orbit v2.4.1"; s .35
echo "  compiled 148 crates in 12.4s"; s .25
echo "→ running tests"; s .3
for t in api::auth api::rate_limit db::migrations queue::retry ws::fanout; do
  echo "  test $t ... ok"; s .09
done
echo "  warning: unused variable retries in src/queue.rs:88"; s .3
echo "→ deploying to ${1:-staging}"; s .4
echo "  192.0.2.21   edge-1   healthy   38ms"; s .2
echo "  192.0.2.22   edge-2   healthy   41ms"; s .2
echo "  192.0.2.23   edge-3   timeout after 3000ms"; s .5
echo "  retrying edge-3 ... ok"; s .3
echo "✓ deployed 3/3 nodes in 41.2s · p95 latency 44ms · 99.98% success"
