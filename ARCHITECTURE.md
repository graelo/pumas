# Architecture

Pumas is a power-usage monitor for Apple Silicon Macs. It uses macOS
`powermetrics` (which requires root), `sysinfo`, and `vm_stat` to gather live
metrics. The terminal UI uses [`iocraft`](https://crates.io/crates/iocraft).

## Workspace

- **`pumas-collector`** (`crates/pumas-collector/`) contains the blocking
  collector library and a standalone JSONL binary. It discovers the machine,
  merges measurements, and emits one record per sample. It has no dependency
  on the app, terminal UI, or async runtime.
- **`pumas`** (root package) contains the `pumas` binary and its CLI, library
  entry points, and TUI. It owns the terminal, runtime, thread and channel
  lifetimes, and all display state, including history and peaks.
- **`pumas-prometheus`** (`crates/pumas-prometheus/`) reads JSONL from stdin
  and serves the latest valid sample at `GET /metrics`. It never collects
  samples itself. Its HTTP dependency is isolated from the other packages.
- **`pumas-web`** (`crates/pumas-web/`) serves an embedded browser dashboard
  and a same-origin SSE feed for JSONL from stdin. Axum and Tokio are
  dependencies of the dashboard only; its SVG charts use browser APIs
  without third-party scripts or a frontend build.

The workspace shares a lockfile and target directory. Publish
`pumas-collector` before its consumers: local paths resolve workspace builds,
while versioned dependencies allow registry installs. The binaries can be
installed independently.

## Data flow

The library uses the same sampling loop and JSONL encoder for every consumer:

```text
Collector::discover → Collector::stream_jsonl → one owned JSONL line per sample
                                                │
                     ┌──────────────────────────┼───────────────────────────┐
                     ▼                          ▼                           ▼
             pumas-collector            pumas run --json           pumas TUI worker
               full → stdout           legacy/full → stdout         full → channel (4)
                                                                             │
                                                                             ▼
                                                                decode and update history
                                                                             │
                                                                             ▼
                                                                  render on smol/iocraft
```

- The collector owns `powermetrics` and keeps only the state needed to measure
  correctly, such as the `sysinfo` state used for CPU utilization. It reuses
  one `vm_stat` reading per sample for RAM usage and optional detail.
- `pumas run --json` (alias `--jsonl`) forwards legacy records to stdout.
  `--include-vm-stat` opts into the same full records used by the standalone
  binary and the TUI. No UI starts in either stdout mode, and diagnostics go
  to stderr.
- `pumas-prometheus` decodes the collector pipe on a separate thread from its
  HTTP server. The reader formats each valid sample and atomically replaces
  one cached response; a scrape takes a reference to it without waiting for
  stdin. Freshness uses monotonic time since receipt. The server returns 503
  when there is no fresh sample and exits on stdin EOF. Only the producer in
  the pipe needs root privileges.
- `pumas-web` decodes input on a blocking thread and publishes the latest
  snapshot to a Tokio watch channel. Up to 16 concurrent SSE feeds can
  observe it independently. A slow feed may skip updates; no samples queue
  on the server. Receipt timestamps and event IDs are added in the feed,
  not in collector JSONL. The browser deduplicates replayed IDs and keeps
  its own rolling history. Freshness uses monotonic receipt time on the
  server. EOF stops the server even if feeds are still open.
- In TUI mode the app runs the blocking collector on its own OS thread. The
  bounded channel transfers the full JSONL, not a render model. The TUI
  decodes it and updates history and session peaks from each sample before
  scheduling a repaint. It formats labels and scales charts locally; any
  `Frame` is private to the UI. The title and SoC rows come from the first
  valid sample. Input and samples drive repaint; there is no animation loop.
- On UI exit the app closes the channel before joining the thread, even if
  the terminal returned an error. When delivery stops, the collector reaps
  `powermetrics`. If sampling fails first, the sender drops, the UI exits,
  and the app can report the collector error.

## JSONL contract

Each line is a compact UTF-8 JSON object with `{soc, metrics}`. The `soc`
object repeats machine metadata so each record can stand alone. Full records
may also include `vm_stat` with numeric page counts, omitted when unavailable.
Neither mode carries tab names, display labels, history, or peaks. See the
[legacy schema](schema/schema.json) and [full schema](schema/schema-full.json).

Other frontends can run `pumas-collector` and read its stdout, or depend on
`pumas-collector` as a Rust library and call `Collector::stream_jsonl` on a
blocking worker. They choose how to store or display the records and how to
connect the callback to their own event loop. Pumas does not spawn the
standalone binary to drive its TUI.

## Key modules

- **`crates/pumas-collector/src/backend/`** — blocking sampling and merging,
  JSONL stream and writer. **`src/sample.rs`** in that crate defines the codec.
- **`crates/pumas-collector/src/modules/`** — `powermetrics` plist parsing,
  `sysinfo`, SoC discovery from `sysctl` and `system_profiler`, and `vm_stat`.
- **`src/bin/pumas.rs` and `src/config.rs`** — CLI parsing and completions.
- **`src/monitor.rs`** — UI/JSONL dispatch, thread, and channel ownership.
- **`src/ui/telemetry/`** — JSONL decoding, history, peaks, and render models.
- **`src/ui/`** — iocraft app, tab views, layout, navigation, and preferences.
