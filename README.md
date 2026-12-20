# `pumas`

[![crate](https://img.shields.io/crates/v/pumas.svg)](https://crates.io/crates/pumas)
[![documentation](https://docs.rs/pumas/badge.svg)](https://docs.rs/pumas)
[![minimum rustc 1.95](https://img.shields.io/badge/rustc-1.95+-red.svg)](https://rust-lang.github.io/rfcs/2495-min-rust-version.html)
[![rust 2024 edition](https://img.shields.io/badge/edition-2024-blue.svg)](https://doc.rust-lang.org/edition-guide/rust-2024/index.html)
<!-- [![build status](https://github.com/graelo/pumas/actions/workflows/essentials.yml/badge.svg)](https://github.com/graelo/pumas/actions/workflows/essentials.yml) -->

![logo](./images/pumas-logo.svg)

A nvtop-inspired command line tool for Apple Silicon Macs: aka M1, M2, ... This
is basically a reimplemented version of [asitop] in Rust.

| Type        | Metrics                      | Available | Comments                                                  |
| ----------- | ---------------------------- | --------- | --------------------------------------------------------- |
| Utilization | CPU Clusters, GPU, ANE       | ✓         | History & current values. ANE util. is measured via power |
| Power       | CPU, GPU, ANE, total package | ✓         | History & current values                                  |
| Frequency   | CPU Clusters, GPU            | ✓         | Current avg. values                                       |
| Frequency   | CPU Clusters, GPU            | missing   | Residency distrib. histograms                             |
| Memory      | RAM & Swap: size and usage   | ✓         | Activity Monitor compatible memory accounting via vm_stat |

To gather data, Pumas uses both the macOS built-in `powermetrics` utility, and
the `sysinfo` crate (same data as `htop`).

The built-in `powermetrics` allows access to a variety of hardware performance
counters. Note that Pumas requires `sudo` to run only due to `powermetrics`
needing root access to run.

Pumas is lightweight and has minimal performance impact.

## Workspace crates

- [`pumas`](#quickstart): Monitor power and utilization in your terminal, or
  export JSON Lines.
- [`pumas-collector`](#json-lines-export): Stream JSON Lines without the
  terminal UI, or collect metrics from a Rust application.
- [`pumas-prometheus`](#prometheus-export): Serve collector readings as
  Prometheus metrics.
- [`pumas-web`](#web-dashboard): Watch live collector readings in your browser.

Only the process collecting metrics needs `sudo`. Install the exporter and
dashboard [from source](#manual-build-from-source).

## Quickstart

See [installation methods](#installation-methods) below.

Sudo is required to run Pumas, as it uses Apple's `powermetrics`
to gather metrics.

```sh
sudo pumas run
```

Pumas starts with the Overview tab focused, or the SoC tab if only `soc` is
selected. Use `←`/`→` to switch tabs or `↓` to focus the first panel. Use
`↑`/`↓` or `k`/`j` to move between panel titles; press `↑` from the first panel
to return to the tab bar. On a panel, `←` folds it to its heading and `→`
expands it. The focused tab or panel title has an accent-colored background.

On all tabs, `c` switches between compact mode (a rule after each heading's
summary) and spaced mode (one blank line between panels).

In Overview, press `z` to toggle history for the focused, expanded panel. Use
`Shift+Z` to hide all Overview histories and restore your previous choices on
the next press. Folded Overview panels still show a live summary. Overview
graphs use one to four rows, taking blank rows in spaced mode into account.
Inline histories on other tabs stay visible when their panels are expanded.

The tab bar keeps the active tab visible in narrow terminals. When space allows,
`‹` and `›` mark offscreen tabs and the bar shows live thermal pressure when
selected. Press `?` for shortcuts, then any key to dismiss the overlay.

Scroll any tab with `Page Up`/`Page Down` or the mouse wheel. Touchpad scrolling
works when the terminal reports it as mouse wheel input. Press `Esc`, `q`, `x`,
or `Ctrl-C` to quit.

### Choosing displayed metrics

Use `--metrics` with a comma-separated list to show only the groups you want:

```sh
sudo pumas run --metrics cpu,memory
sudo pumas run --metrics all
```

- `cpu`: Overview CPU Clusters and the CPU tab
- `gpu-ane`: Overview GPU & ANE and the GPU tab
- `package`: Overview package power
- `memory`: Overview RAM & swap and the Memory tab
- `thermals`: live thermal pressure, in the Overview body if no chart panes
  are selected
- `soc`: SoC tab

Unselected tabs and panels are hidden and skipped by the arrow keys. This
changes only the display, not which metrics Pumas collects. `--metrics`
cannot be combined with `--json` or `--jsonl`.

An explicit list, including `all`, replaces the saved selection for that
run. Without `--metrics`, Pumas uses the saved selection or shows all groups
if none was saved.

### Saving display preferences

Press `Ctrl+S` to save the current metric selection, panel folding, individual
Overview history choices, and compact/spaced layout. Hidden panels keep their
preferences. Pumas writes settings only when you save, and loads them on the
next interactive launch. It doesn't save the current tab, focus, scroll
position, or the temporary `Shift+Z` override. The title bar reports whether
the save succeeded.

The settings file is `$XDG_CONFIG_HOME/pumas/config.toml` if `XDG_CONFIG_HOME`
is absolute; otherwise it is `~/.config/pumas/config.toml`. When running with
elevated privileges, Pumas uses the invoking user's home for the default and
reads and writes as that user, not root. A setuid launch uses the real user
ID; a sudo launch uses the user reported by sudo. If you have an exported,
custom `XDG_CONFIG_HOME`, ask sudo to keep it (if your sudo policy permits it):

```sh
sudo --preserve-env=XDG_CONFIG_HOME pumas run
```

A missing file means defaults. If the file is invalid or from a newer settings
version, Pumas uses defaults and won't replace it. Fix or move the file before
retrying `Ctrl+S`. JSON export doesn't read or write these preferences.

### Screenshots

Three ways to arrange the Overview tab, shown in v0.7.0:

**Compact.** Show live gauges or history where you need them, with no blank
rows between panels.

![Compact Overview with CPU and GPU gauges and GPU history](./images/overview-compact.png)

**Very compact.** Fold every panel to keep just the live summaries.

![Overview with all panels folded to live summaries](./images/overview-very-compact.png)

**Spaced with history.** Add a blank row between panels and show history for
the expanded panels.

![Spaced Overview with history charts and the GPU pane focused](./images/overview-spaced.png)

## Installation Methods

### Homebrew Tap

- Run:

```sh
brew install graelo/tap/pumas
```

### Cargo Install

- Run:

```sh
cargo install pumas
```

For the standalone JSONL streamer without the terminal UI or its dependencies:

```sh
cargo install pumas-collector
```

### Manual Build from Source

- Steps:

1. Clone the repository:

```sh
git clone https://github.com/graelo/pumas.git
```

2. Change directory:

```sh
cd pumas
```

3. Build the binary:

```sh
cargo build --release
```

4. Copy `target/release/pumas` to a directory in your `PATH`.

To build the standalone binaries, select their packages explicitly:

```sh
cargo build --locked --release -p pumas-collector -p pumas-prometheus -p pumas-web
```

The binaries are in `target/release/`. See
[Prometheus export](#prometheus-export) and [Web dashboard](#web-dashboard)
for individual source installs.

### Prebuilt Binary Download

- Steps:

1. Go to the [GitHub Releases](https://github.com/graelo/pumas/releases) page.
2. Download the latest macOS archive for your architecture.
3. Extract the archive:

```sh
unzip pumas-aarch64-apple-darwin.zip
```

4. Copy the binary to your `PATH` (e.g., `/usr/local/bin`):

```sh
sudo cp pumas /usr/local/bin/
```

5. Verify installation:

```sh
pumas --version
```

### x-cmd

This assumes you use [x-cmd](https://www.x-cmd.com/install/pumas)

- Run:

```sh
x install pumas
```

## Usage

```sh
$ pumas --help
A power usage monitor for Apple Silicon.

Usage: pumas <COMMAND>

Commands:
  run                  Run the power usage monitor
  generate-completion  Print a shell completion script to stdout
  help                 Print this message or the help of the given subcommand(s)

Options:
  -h, --help     Print help
  -V, --version  Print version
```

Pumas can run in two modes: UI mode (the default) and JSON Lines export.

```sh
$ pumas run -h
Run the power usage monitor

Usage: pumas run [OPTIONS]

Options:
  -i, --sample-rate <SAMPLE_RATE_MS>
          Update rate (milliseconds): min: 100 [default: 1000]
      --history-size <HISTORY_SIZE>
          History buffer size [default: 128]
      --accent-color <ACCENT_COLOR>
          ASCII code for labels, max: 255, default: green [default: 2]
      --gauge-fg-color <GAUGE_FG_COLOR>
          ASCII code, max=255, default: green [default: 2]
      --gauge-bg-color <GAUGE_BG_COLOR>
          ASCII code, max=255, default: white [default: 7]
      --history-fg-color <HISTORY_FG_COLOR>
          ASCII code, max=255, default: blue [default: 4]
      --history-bg-color <HISTORY_BG_COLOR>
          ASCII code, max=255, default: white [default: 7]
      --metrics <GROUPS>
          Display a comma-separated list of metric groups, or all [possible values: all, cpu, gpu-ane, package, memory, thermals, soc]
      --json
          Print metrics to stdout as JSON Lines instead of running the UI [alias: --jsonl]
      --include-vm-stat
          Include VM statistics in JSONL output when available
  -h, --help
          Print help (see more with '--help')
  -V, --version
          Print version
```

### JSON Lines export

`pumas run --json` (or `--jsonl`) writes one JSON object per sample to stdout
without starting the UI. Each line contains machine metadata (`soc`) and
current measurements (`metrics`), not histories or peaks.

For instance, the following command will stream the active ratio of the third
CPU core of the first CPU cluster at each sample interval:

```sh
$ sudo pumas run --json | jq '.metrics.e_clusters[0].cpus[2].active_ratio'
0.04624276980757713
0.11764705926179886
^C
```

Add `--include-vm-stat` to include detailed numeric VM statistics. The
standalone `pumas-collector` binary emits these full records by default and
does not depend on the terminal UI. Both commands take the sampling interval
in milliseconds (default 1000, minimum 100).

```sh
sudo pumas run --jsonl --include-vm-stat
sudo pumas-collector --sample-rate 500 | jq '.vm_stat'
```

The `vm_stat` object is omitted if those readings are unavailable. Diagnostics
go to stderr. Each line is a separate record: use the
[legacy schema](schema/schema.json) for the default output and the
[full schema](schema/schema-full.json) for extended output. The
[schema directory](./schema) also has example records.

### Prometheus export

Build and install the exporter from this repository:

```sh
cargo install --locked --path crates/pumas-prometheus
```

Pipe the collector into the exporter. Only the collector needs `sudo`:

```sh
sudo pumas-collector | pumas-prometheus
```

Scrape `http://127.0.0.1:9811/metrics`, or check it in another terminal:

```sh
curl -fsS http://127.0.0.1:9811/metrics
```

For Prometheus on the same host, add a scrape job:

```yaml
scrape_configs:
  - job_name: pumas
    static_configs:
      - targets: ["127.0.0.1:9811"]
```

Both legacy and full JSON Lines work. Each record replaces the entire previous
snapshot; Prometheus keeps the history. The endpoint returns HTTP 503 before
the first valid sample and once the latest sample is five seconds old. Use
`--stale-after SECONDS` if you sample less frequently. Invalid records are
skipped, records are limited to 1 MiB per line, and the server exits when stdin
closes. `--listen IP:PORT` overrides the loopback address. A non-loopback bind
exposes telemetry to any client that can reach it; there is no authentication
or TLS.

The endpoint exports these gauges:

- `pumas_cpu_active_ratio` and `pumas_cpu_frequency_hertz` per core, labeled
  with `core` (CPU ID), `cluster_type` (`efficiency`, `performance`, or
  `super`), and `cluster` (zero-based index within that type).
- `pumas_gpu_active_ratio` and `pumas_gpu_frequency_hertz` for the GPU.
- `pumas_power_watts` by `domain` (`cpu`, `gpu`, `ane`, `package`). Package
  power is a separate reading, not another component to sum.
- `pumas_memory_used_bytes` and `pumas_memory_total_bytes` by `kind`
  (`ram` or `swap`). Detailed `vm_stat` records are not exposed.
- `pumas_thermal_pressure` by `level` (`nominal`, `light`, `moderate`, `heavy`,
  `critical`, or `unknown`). The active level is 1 and all others are 0.

### Web dashboard

From the repository root, build both binaries and run them as a pipeline:

```sh
cargo build --locked --release -p pumas-collector -p pumas-web
sudo ./target/release/pumas-collector | ./target/release/pumas-web
```

Leave the pipeline running. In your browser, open
[http://127.0.0.1:9810](http://127.0.0.1:9810). Only the collector needs
`sudo`. Press `Ctrl+C` in the terminal to stop the pipeline.

![Live Pumas dashboard with CPU and GPU activity and frequency charts](images/web-dashboard.png)

To install the binaries instead of running them from `target/release/`:

```sh
cargo install --locked --path crates/pumas-collector
cargo install --locked --path crates/pumas-web
sudo "$(command -v pumas-collector)" | pumas-web
```

Make sure Cargo's bin directory (usually `~/.cargo/bin`) is on your `PATH`.

The dashboard shows CPU and GPU activity and frequency, component and package
power, memory, and thermal pressure. The charts keep up to 60 seconds in the
browser tab and reset on reload. Choose **Light**, **Dark**, or **System**
(default) in the **Theme** menu. System follows the desktop appearance
reported by the browser. The browser remembers the choice, and the page
makes no external network requests.

`--listen IP:PORT` overrides the loopback address. A non-loopback bind
exposes telemetry to any client that can reach it; there is no authentication
or TLS. `--stale-after SECONDS` sets how long without a valid sample before
the dashboard shows it is stale (default 5).

The dashboard accepts legacy and full JSON Lines, skips invalid records and
records larger than 1 MiB, and stops serving when stdin closes. The server
keeps only the latest valid sample; a slow browser may skip samples rather
than accumulate a backlog.

### Quick Launch

Some users reported they want a shorter way to launch Pumas. A quick way to do
that is to give your user the ability to sudo run without password the `pumas`
command (and only that command, for security reasons).

To achieve this, let's create a "drop-in" file `/etc/sudoers.d/pumas`

```sh
sudo visudo -f /etc/sudoers.d/pumas
```

Add the following line to the file, replacing `username` with your username:

```sudoers
username ALL=(ALL) NOPASSWD: /opt/homebrew/bin/pumas
```

If you later remove `pumas`, you just have to delete this file. It's not a great
practice to modify `/etc/sudoers` directly.

Now you can run `sudo pumas run` without being asked your password. You're free
to add an alias to your shell, such as

```sh
alias pumas='sudo pumas run'
```

Thanks to user @woshiniming007 for the suggestion!

#### Security considerations

- You should limit the commands you allow to run without password to the
    minimum necessary.
- You should use a drop-in file to avoid modifying `/etc/sudoers` directly.

## Source of metrics

`sysinfo` crate is used to measure the following:

- per-cluster CPU utilization
- per-core CPU utilization
- RAM & Swap usage & size (fallback)

`powermetrics` is used to measure the following:

- ~~CPU usage via `powermetrics`~~ (removed: incorrect on M2 chips)
- GPU utilization via active residency
- CPU & GPU frequency
- Package/CPU/GPU/ANE energy consumption

`sysctl` is used to measure the following:

- CPU name
- CPU core counts

`system_profiler` is used to measure the following:

- GPU core count

Some information is guesstimate and hardcoded as there doesn't seem to be a
official source for it on the system:

- CPU, GPU & ANE max power draw

`vm_stat` is used to measure the following:

- Memory statistics compatible with Activity Monitor (anonymous, wired,
    compressed pages)

## Development

The `Makefile` is the canonical definition of local verification tasks. Run
`make check` before pushing and `make check-all` before opening a pull request;
run `make help` to list all available targets.

The installed command is documented in the [`pumas` manpage](man/pumas.1).

## License

Licensed under the [MIT License].

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the MIT license, shall
be licensed as MIT, without any additional terms or conditions.

[MIT license]: http://opensource.org/licenses/MIT
[asitop]: https://github.com/tlkh/asitop
