# Soundtrack for Orbit-demo.mp4: an original lo-fi loop plus keystroke and
# UI-click foley, timed from the demo script and anchored to marks.txt.
# Run in the work folder (reads marks.txt, writes soundtrack.wav); needs
# numpy and scipy. make-video.sh sets that up.
import numpy as np
from scipy.signal import butter, sosfilt, fftconvolve
import os
import wave

SR = 44100
rng = np.random.default_rng(7)

# ---------------------------------------------------------------- timing ---
HERE = os.path.dirname(os.path.abspath(__file__))
steps = [
    l.rstrip("\n").replace("\\n", "\n")
    for l in open(os.path.join(HERE, "steps.txt"))
    if l.strip() and not l.startswith("#")
]

actual = {}
for line in open("marks.txt"):
    p = line.split()
    if p and p[0] == "mark":
        actual[p[2]] = float(p[1])
# Same arithmetic as compose.py: 3.2 s intro and 3.5 s outro, 0.8 s fades.
TOTAL = 3.2 - 0.8 + (actual["end"] + 0.45 - 2.3) - 0.8 + 3.5
N = int(SR * (TOTAL + 0.2))

n = 0.0
events = []  # (nominal seconds, kind)
nominal = {}
for s in steps:
    if s.startswith("typeslow:"):
        for i, ch in enumerate(s[9:]):
            events.append((n, "enter" if ch == "\n" else "space" if ch == " " else "key"))
            j = (i * 37 + 11) % 45
            n += (300 if ch == "\n" else 70 + j if ch == " " else 32 + j) / 1000
    elif s.startswith("slow:"):
        for ch in s.split(":", 2)[2]:
            events.append((n, "key"))
            n += 0.085
        n += 0.25
    elif s.startswith("mark:"):
        nominal[s[5:]] = n
    elif s.startswith("wait:"):
        n += int(s[5:]) / 1000
    else:
        kind = "theme" if s.startswith("theme:") else "close" if s == "close!" else "ui"
        events.append((n, kind))
        n += 0.45

# Piecewise-linear map nominal -> recorded time through the marks, then
# recorded -> output (the composite trims 2.3 s and adds a 2.4 s intro).
names = sorted(nominal, key=nominal.get)
xs = [0.0] + [nominal[k] for k in names]
ys = [actual[names[0]] - nominal[names[0]]] + [actual[k] for k in names]
def to_out(t):
    rec = np.interp(t, xs, ys) if t <= xs[-1] else ys[-1] + (t - xs[-1])
    return rec + 0.04  # rendering lags the step a little; land on its frame
events = [(to_out(t), k) for t, k in events]

# --------------------------------------------------------------- helpers ---
def lp(x, f, order=2):
    return sosfilt(butter(order, f, "low", fs=SR, output="sos"), x)
def hp(x, f, order=2):
    return sosfilt(butter(order, f, "high", fs=SR, output="sos"), x)
def bp(x, lo, hi, order=2):
    return sosfilt(butter(order, [lo, hi], "band", fs=SR, output="sos"), x)
def add(buf, sig, t):
    i = int(t * SR)
    if i < 0 or i >= len(buf):
        return
    m = min(len(sig), len(buf) - i)
    buf[i:i + m] += sig[:m]
def mtof(m):
    return 440 * 2 ** ((m - 69) / 12)

# ------------------------------------------------------------------ music ---
BPM = 75
BEAT = 60 / BPM
BAR = 4 * BEAT  # 3.2 s: bar 1 lands exactly as the app fades in
SWING = 0.58

keys = np.zeros(N); bass = np.zeros(N); drums = np.zeros(N)

def ep_note(f, dur, vel):
    """Soft electric piano: decaying FM tine over a sine body."""
    L = int((dur + 2.5) * SR)
    t = np.arange(L) / SR
    idx = 1.3 * np.exp(-t / 0.12) + 0.15
    body = np.sin(2 * np.pi * f * t + idx * np.sin(2 * np.pi * f * t))
    body += 0.18 * np.sin(2 * np.pi * 2 * f * t) * np.exp(-t / 0.4)
    env = np.exp(-t / 2.2) * np.minimum(1, t / 0.004)
    rel = np.clip(1 - (t - dur) / 0.35, 0, 1)  # let go after dur
    trem = 1 + 0.08 * np.sin(2 * np.pi * 4.3 * t)
    return vel * body * env * rel * trem

prog = [  # (chord voicing, bass root) — ii V I vi in C
    ([62, 65, 69, 72, 76], 38),   # Dm9
    ([53, 59, 64, 67, 69], 43),   # G13
    ([60, 64, 67, 71, 74], 36),   # Cmaj9
    ([57, 60, 64, 67, 71], 45),   # Am9
]
LAST_BAR = int((TOTAL - 2.4) / BAR)  # final chord rings under the outro
for bar in range(LAST_BAR + 1):
    chord, root = prog[bar % 4]
    t0 = bar * BAR
    final = bar == LAST_BAR
    hits = [(0, 1.0, BAR * 0.62)] if final else [(0, 1.0, BEAT * 2.4), (BEAT * 2.5, 0.55, BEAT * 1.4)]
    for off, v, dur in hits:
        for k, m in enumerate(chord):
            strum = k * 0.018 + rng.uniform(0, 0.006)
            add(keys, ep_note(mtof(m), dur + (2.5 if final else 0), 0.11 * v * rng.uniform(0.85, 1)), t0 + off + strum)
    # Sparse top-line: a pentatonic answer every other bar.
    if bar % 2 == 1 and 1 <= bar < LAST_BAR:
        mel = [76, 74, 72, 69, 67][bar // 2 % 5]
        add(keys, ep_note(mtof(mel + 12), BEAT * 0.9, 0.06), t0 + BEAT * 3 + BEAT * (SWING - 0.5))
    # Bass: round sine, root then fifth, from bar 1.
    if bar >= 1:
        for off, m, d in ([(0, root, BEAT * 1.8), (BEAT * 2.5, root + 7, BEAT * 1.2)] if not final else [(0, root, BAR * 0.8)]):
            L = int((d + 0.4) * SR)
            t = np.arange(L) / SR
            env = np.minimum(1, t / 0.01) * np.exp(-t / 1.4) * np.clip(1 - (t - d) / 0.25, 0, 1)
            add(bass, 0.32 * env * (np.sin(2 * np.pi * mtof(m) * t) + 0.12 * np.sin(4 * np.pi * mtof(m) * t)), t0 + off)

def kick(v):
    L = int(0.45 * SR); t = np.arange(L) / SR
    f = 48 + 70 * np.exp(-t / 0.035)
    ph = 2 * np.pi * np.cumsum(f) / SR
    return v * np.sin(ph) * np.exp(-t / 0.18) * np.minimum(1, t / 0.002)
def snare(v):
    L = int(0.35 * SR); t = np.arange(L) / SR
    noise = bp(rng.standard_normal(L), 900, 5200) * np.exp(-t / 0.09)
    tone = np.sin(2 * np.pi * 185 * t) * np.exp(-t / 0.05)
    return v * (0.55 * noise + 0.4 * tone)
def hat(v):
    L = int(0.08 * SR); t = np.arange(L) / SR
    return v * hp(rng.standard_normal(L), 7000) * np.exp(-t / 0.018)

kick_times = []
for bar in range(1, LAST_BAR):
    t0 = bar * BAR
    for b, v in ((0, 0.85), (2.5, 0.6), (2.75 if bar % 4 == 3 else None, 0.4)):
        if b is not None:
            add(drums, kick(v), t0 + b * BEAT); kick_times.append(t0 + b * BEAT)
    for b in (1, 3):
        add(drums, snare(0.32 * rng.uniform(0.9, 1)), t0 + b * BEAT + 0.012)
    for e in range(8):
        sw = (SWING - 0.5) * BEAT if e % 2 else 0
        add(drums, hat((0.13 if e % 2 == 0 else 0.08) * rng.uniform(0.7, 1)), t0 + e * BEAT / 2 + sw)
# Little fill into the outro.
add(drums, snare(0.2), (LAST_BAR - 1) * BAR + 3.5 * BEAT)

# Sidechain: keys and bass breathe with the kick.
duck = np.ones(N)
for kt in kick_times:
    i = int(kt * SR); L = int(0.3 * SR); t = np.arange(L) / SR
    seg = 1 - 0.35 * np.exp(-t / 0.09)
    m = min(L, N - i); duck[i:i + m] = np.minimum(duck[i:i + m], seg[:m])

# Room for the keys.
ir_len = int(1.8 * SR); t = np.arange(ir_len) / SR
ir = lp(rng.standard_normal(ir_len), 5000) * np.exp(-t / 0.45)
ir /= np.sqrt(np.sum(ir ** 2))
keys_wet = fftconvolve(keys, ir)[:N]
music = (keys + 0.35 * keys_wet) * duck + bass * duck + lp(drums, 7500)
# Tape: gentle wow, darkened top, a touch of saturation.
tt = np.arange(N) / SR
wow = (0.0018 * np.sin(2 * np.pi * 0.55 * tt) * SR).astype(int)
music = music[np.clip(np.arange(N) + wow, 0, N - 1)]
music = lp(music, 6500, 2)
music = np.tanh(music * 1.6) / 1.6
# Vinyl: soft hiss and sparse crackle.
hiss = lp(hp(rng.standard_normal(N), 400), 5000) * 0.004
crack = np.zeros(N)
pops = rng.choice(N, size=int(TOTAL * 9), replace=False)
crack[pops] = rng.uniform(-1, 1, pops.size) * rng.uniform(0.02, 0.09, pops.size)
crack = bp(crack, 1200, 6000)
music += hiss + crack
# Fades: in over the intro, out with the picture.
env = np.ones(N)
fi = int(1.2 * SR); env[:fi] = np.linspace(0, 1, fi) ** 2
fo0 = int((TOTAL - 1.6) * SR); env[fo0:] = np.linspace(1, 0, N - fo0) ** 1.5
music *= env

# ------------------------------------------------------------------ foley ---
fx = np.zeros(N)
def keystroke(kind):
    L = int(0.07 * SR); t = np.arange(L) / SR
    v = rng.uniform(0.75, 1.0)
    if kind == "enter":
        thock_f, click_hi, amp, dec = 120, 3200, 1.25, 0.03
    elif kind == "space":
        thock_f, click_hi, amp, dec = 140, 3600, 1.0, 0.025
    else:
        thock_f, click_hi, amp, dec = rng.uniform(190, 260), rng.uniform(4200, 5600), 0.8, 0.018
    click = bp(rng.standard_normal(L), 1800, click_hi) * np.exp(-t / 0.006)
    thock = np.sin(2 * np.pi * thock_f * t) * np.exp(-t / dec)
    s = amp * v * (0.5 * click + 0.6 * thock) * np.minimum(1, t / 0.0008)
    # Key release, a quieter echo of the press.
    rel = np.zeros(L)
    r = int(rng.uniform(0.045, 0.06) * SR)
    m = L - r
    rel[r:] = 0.25 * click[:m] * rng.uniform(0.5, 0.8)
    return 0.16 * (s + rel)
def ui_click(kind):
    L = int(0.09 * SR); t = np.arange(L) / SR
    if kind == "theme":
        s = (np.sin(2 * np.pi * 1320 * t) + 0.5 * np.sin(2 * np.pi * 1980 * t)) * np.exp(-t / 0.03)
        return 0.05 * s
    f = 900 if kind == "close" else 1150
    s = np.sin(2 * np.pi * f * t) * np.exp(-t / 0.012) + 0.4 * bp(rng.standard_normal(L), 2000, 6000) * np.exp(-t / 0.003)
    return 0.07 * s * np.minimum(1, t / 0.0005)

for t, kind in events:
    add(fx, keystroke(kind) if kind in ("key", "space", "enter") else ui_click(kind), t)
fx_room = fftconvolve(fx, ir[: int(0.4 * SR)] * np.exp(-np.arange(int(0.4 * SR)) / SR / 0.08))[:N]
fx = fx + 0.12 * fx_room

# ------------------------------------------------------------------- mix ---
mix = 0.62 * music + 1.9 * fx
mix = hp(mix, 30)
mix /= np.max(np.abs(mix)) / 0.89
st = np.stack([mix, mix], axis=1)
st = (np.clip(st, -1, 1) * 32767).astype(np.int16)
with wave.open("soundtrack.wav", "wb") as w:
    w.setnchannels(2); w.setsampwidth(2); w.setframerate(SR)
    w.writeframes(st.tobytes())
print(f"{len(events)} foley events; first {events[0][0]:.2f}s, last {events[-1][0]:.2f}s")
