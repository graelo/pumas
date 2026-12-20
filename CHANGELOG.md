# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.8.0] - 2026-12-21

### Added

- Choose displayed metric groups with `pumas run --metrics` and save that
  selection with `Ctrl+S`. Selection does not change sampling or JSON export.
- Use `--jsonl` as an alias for `pumas run --json`, with `--include-vm-stat`
  to opt into full records when VM statistics are available.
- Stream full JSON Lines without the terminal UI using `pumas-collector`.
- Build `pumas-prometheus` from source to serve telemetry from the collector's
  JSONL stream without running the HTTP server as root.
- Build `pumas-web` from source for a local browser dashboard with live
  charts, short per-tab history, and a saved theme preference.

### Changed

- Move metric collection into the `pumas-collector` workspace crate. The
  terminal UI reads the same JSONL stream and owns chart history and session
  peaks. Default `pumas run --json` output is unchanged.
- Start the terminal UI with keyboard focus on the Overview tab.

### Fixed

- Align the published JSON schemas and example with the stream: CPU cores
  have IDs, the GPU does not, and `s_clusters` is present even when empty.
  The decoder still accepts older records.

## [0.7.0] - 2026-12-20

### Added

- Fold or expand panels on every tab, toggle Overview history per panel, and
  switch between compact and spaced layouts. Press `?` for shortcuts.
- Save panel folds, Overview history choices, and spacing with `Ctrl+S`. Pumas
  restores them on the next launch and writes the settings file as the invoking
  user, even under `sudo`.

### Changed

- Use consistent panel headings across tabs, with one-column left rails,
  accent-colored backgrounds for focused titles, and horizontal rules in compact
  mode.
- Navigate between panes and the tab bar with the arrow keys. Left and Right
  switch tabs when the bar is focused, replacing Tab and Shift-Tab. The same
  accent-colored focus highlight follows the cursor between panes and tabs.
- Show live thermal pressure in the pinned tab bar.
- Refresh the README screenshots to show the Overview layouts.

### Fixed

- Prevent panels from being clipped in short terminals by resizing Overview
  charts and letting each tab scroll independently
  ([#134](https://github.com/graelo/pumas/issues/134)).
- Paint the full history background from the first frame, before samples arrive.
- Keep the active tab visible when the terminal is too narrow to show all tabs.
- Account for blank rows when sizing Overview charts in spaced mode.
- Keep pane focus visible when the CPU pane list shrinks.

## [0.6.1] - 2026-12-10

### Security

- Update `serde_json` 1.0.154 → 1.0.157, fixing RUSTSEC-2026-0649,
  RUSTSEC-2026-0650, and RUSTSEC-2026-0659.
- Replace yanked crates with their non-yanked releases: `serde`
  1.0.229 → 1.0.230, `async-executor` 1.14.0 → 1.14.1, and
  `pin-project-lite` 0.2.17 → 0.2.19.

## [0.6.0] - 2026-12-07

### Added

- `pumas(1)` manpage documenting the command-line interface.
- `ARCHITECTURE.md` documenting the backend data-plane design.
- UI snapshot tests covering the iocraft components and tab views.

### Changed

- Migrate the TUI from ratatui/termion to iocraft, backed by a new collector
  thread that ships owned `Frame` snapshots to the UI through a channel.
- Bump the MSRV to Rust 1.95.
- Switch the test runner to cargo-nextest and consolidate local verification
  onto the `Makefile` (`make check` pre-push, `make check-all` pre-PR).
- Deny cargo build warnings (e.g. `cargo::unused_dependencies`) locally via
  `.cargo/config.toml`, mirroring the CI's `CARGO_BUILD_WARNINGS` setting.
- Switch GitHub Actions Rust setup from `dtolnay/rust-toolchain` to
  `actions-rust-lang/setup-rust-toolchain@v2.0.0` (playbook v1.9), and remove
  the now-unneeded `.github/zizmor.yml` superfluous-action suppressions.
- Make `README.md` the source of end-user documentation and keep crate-level
  rustdocs concise instead of duplicating the README in `src/lib.rs`.
- Enforce aligned Markdown tables with rumdl's `MD060` rule.
- Remove the `homepage` field from `Cargo.toml` because it duplicates the
  `repository` field, which Cargo 1.101 rejects.
- Remove the stale `[build-dependencies]` section from `Cargo.toml` (the crate
  has no `build.rs`; `clap` and `clap_complete` are regular dependencies),
  which newer Cargo versions flag as unused build dependencies.

## [0.5.0] - 2026-04-14

### Added

- Renovate for automated dependency updates.
- Reusable supply-chain workflows (cargo-audit, ci-security,
    supply-chain-schedule).
- Build provenance attestation via Sigstore on releases.
- Zizmor and poutine CI security scanning.

### Changed

- Bump to Rust edition 2024 with MSRV 1.88.
- Harden all GitHub Actions workflows: pin actions by SHA, least-privilege
  permissions, `persist-credentials: false`, cache poisoning prevention,
  template injection fixes, semver tag filter.
- Replace `ncipollo/release-action` with `gh release create`.
- Replace PATs with short-lived GitHub App tokens for Homebrew and Renovate.

### Fixed

- Avoid underflow in startup screen layout using `saturating_sub`.
  ([@yeungtuzi](https://github.com/yeungtuzi))
- Trigger cargo-audit on `Cargo.toml` changes (not just `Cargo.lock`).

## [0.4.0] - 2026-03-30

### Added

- Support for M5 Pro/Max cores.
  ([@Frostman](https://github.com/Frostman))
- `Ctrl-C` handling to quit the application.
  ([@kunlinglio](https://github.com/kunlinglio))
- Helpful error message when running without `sudo`.
  ([@kunlinglio](https://github.com/kunlinglio))

### Changed

- Rename M-clusters to S-clusters following macOS 26.4.
- Refresh SoC max power ceilings for Apple Silicon.
  ([@yeungtuzi](https://github.com/yeungtuzi))
- Simplify error handling for powermetrics failures.

### Fixed

- Exit TUI and show error message correctly when powermetrics crashes.
  ([@kunlinglio](https://github.com/kunlinglio))

## [0.3.4] - 2026-02-05

### Changed

- Replace stringly-typed history keys with `MetricKey` enum.
- Remove remaining uses of `unwrap`.

### Fixed

- Better layout iterator context.
- Better error propagation for powermetrics.
- Handle numeric edge cases.

## [0.3.3] - 2025-12-16

### Added

- GPU power and thermals in the GPU tab.

### Changed

- Strip symbols in release builds by default.

## [0.3.2] - 2025-12-16

### Fixed

- Use "Pages occupied by compressor" for memory stats.

## [0.3.1] - 2025-09-27

### Fixed

- Memory ratio calculation bug.
- More robust memory metrics collection.

## [0.3.0] - 2025-09-27

### Added

- New Memory tab with detailed memory breakdown.
- Better memory reporting using `vm_stat`.
- Memory calculation example (`vmstat` example).

### Removed

- Thermal pressure display (superseded by per-tab reporting).

## [0.2.5] - 2025-05-24

### Changed

- Update documentation with quick-launch instructions.

## [0.2.4] - 2024-08-16

### Changed

- Upgrade CI actions (`checkout`, `cache`, `download-artifact`,
  `upload-artifact`).

## [0.2.3] - 2024-04-13

### Fixed

- Allow larger values for `gpu_energy` and `cpu_energy` in plist parsing.

## [0.2.2] - 2024-03-18

### Added

- Configurable history size.
- History colors.

## [0.2.1] - 2024-02-24

### Changed

- Upgrade to termion 3.0.0.

## [0.2.0] - 2024-02-17

### Added

- Memory tab with memory usage history on the overview.
- Tab and BackTab keyboard navigation.

## [0.1.2] - 2023-09-06

### Fixed

- Remove nerdfont symbol (󱐋) for broader terminal compatibility.

## [0.1.1] - 2023-08-09

### Fixed

- Better CPU alignment and layout logic.

## [0.1.0] - 2023-08-03

### Added

- JSON streaming mode (`pumas run --json`).

## [0.0.11] - 2023-08-03

### Added

- GPU tab with frequency table reporting.

## [0.0.10] - 2023-08-02

### Added

- CPU per-core usage and frequency display.

## [0.0.9] - 2023-08-01

### Added

- Thermal block moved next to package block for better readability.

### Fixed

- Better gauge labels for GPU and ANE.

## [0.0.8] - 2023-07-25

### Added

- CPU peak percentage and power display.
- GPU and ANE peak percentage and power display.

## [0.0.7] - 2023-07-23

### Added

- Customizable colors.

## [0.0.6] - 2023-07-23

### Added

- M2 max power estimates.

### Fixed

- Correct number of CPU cluster blocks.
- Patch powermetrics CPU usage with sysinfo's more accurate values.

### Changed

- Restructure modules (`src/parsers` → `src/modules`).

## [0.0.5] - 2023-05-29

### Changed

- Improved logo.

## [0.0.4] - 2023-04-10

### Added

- Thermal pressure block on the overview tab.
- Small margin on top of sparklines.

## [0.0.3] - 2023-04-09

### Added

- Sparklines on the overview tab.

## [0.0.2] - 2023-04-08

Initial packaged release.

## [0.0.1] - 2023-04-08

Initial release.

[Unreleased]: https://github.com/graelo/pumas/compare/v0.8.0...HEAD
[0.8.0]: https://github.com/graelo/pumas/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/graelo/pumas/compare/v0.6.1...v0.7.0
[0.6.1]: https://github.com/graelo/pumas/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/graelo/pumas/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/graelo/pumas/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/graelo/pumas/compare/v0.3.4...v0.4.0
[0.3.4]: https://github.com/graelo/pumas/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/graelo/pumas/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/graelo/pumas/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/graelo/pumas/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/graelo/pumas/compare/v0.2.5...v0.3.0
[0.2.5]: https://github.com/graelo/pumas/compare/v0.2.4...v0.2.5
[0.2.4]: https://github.com/graelo/pumas/compare/v0.2.3...v0.2.4
[0.2.3]: https://github.com/graelo/pumas/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/graelo/pumas/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/graelo/pumas/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/graelo/pumas/compare/v0.1.2...v0.2.0
[0.1.2]: https://github.com/graelo/pumas/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/graelo/pumas/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/graelo/pumas/compare/v0.0.11...v0.1.0
[0.0.11]: https://github.com/graelo/pumas/compare/v0.0.10...v0.0.11
[0.0.10]: https://github.com/graelo/pumas/compare/v0.0.9...v0.0.10
[0.0.9]: https://github.com/graelo/pumas/compare/v0.0.8...v0.0.9
[0.0.8]: https://github.com/graelo/pumas/compare/v0.0.7...v0.0.8
[0.0.7]: https://github.com/graelo/pumas/compare/v0.0.6...v0.0.7
[0.0.6]: https://github.com/graelo/pumas/compare/v0.0.5...v0.0.6
[0.0.5]: https://github.com/graelo/pumas/compare/v0.0.4...v0.0.5
[0.0.4]: https://github.com/graelo/pumas/compare/v0.0.3...v0.0.4
[0.0.3]: https://github.com/graelo/pumas/compare/v0.0.2...v0.0.3
[0.0.2]: https://github.com/graelo/pumas/compare/v0.0.1...v0.0.2
[0.0.1]: https://github.com/graelo/pumas/releases/tag/v0.0.1
