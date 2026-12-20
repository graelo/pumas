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

## Quickstart

See [installation methods](#installation-methods) below.

Sudo is required to run Pumas, as it uses Apple's `powermetrics`
to gather metrics.

```sh
sudo pumas run
```

Use `↑`/`↓` or `k`/`j` to move between panel titles. Press `↑` from the first
panel to focus the active tab, then `←`/`→` to switch tabs. Press `↓` from the
tab bar to focus the first panel. On a panel, `←` folds it to its heading and
`→` expands it. The focused tab or panel title has an accent-colored background.

On all tabs, `c` switches between compact mode (a rule after each heading's
summary) and spaced mode (one blank line between panels).

In Overview, press `z` to toggle history for the focused, expanded panel. Use
`Shift+Z` to hide all Overview histories and restore your previous choices on
the next press. Folded Overview panels still show a live summary. Overview
graphs use one to four rows, taking blank rows in spaced mode into account.
Inline histories on other tabs stay visible when their panels are expanded.

The tab bar keeps the active tab visible in narrow terminals. When space allows,
`‹` and `›` mark offscreen tabs and the bar shows live thermal pressure. Press
`?` for shortcuts, then any key to dismiss the overlay.

Scroll any tab with `Page Up`/`Page Down` or the mouse wheel. Touchpad scrolling
works when the terminal reports it as mouse wheel input. Press `Esc`, `q`, `x`,
or `Ctrl-C` to quit.

### Saving layout preferences

Press `Ctrl+S` to save panel folding, individual Overview history choices, and
compact/spaced layout. Pumas loads these preferences on the next interactive
launch. It doesn't save the current tab, focus, scroll position, or the
temporary `Shift+Z` override. The title bar reports whether the save succeeded.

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

Overview Tab: global metrics for utilization and power consumption.

![Overview dark](./images/screenshot-overview-dark.png)

![Overview light](./images/screenshot-overview-light.png)

CPU Tab: per-cluster CPU utilization (with short history) and frequency
(with short history)

![CPU-dark](./images/screenshot-cpu-dark.png)

![CPU-light](./images/screenshot-cpu-light.png)

GPU Tab: GPU utilization (with short history) and frequency
(with short history)

![GPU-dark](./images/screenshot-gpu-dark.png)

![GPU-light](./images/screenshot-gpu-light.png)

Memory Tab: detailed memory statistics compatible with Activity Monitor,
showing VM statistics breakdown and sysinfo data

![Memory-dark](./images/screenshot-memory-dark.png)

![Memory-light](./images/screenshot-memory-light.png)

SoC Tab: misc info about the SoC

![SoC](./images/screenshot-soc.png)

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

Pumas can run in two modes: UI mode (the default) and JSON mode.

```sh
$ pumas run --help
Run the power usage monitor

Usage: pumas run [OPTIONS]

Options:
  -i, --sample-rate <SAMPLE_RATE_MS>
          Update rate (milliseconds): min: 100 [default: 1000]
      --history-size <HISTORY_SIZE>
          History buffer size: default: 128 [default: 128]
      --accent-color <ACCENT_COLOR>
          Accent color for labels: ASCII code in 0~255, default: green [default: 2]
      --gauge-fg-color <GAUGE_FG_COLOR>
          Gauge foreground color: ASCII code in 0~255, default: green [default: 2]
      --gauge-bg-color <GAUGE_BG_COLOR>
          Gauge background color: ASCII code in 0~255, default: white [default: 7]
      --history-fg-color <HISTORY_FG_COLOR>
          History foreground color: ASCII code in 0~255, default: blue [default: 4]
      --history-bg-color <HISTORY_BG_COLOR>
          History background color: ASCII code in 0~255, default: white [default: 7]
      --json
          Print metrics to stdout as JSON instead of running the UI
  -h, --help
          Print help (see more with '--help')
  -V, --version
          Print version
```

### JSON Mode

In JSON mode, Pumas will stream metrics to stdout as JSON instead of running
the UI. You can then pipe the metrics to `jq`, or create a node-exporter for
Prometheus, etc.

For instance, the following command will stream the active ratio of the third
CPU core of the first CPU cluster at each sample interval:

```sh
$ sudo pumas run --json | jq '.metrics.e_clusters[0].cpus[2].active_ratio'
0.04624276980757713
0.11764705926179886
^C
```

The JSON schema and an example are available in the [schema](./schema)
directory.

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
