#!/bin/zsh
# A build that reports progress the way cargo does (OSC 9;4).
crates=(orbit-proto orbit-queue orbit-limits orbit-fanout orbit-ws orbit-api orbit)
n=${#crates}
i=0
for c in $crates; do
  i=$((i + 1))
  printf '\e]9;4;1;%d\a' $((i * 100 / n))
  printf '   \e[1;32mCompiling\e[0m %s v2.4.1\n' "$c"
  sleep 0.55
done
printf '\e]9;4;0;0\a'
printf '    \e[1;32mFinished\e[0m `release` profile [optimized] target(s) in 3.9s\n'
