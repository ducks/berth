.DEFAULT_GOAL := help
CARGO ?= cargo
NIX ?= nix --extra-experimental-features 'nix-command flakes'
.PHONY: datever datever-check help build release run check fmt fmt-check lint test test-unit test-integration test-freenet docs install clean ci schema schema-check nix-check dist

help: ## Show available targets
	@awk -F ':.*## ' '/^[a-z -]+:.*## / {printf "  %-20s %s\n", $$1, $$2}' Makefile
build: ## Build debug CLI
	$(CARGO) build --workspace --locked
release: ## Build optimized CLI
	$(CARGO) build --workspace --release --locked
run: ## Run the CLI with ARGS
	$(CARGO) run --locked -- $(ARGS)
check: ## Type check workspace
	$(CARGO) check --workspace --locked
fmt: ## Format CLI and contract
	$(CARGO) fmt --all
	$(CARGO) fmt --manifest-path tests/contract/Cargo.toml
	$(CARGO) fmt --manifest-path examples/guestbook/contract/Cargo.toml
fmt-check: ## Check formatting
	$(CARGO) fmt --all -- --check
	$(CARGO) fmt --manifest-path tests/contract/Cargo.toml -- --check
	$(CARGO) fmt --manifest-path examples/guestbook/contract/Cargo.toml -- --check
lint: ## Deny Clippy warnings
	$(CARGO) clippy --locked --workspace --all-targets -- -D warnings
test: ## Run ordinary Rust tests, including doctests
	$(CARGO) test --workspace --locked
test-unit: ## Test library
	$(CARGO) test --lib --locked
test-integration: ## Exercise compiled CLI without Freenet
	$(CARGO) test --test cli --locked
.PHONY: fixture test-runtime demo completions
fixture: build ## Compile the real contract fixture
	$(CARGO) build --locked --release --manifest-path tests/contract/Cargo.toml --target wasm32-unknown-unknown
test-runtime: fixture ## Exercise real namespace entry, forwarding and contract propagation
	python3 -E tests/integration/developer.py
demo: fixture ## Demonstrate a disposable five-node developer workflow
	python3 -E tests/integration/developer.py --demo
completions: build ## Generate Bash, Zsh, Fish and Nushell completions in target
	mkdir -p target/completions
	for shell in bash zsh fish nushell; do target/debug/berth completions $$shell > target/completions/berth.$$shell || exit 1; done
test-freenet: test-runtime ## Require Linux namespaces, paired binaries, Python and Wasm
	python3 -E tests/integration/real.py
	python3 -E tests/integration/failure.py
docs: ## Generate Rust documentation
	$(CARGO) doc --locked --workspace --no-deps
install: ## Install the CLI locally via Cargo
	$(CARGO) install --locked --path .
clean: ## Remove Cargo build artifacts only
	$(CARGO) clean
	$(CARGO) clean --manifest-path tests/contract/Cargo.toml
schema: ## Refresh manifest JSON Schema
	$(CARGO) run --locked --quiet -- schema > berth.schema.json
schema-check: ## Compare generated schema to tracked schema
	$(CARGO) run --locked --quiet -- schema | diff -u berth.schema.json -
nix-check: ## Verify the Linux flake
	$(NIX) flake check
datever: ## Advance the Cargo version to the next daily DateVer release (UTC)
	python3 scripts/datever.py --next
	$(CARGO) metadata --format-version 1 --offline > /dev/null
datever-check: ## Check the current release date and Cargo version format
	python3 scripts/datever.py
ci: lighthouse-suite-offline test-lighthouse-portable test-ci-portable test-duck-portable datever-check fmt-check lint check build test docs schema-check ## Run standard CI
dist: release ## Package CLI and checksum
	mkdir -p dist
	tar -czf dist/berth-x86_64-linux.tar.gz LICENSE -C target/release berth
	cd dist && sha256sum berth-x86_64-linux.tar.gz > SHA256SUMS

.PHONY: site-assets site-build site-dev site-test
site-assets: ## Regenerate the two harbor cutouts from private originals
	cd site && node extract.mjs
site-build: ## Build the static site in site/dist
	npm --prefix site run build
site-dev: site-build ## Preview on loopback
	python3 -m http.server 4173 --bind 127.0.0.1 --directory site/dist
site-test: site-build ## Check the site and capture responsive proofs
	npm --prefix site test

.PHONY: test-apps demo-guestbook test-guestbook
test-apps: ## Portable CLI application tests and native guestbook contract tests
	$(CARGO) test --locked --test applications
	$(CARGO) test --locked --manifest-path examples/guestbook/contract/Cargo.toml
test-guestbook: release ## Require real Freenet, Wasm, Chromium and Firefox
	timeout -k 30s 480s node tests/integration/guestbook.mjs
demo-guestbook: test-guestbook ## Run the disposable browser demo and save before/after screenshots
	@echo 'See target/guestbook/before.png and target/guestbook/after.png'

.PHONY: fetch-ping fetch-raven fetch-river test-ping test-raven test-river test-native test-website test-compatibility
fetch-ping fetch-raven fetch-river: ## Fetch pinned Git source for review (network, no install)
	python3 examples/upstream/fetch.py $(@:fetch-%=%)

test-ping test-raven test-river test-native: release ## Require reviewed fetch, Wasm, fdev and example tools (see examples/upstream)
	timeout -k 40s 1400s python3 tests/integration/upstream.py $(@:test-%=%)

test-website: release ## Real website recovery, independent projects and Firefox cleanup
	timeout -k 40s 360s python3 tests/integration/website.py

test-compatibility: test-website test-freenet test-guestbook test-ping test-raven test-native ## Core real suite, River experiment separate

.PHONY: test-top measure-top
test-top: release ## Observe two real labs and verify PTY recovery
	timeout -k 40s 240s python3 -E tests/integration/top.py
measure-top: release ## Compare a minute without and with the dashboard
	timeout -k 40s 400s python3 -E tests/integration/top.py --measure

.PHONY: test-faults
test-faults: release ## Require real peer UDP faults, crash, isolation and recovery
	timeout -k 40s 300s python3 -E tests/integration/faults.py

.PHONY: test-scenarios
test-scenarios: release fixture ## Run real disposable scenarios, assertions and interruption tests
	timeout -k 40s 600s python3 -E tests/integration/scenarios.py

.PHONY: test-snapshots
test-snapshots: release fixture ## Restore real contracts and replay passing and failing bundles
	timeout -k 40s 600s python3 -E tests/integration/snapshots.py

.PHONY: test-templates
test-templates: release ## Exercise guided setup, real template labs, contract reads and preview
	timeout -k 40s 900s python3 -E tests/integration/templates.py

.PHONY: bench compat test-benchmarks test-nixos
bench: release ## Measure three five-peer disposable trials with example limits
	target/release/berth --file examples/distributed/berth.toml bench --budget examples/distributed/budget.toml
compat: release ## Check installed Freenet and fdev together on three and five peers
	target/release/berth compat
test-benchmarks: release fixture ## Require real benchmark and compatibility checks
	timeout -k 40s 900s python3 -E tests/integration/benchmarks.py
test-nixos: ## Exercise the packaged CLI as a regular user in a NixOS VM (KVM)
	$(NIX) build --no-link -L .#nixos-test

.PHONY: test-experiments test-duck-portable lost-duck
test-experiments: release ## Run the private matrix, check cancellation, deadline and control lab
	timeout -k 60s 900s python3 -E tests/integration/experiments.py
test-duck-portable: ## Exercise adapter error paths without River
	python3 -B tests/integration/duck_portable.py
lost-duck: export ARCHIVE := $(value ARCHIVE)
lost-duck: export RIVERCTL := $(value RIVERCTL)
lost-duck: export APPROVE := $(value APPROVE)
lost-duck: export OUTPUT := $(value OUTPUT)
lost-duck: ## Review or run the private recovery drill with ARCHIVE, RIVERCTL, APPROVE and OUTPUT
	@set -eu; set -- "$${ARCHIVE:?Set ARCHIVE to a trusted Tributary candidate. See examples/lost-duck/README.md}"; \
	if [ -n "$$RIVERCTL" ]; then set -- "$$@" --riverctl "$$RIVERCTL"; fi; \
	if [ -n "$$APPROVE" ]; then set -- "$$@" --approve "$$APPROVE" --output "$${OUTPUT:?Set OUTPUT to a new directory}"; fi; \
	python3 -B examples/lost-duck/run.py "$$@"

.PHONY: test-ci-portable test-consumer
test-ci-portable: ## Check CI redaction, pinning and ownership offline
	python3 -I tests/ci_portable.py
test-consumer: release fixture ## Exercise the downstream CI entry point on real peers
	timeout -k 60s 600s python3 -I tests/integration/consumer.py

.PHONY: test-lighthouse-portable lighthouse-fixture test-lighthouse
test-lighthouse-portable: ## Validate placement and simulated diagnostics without SSH
	python3 -I tests/lighthouse_portable.py
lighthouse-fixture: ## Build the synthetic Placeville bulletin contract
	$(CARGO) build --locked --release --manifest-path examples/guestbook/contract/Cargo.toml --target wasm32-unknown-unknown
test-lighthouse: release lighthouse-fixture ## Run two disposable NixOS guests over SSH (KVM)
	driver=$$($(NIX) build --no-link --print-out-paths .\#lighthouse-driver) && \
	python3 -I tests/integration/lighthouse_driver.py "$$driver" target/release/berth

SUITE := python3 -I experiments/lighthouse/suite.py
.PHONY: lighthouse-suite-preflight lighthouse-suite-compare lighthouse-suite-offline lighthouse-suite-local lighthouse-suite-guests lighthouse-suite-physical lighthouse-suite-report lighthouse-suite-down
lighthouse-suite-preflight: ## Inspect local Lighthouse dependencies and optional stages
	$(SUITE) preflight
lighthouse-suite-compare: ## Inventory the five read-only Placeville fixture sets
	@python3 -I experiments/lighthouse/compare.py
lighthouse-suite-offline: ## Check receipt validation without siblings, sockets or KVM
	python3 -I experiments/lighthouse/test_suite.py
lighthouse-suite-local: ## Run a private trial (CASE=loss TRIALS=1 RUN_DIR=new-directory)
	$(SUITE) local
lighthouse-suite-guests: ## Run all five tools in a disposable KVM guest pair
	driver=$$($(NIX) build --no-link --print-out-paths .\#lighthouse-suite-driver) && \
	SUITE_DRIVER="$$driver" $(SUITE) guests
lighthouse-suite-physical: ## Explain the blocked physical suite without contacting hosts
	$(SUITE) physical
lighthouse-suite-report: ## Validate and summarize RUN_DIR offline
	$(SUITE) report
lighthouse-suite-down: ## Reconcile an interrupted local suite in RUN_DIR
	$(SUITE) down
.PHONY: lighthouse-suite-cancel
lighthouse-suite-cancel: ## Cancel an owned child alongside another trial (new RUN_DIR)
	python3 -I experiments/lighthouse/cancel.py
