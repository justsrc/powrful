# Powrful

Powrful is a macOS desktop and menu bar application for monitoring power draw, battery metrics, and charging sessions on your Mac and connected iOS devices. Built with Tauri 2, Vue 3, TypeScript, and Rust, it reads Mac hardware telemetry from IOKit and AppleSMC and connects to iOS devices through Apple's MobileDevice framework.

## Features

- **Live power flow and telemetry.** Inspect adapter input, charging or discharging watts, screen and SoC power draw, power loss, battery level, battery health, cycle count, temperature, and design capacity.
- **Menu bar popover.** Track live power usage from the macOS menu bar and open a compact status popover from the tray icon.
- **iOS device monitoring.** View battery and charging telemetry for iOS devices connected over USB or Wi-Fi.
- **Charging history and export.** Record charging sessions in a local SQLite database, view power curves over time, and export session data as JSON.
- **Configurable interface.** Configure light, dark, or system appearance, English or Simplified Chinese locales, polling intervals, and the menu bar metric.

## Prerequisites

Building and running Powrful from source requires macOS with these tools installed:

- Xcode or Apple Command Line Tools for macOS SDK frameworks
- Rust stable toolchain
- Node.js
- `pnpm`

## Getting started

Install dependencies and launch the desktop app in development mode:

```bash
pnpm install
pnpm tauri dev
```

Build a release macOS application bundle:

```bash
pnpm tauri build
```

## Developer tooling

This repository uses `lefthook` for git hooks, installed via `postinstall`. Run common tasks with either `pnpm` or `make`:

| Task | `pnpm` | `make` |
| --- | --- | --- |
| Install dependencies | `pnpm install` | `make install` |
| Start frontend dev server | `pnpm dev` | `make dev` |
| Build frontend bundle | `pnpm build` | `make build` |
| Run JS and Rust tests | `pnpm test` | `make test` |
| Run Rust tests only | `pnpm test:rust` | `make test-rust` |
| Watch JS tests | `pnpm test:watch` | `make test-watch` |
| Lint JS and Vue files | `pnpm lint` | `make lint` |
| Lint Rust with Clippy | `pnpm lint:rust` | `make lint-rust` |
| Typecheck Vue and TypeScript | `pnpm typecheck` | `make typecheck` |
| Format Rust and JS files | `pnpm format` | `make format` |
| Check formatting and lint | `pnpm format:check` | `make format-check` |
| Clean build artifacts | - | `make clean` |

The `pre-commit` hook formats and lints staged files, checks Rust formatting, and runs `gitleaks` when installed. Install `gitleaks` with `brew install gitleaks` to enable local secret scanning, or commits skip that check with a notice. The `pre-push` hook runs `pnpm typecheck`, `pnpm exec vitest run`, and `pnpm format:check`. Run `pnpm lint:rust` and `pnpm test:rust` on demand before pushing Rust changes, as CI runs them on pull requests.

## Contributing

1. Fork the repository and create a branch from `main`.
2. Make your changes and verify formatting, typechecking, linting, and tests.
3. Open a pull request against `justsrc/powrful`.

## Acknowledgements

Powrful is a fork of [Powerflow](https://github.com/lzt1008/powerflow) by [lzt1008](https://github.com/lzt1008).

## License

Powrful is released under the [MIT License](LICENSE).

## Issues

Report bugs or request features through [GitHub issues](https://github.com/justsrc/powrful/issues).
