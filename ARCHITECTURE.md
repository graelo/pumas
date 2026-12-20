# Architecture

Pumas is a power-usage monitor for Apple Silicon Macs. It uses macOS
`powermetrics` (which requires root), merges in `sysinfo` and `vm_stat` data,
and renders a terminal UI built with
[`iocraft`](https://crates.io/crates/iocraft).

## Workspace

- **`pumas`** (root package) contains the `pumas` binary, its CLI and library
  entry points, and the terminal UI. It owns terminal input, layout,
  navigation, preferences, and the lifetime of the collector thread.
- **`pumas-collector`** (`crates/pumas-collector/`) discovers the machine,
  collects and merges macOS samples, and builds snapshots and signal history.
  It is blocking and does not depend on the terminal, CLI, or async runtime.

Other Rust frontends can use `pumas-collector` directly without depending on
`pumas`. Discover machine metadata once with `Collector::discover` and
`Collector::machine`, then call `Collector::stream_frames` on a blocking worker.
The frontend can deliver snapshots through its own channel or event loop.

The workspace shares a lockfile and target directory. The binary remains
`target/release/pumas` for local builds. For the first crates.io release from
this workspace, publish `pumas-collector` before `pumas`: the local path
resolves workspace builds, and the version is used for `cargo install pumas`.

## Data flow

The UI receives full snapshots from the collector without driving its sampling:

```text
CLI → monitor::run → Collector::discover → session-static SoC metadata
                     │
                     ├─ JSON → Collector::stream_json → stdout
                     │
                     └─ UI → spawn blocking collector thread
                             Collector::stream_frames
                                       │ owned Frame per sample
                                       ▼
                             bounded smol channel (4)
                                       │ recv().await
                                       ▼
                             iocraft PumasApp on smol
```

1. `src/monitor.rs` passes only the sampling interval and history size to the
   collector. It uses the discovered SoC metadata to render the title bar and
   SoC tab once in `src/ui/session.rs`; those strings are not sent per frame.
2. The collector thread owns `powermetrics`, the `sysinfo` merge, `vm_stat`,
   and signal history. The collector invokes a synchronous callback for each
   owned `Frame`. The app adapts the callback to a bounded `smol::channel`;
   the collector itself does not know about the channel.
3. The frontend receives frames on its async runtime. A new frame or a UI
   state change drives repaint; there is no free-running animation loop.
4. On UI exit the app closes the channel before joining the thread, even if
   the terminal returned an error. When a frame cannot be sent, the callback
   asks the collector to stop and reap `powermetrics`. If sampling fails first,
   the sender drops, the UI exits, and the app can report the collector error.

### The `Frame` contract

`pumas_collector::frame::Frame` is the snapshot crossing the channel. It
carries thermal pressure and prepared content for Overview, CPU, GPU, and
Memory: labels, gauge ratios, and history samples with their scale ceilings.
The snapshot is prepared for display rather than a raw telemetry feed, but
it contains no terminal geometry or concrete colors. The UI chooses what to
render, fits text and history to the viewport, and maps color roles to the
active theme. It does not collect samples or retain signal history.

## Key modules

- **`crates/pumas-collector/src/backend/`** — blocking sampling and merging,
  prepared frame types and builders, signal history, and JSON serialization.
- **`crates/pumas-collector/src/modules/`** — `powermetrics` plist parsing,
  `sysinfo` CPU and memory data, SoC discovery from `sysctl` and
  `system_profiler`, and memory accounting from `vm_stat`.
- **`src/bin/pumas.rs` and `src/config.rs`** — CLI parsing and completion
  generation.
- **`src/monitor.rs`** — session startup, UI/JSON dispatch, and thread and
  channel ownership.
- **`src/ui/`** — iocraft app, tab views and widgets, layout, focus, scrolling,
  and settings. The collector never reads the settings file.

## JSON mode

`run --json` calls `Collector::stream_json` directly on the calling thread.
It uses the same sampling and merge loop and prints one JSON line per sample,
without starting the UI, building display frames, or running the UI-only
`vm_stat` collection. A golden test in `pumas-collector` guards the export
format; the root package keeps the terminal rendering snapshots.
