# Contributing

Orbit is built in a private workspace alongside Moon and Reach, which share its
interface kit, and published here as snapshots. Pull requests can't be merged
here, but bug reports and ideas are welcome as issues.

## Build

A current stable Rust toolchain. On macOS, Xcode with the Metal toolchain
(`xcodebuild -downloadComponent MetalToolchain`); on Windows, the Windows SDK.

```sh
cargo run --locked --release -p orbit
```

## Checks

```sh
cargo fmt --all --check
cargo clippy --release --all-targets -- -D warnings
cargo test --release
```

From a Mac you can check the Windows build without a Windows machine:

```sh
cargo xwin clippy --profile cross-win --target x86_64-pc-windows-msvc -p orbit -- -D warnings
```

(`cross-win` keeps GPUI's runtime shader compilation, since `fxc.exe` isn't
available off Windows. Build real Windows installers on Windows.)

## The engine

`apps/orbit/vt` (the `orbit-vt` crate) is fuzzed against the oracle and against invariants (see its [README](apps/orbit/vt/README.md)).
`cargo test --release` runs 20,000 to 60,000 cases per fuzzer; before changing the parser or the
grid, run more:

```sh
ORBIT_FUZZ_CASES=5000000 cargo test -p orbit-vt --release --test differential --test invariants
cargo run -p orbit-vt --release --example bench      # throughput beside alacritty_terminal
```

A failure prints a shrunk input and a seed; `ORBIT_FUZZ_SEED=<n>` replays it. If
orbit-vt is right and the oracle is wrong, the difference goes behind
`strict_oracle` with a test in `tests/divergences.rs` saying so.

From Windows, the engine and the PTY layer can be tested on Linux without a Linux
toolchain: build static test binaries with Rust's own linker and run them in WSL.

```powershell
rustup target add x86_64-unknown-linux-musl
$env:CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER = "rust-lld"
cargo test -p orbit-pty -p orbit-vt --release --target x86_64-unknown-linux-musl --no-run
# then run the printed executables with: wsl -- /mnt/c/.../deps/<name>
```

The browser playground in `apps/orbit/site/` is static files plus the engine as WebAssembly:

```sh
rustup target add wasm32-unknown-unknown
apps/orbit/scripts/site.sh --serve                   # http://127.0.0.1:8377
```

## Style

- The UI is deliberately compact. Keep new controls at the existing sizes, use
  sentence-case labels, and prefer one quiet affordance over several loud ones.
- Settings save to plain TOML and apply live; new settings should too.
- No network access, accounts or telemetry. Links open in the browser; installs
  run visibly in a tab.

## Dev tools

| Variable | Effect |
|---|---|
| `ORBIT_TRACE_STARTUP=1` | Print startup timings. |
| `ORBIT_TRACE_FRAMES=1` | Every 120 frames, print how long building a terminal frame took (mean and worst). |
| `ORBIT_CONFIG_DIR=<dir>` | Use a separate config folder. |
| `ORBIT_SNAPSHOT=out.png ORBIT_DEMO="split!@@scripts!"` | Drive the UI through demo steps and save the window as a PNG (macOS). |
| `ORBIT_RECORD=out.mov ORBIT_DEMO=…` | Record the window to video while the steps run (macOS, needs ffmpeg). |
| `ORBIT_WINDOW_SIZE=1440x810` | Default window size. |
| `ORBIT_SHARE_OUT=card.png` | Also write "Copy as Image" cards to this file. |

The README screenshots and the demo video are made from the real app with
[`apps/orbit/scripts/demo`](apps/orbit/scripts/demo/README.md).

## Building installers

```sh
apps/orbit/scripts/bundle-macos.sh && apps/orbit/scripts/make-dmg.sh   # → dist/Orbit-<version>-macos.dmg
```

```powershell
scripts\package.ps1                # → dist\Orbit-<version>-windows-x64-setup.exe
```

`package.ps1` needs [Inno Setup 6](https://jrsoftware.org/isinfo.php) and [cargo-about](https://github.com/EmbarkStudios/cargo-about)
(`cargo install --locked cargo-about@0.9.3`), which writes the THIRD-PARTY-NOTICES.txt
each installer carries (see `about.toml`). It reads the
version from `Cargo.toml` and keeps your user folder's path out of the binaries.

## Measuring performance

`apps/orbit/scripts/bench/bench.sh <binary>` replaces the shell with a workload and prints
throughput, idle CPU and memory. Macs stop drawing a window that's covered or
behind a lock screen, so keep the screen unlocked; `PROFILE=<file>` adds a
`sample` of the app. `cargo build --profile profiling` gives release speed with
symbols. Copy a binary to a new name before keeping it: overwriting one that
has run gets it killed for an invalid signature.
