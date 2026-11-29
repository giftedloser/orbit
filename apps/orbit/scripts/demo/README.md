# Demo video

`make-video.sh` records the demo video from the
real app and finishes it: captions, intro and outro cards, an original lo-fi
soundtrack and keystroke sounds placed on the frames where the keys land.
macOS only; needs ffmpeg, Xcode (for `swift`) and python3.

```sh
apps/orbit/scripts/demo/make-video.sh ~/orbit-video                # record and build
apps/orbit/scripts/demo/make-video.sh ~/orbit-video --skip-record  # rebuild from the last take
```

Everything is written to the work folder; the result is `Orbit-demo.mp4`
(and `Orbit-demo-silent.mp4`).

| File | Does |
|---|---|
| `steps.txt` | The script: demo steps, waits and `mark:` lines that time the captions. |
| `home.sh`, `home/` | Build the throwaway `$HOME` the app runs in (prompt, hosts, a small git project). |
| `screenshots.sh` | The theme screenshots, `apps/orbit/assets/themes/*.jpg`, on macOS. |
| `screenshots.ps1` | Orbit on Windows: `apps/orbit/assets/screenshot-windows.png`, and the docked library with `-Library`. |
| `gpui-record.patch` | Keeps GPUI drawing while the window is covered (screensaver, other windows). Applied to a copy of gpui in the work folder, never to the repo. |
| `gfx.swift` | Backdrop, window shadow, captions, intro and outro cards. |
| `compose.py` | ffmpeg composite → `Orbit-demo-silent.mp4`. |
| `audio.py` | The soundtrack, synthesised (numpy, scipy; installed into a venv in the work folder). |

Screenshots: `CARGO_TARGET_DIR=<work>/target apps/orbit/scripts/demo/screenshots.sh <work>` after
a release build. Use the recording build from `make-video.sh` if the screen may lock;
a normal build captures only while the window is on screen.

To change a caption, edit `gfx.swift` and rerun with `--skip-record`. To change
what happens on screen, edit `steps.txt` and the matching captions, then record
again. The recording uses its own `HOME`, so your settings, history and session
are never touched.
