#!/bin/zsh
# A few hundred lines of service log: enough history for the scrollback map.
svc=(api worker billing gateway queue)
for i in {1..320}; do
  s=${svc[$((i % 5 + 1))]}
  case $((i % 23)) in
    0) printf '\e[90m09:%02d:%02d\e[0m %-8s \e[31merror\e[0m upstream timed out after 3000ms\n' $((i/60)) $((i%60)) $s ;;
    7) printf '\e[90m09:%02d:%02d\e[0m %-8s \e[33mwarn\e[0m  retrying 10.0.4.%d (attempt 2)\n' $((i/60)) $((i%60)) $s $((i%250)) ;;
    *) printf '\e[90m09:%02d:%02d\e[0m %-8s \e[32mok\e[0m    GET /v1/events %dms\n' $((i/60)) $((i%60)) $s $((i % 47 + 3)) ;;
  esac
done
