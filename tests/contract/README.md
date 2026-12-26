# One-byte monotone counter

This source-only fixture uses freenet-stdlib 0.12.4. It accepts one byte
and merges full states and deltas by maximum. The test changes A to B.

    cargo build --locked --release --target wasm32-unknown-unknown

From the repository root use make test-freenet to build, publish inside
a temporary private lab and compare the bytes from other peers. The fdev
commands are in docs/research/proof-of-concept.md. No public deployment
is needed. Keep the compiled module local.
