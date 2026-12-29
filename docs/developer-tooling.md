# Developer tooling

Run common repository tasks with either `bun run` or `make`:

| Task | `bun run` | `make` |
| --- | --- | --- |
| Install dependencies | `bun install` | `make install` |
| Run Tauri CLI | `bun run tauri` | `make tauri` |
| Start frontend dev server | `bun run dev` | `make dev` |
| Build frontend bundle | `bun run build` | `make build` |
| Preview frontend build | `bun run preview` | `make preview` |
| Run JS and Rust tests | `bun run test` | `make test` |
| Run Rust tests only | `bun run test:rust` | `make test-rust` |
| Watch JS tests | `bun run test:watch` | `make test-watch` |
| Lint JS and Vue files | `bun run lint` | `make lint` |
| Lint Rust with Clippy | `bun run lint:rust` | `make lint-rust` |
| Typecheck Vue and TypeScript | `bun run typecheck` | `make typecheck` |
| Format Rust and JS files | `bun run format` | `make format` |
| Check formatting and lint | `bun run format:check` | `make format-check` |
| Clean build artifacts | - | `make clean` |

## Git hooks

This repository uses `lefthook`, installed automatically during `bun install` via `postinstall`.

The `pre-commit` hook triggers on staged changes:

- Formats and lints staged JS, TS, and Vue files with `eslint --fix`, then re-stages edits.
- Checks staged Rust files with `cargo fmt --all -- --check`.
- Scans staged changes with `gitleaks protect --staged --verbose` when `gitleaks` is installed. Run `brew install gitleaks` to enable local secret scanning, or commits skip this check with a notice.

The `pre-push` hook runs the typecheck commands, `vitest run`, and the format check directly from `node_modules/.bin` and cargo. Run `bun run lint:rust` and `bun run test:rust` on demand before pushing Rust changes, because `pre-push` omits them to keep pushes fast.

## Continuous integration

Pull requests and pushes to `main` run `.github/workflows/ci.yaml`. A `changes` job detects which paths changed and runs only the matching jobs: a lint job (Ubuntu) runs `eslint .` for any file ESLint reads, including docs and workflow files; the frontend job (Ubuntu) runs `vite build`, the `.auto-imports/` drift check, `bun run typecheck`, and `vitest run --coverage` for app-affecting paths; and the Rust job (macOS) runs `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, and `cargo test --workspace --locked` with `SQLX_OFFLINE=true` for Rust paths. A docs-only change therefore runs the lint job only. Jobs whose paths did not change are skipped, and a final `CI` gate job always reports (skipped counts as passed) so it can be required in branch protection. A weekly scheduled run executes everything plus the security-audit job. Node version comes from `.node-version`. Bun version comes from `.bun-version`. The Rust toolchain (channel, components, targets) comes from `rust-toolchain.toml`.
