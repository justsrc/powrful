.PHONY: dev build preview test test-rust test-watch lint lint-rust typecheck format format-check tauri clean install

install:
	bun install

dev:
	bun run dev

build:
	bun run build

preview:
	bun run preview

tauri:
	bun run tauri

test:
	bun run test

test-rust:
	bun run test:rust

test-watch:
	bun run test:watch

lint:
	bun run lint

lint-rust:
	bun run lint:rust

typecheck:
	bun run typecheck

format:
	bun run format

format-check:
	bun run format:check

clean:
	rm -rf dist
	rm -rf coverage
	cargo clean
