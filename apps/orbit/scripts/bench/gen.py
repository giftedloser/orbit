#!/usr/bin/env python3
"""Workload files for bench.sh: gen.py <dir> [megabytes]"""
import random, sys, os
out, mb = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 64
os.makedirs(out, exist_ok=True)
r = random.Random(7)
n = mb * 1 << 20
words = ("connected refused established error warning timeout request handler "
         "worker cache session token route upstream latency 10.0.0.1 "
         "192.168.1.20:443 12ms 98% 2026-11-06T09:41:22Z failed ok").split()

def fill(name, line):
    with open(os.path.join(out, name), "wb") as f:
        size = 0
        while size < n:
            b = line().encode()
            f.write(b)
            size += len(b)

# Logs: plain words, many of which smart highlighting recognises.
fill("plain.txt", lambda: " ".join(r.choices(words, k=r.randint(4, 14))) + "\n")
# Compiler-ish: a colour change every few words.
fill("colour.txt", lambda: "".join(
    f"\x1b[38;5;{r.randint(1, 231)}m{w}\x1b[0m " for w in r.choices(words, k=10)) + "\n")
# Wide and combining text.
cjk = "终端渲染速度测试日本語한국어テスト"
fill("unicode.txt", lambda: "".join(r.choices(cjk, k=30)) + " ✓ café ▸ │ ░▒▓ 🦀\n")
# A full-screen program repainting every cell (top, vim, a TUI).
def screen():
    s = ["\x1b[H"]
    for y in range(40):
        s.append(f"\x1b[{y + 1};1H\x1b[48;5;{y + 16}m")
        s.append("".join(r.choices("abcdefghij │─", k=120)))
    return "".join(s)
fill("redraw.txt", screen)
