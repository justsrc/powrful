# Developer tooling

Run common repository tasks with either `pnpm` or `make`:

| Task | `pnpm` | `make` |
| --- | --- | --- |
| Install dependencies | `pnpm install` | `make install` |
| Run Tauri CLI | `pnpm tauri` | `make tauri` |
| Start frontend dev server | `pnpm dev` | `make dev` |
| Build frontend bundle | `pnpm build` | `make build` |
| Preview frontend build | `pnpm preview` | `make preview` |
| Run JS and Rust tests | `pnpm test` | `make test` |
| Run Rust tests only | `pnpm test:rust` | `make test-rust` |
| Watch JS tests | `pnpm test:watch` | `make test-watch` |
| Lint JS and Vue files | `pnpm lint` | `make lint` |
| Lint Rust with Clippy | `pnpm lint:rust` | `make lint-rust` |
| Typecheck Vue and TypeScript | `pnpm typecheck` | `make typecheck` |
| Format Rust and JS files | `pnpm format` | `make format` |
| Check formatting and lint | `pnpm format:check` | `make format-check` |
| Clean build artifacts | - | `make clean` |

## Git hooks

This repository uses `lefthook`, installed automatically during `pnpm install` via `postinstall`.

The `pre-commit` hook triggers on staged changes:

- Formats and lints staged JS, TS, and Vue files with `eslint --fix`, then re-stages edits.
- Checks staged Rust files with `cargo fmt --all -- --check`.
- Scans staged changes with `gitleaks protect --staged --verbose` when `gitleaks` is installed. Run `brew install gitleaks` to enable local secret scanning, or commits skip this check with a notice.

The `pre-push` hook runs `pnpm typecheck`, `pnpm exec vitest run`, and `pnpm format:check`. Run `pnpm lint:rust` and `pnpm test:rust` on demand before pushing Rust changes, because `pre-push` omits them to keep pushes fast.

## Continuous integration

Pull requests and pushes to `main` run two CI jobs in `.github/workflows/ci.yaml`:

- **Frontend.** Runs `pnpm format:check`, checks that `.auto-imports/` declarations match `pnpm exec vite optimize`, and runs `pnpm typecheck` and `pnpm exec vitest run`.
- **Rust.** Runs `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` on `macos-latest`.
