# Ping · Rust subscription control

Read examples/upstream/README.md and the fetch and build helpers. From
the root of the Berth checkout on Linux run

    nix develop .#guestbook -c nu
    make fetch-ping

Review source/apps/freenet-ping including run-ping.mk, Cargo.lock and
contracts/ping/freenet.toml. Rust 1.100.1 with wasm32-unknown-unknown
is required for the tested build. If using rustup outside Nix the
upstream rust-toolchain.toml can download additional components.
Run make test-ping at the root after review. It runs two real clients
with explicit loopback endpoints, waits for both subscriptions and a
cross-client notification, then checks both fresh IDs via node-1 before
the one-minute TTL. This is a CLI application with no browser.

To keep the contract available for your own experiments run

    cd examples/upstream/ping
    berth trust
    berth up
    berth apps
    berth down

The helper runs the build commands from run-ping.mk directly to preserve
spaces in paths. It hands off raw Wasm, the serialized Ping options
and an empty ordered from map. The code hash comes from fdev inspect.
The example clients normally default to localhost:7509. See
tests/integration/upstream.py for explicit --host and per-client options.
