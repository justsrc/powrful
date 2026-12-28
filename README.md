# Powrful

Powrful is a macOS desktop and menu bar application for monitoring power draw, battery metrics, and charging sessions on your Mac and connected iOS devices. Built with Tauri 2, Vue 3, TypeScript, and Rust, it reads Mac hardware telemetry from IOKit and AppleSMC and connects to iOS devices through Apple's MobileDevice framework.

## Features

- **Live power flow and telemetry.** Inspect adapter input, charging or discharging watts, screen and SoC power draw, power loss, battery level, battery health, cycle count, temperature, and design capacity.
- **Menu bar popover.** Track live power usage from the macOS menu bar and open a compact status popover from the tray icon.
- **iOS device monitoring.** View battery and charging telemetry for iOS devices connected over USB or Wi-Fi.
- **Charging history and export.** Record charging sessions in a local SQLite database, view power curves over time, and export session data as JSON.
- **Configurable interface.** Configure light, dark, or system appearance, English, Simplified Chinese, or Traditional Chinese locales, polling intervals, and the menu bar metric.

## Prerequisites

Building and running Powrful from source requires macOS with these tools installed:

- Xcode or Apple Command Line Tools for macOS SDK frameworks
- Rust stable toolchain (see `rust-toolchain.toml`)
- Node.js 22 (see `.node-version`)
- `pnpm` 10 (see `packageManager` in `package.json`)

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

## Installing a release build

Release builds are ad-hoc signed — Powrful has no paid Apple Developer account, so builds are not notarized. On first launch, macOS Gatekeeper will block the app; allow it once:

- **macOS 15 or later:** try to open the app, then go to **System Settings → Privacy & Security** and click **Open Anyway**. (On older macOS, right-click the app and choose **Open**.)
- Or remove the quarantine flag in a terminal:

```bash
xattr -dr com.apple.quarantine /Applications/Powrful.app
```

## Contributing

1. Fork the repository and create a branch from `main`.
2. Make your changes and follow the [developer tooling guide](docs/developer-tooling.md) for scripts, git hooks, and CI checks.
3. Open a pull request against `justsrc/powrful`.

## Acknowledgements

Powrful is a fork of [Powerflow](https://github.com/lzt1008/powerflow), originally created by Samuel Lyon ([lzt1008](https://github.com/lzt1008)). See [CONTRIBUTORS.md](CONTRIBUTORS.md) for the full list of contributors.

## License

Powrful is released under the [MIT License](LICENSE).

## Issues

Report bugs or request features through [GitHub issues](https://github.com/justsrc/powrful/issues).
