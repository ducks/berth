# fdev 0.3.344

Checked https://crates.io/crates/fdev with cargo search and inspected
https://github.com/freenet/freenet-core/tree/v1.0.0/crates/fdev/src .
The Linux musl binary in the 1.0.0 release identifies itself as 0.3.344.
The pairing matters because diagnostics uses the native protocol.

## CLI observations

* Ran fdev --version, --help, test --help, test network --help,
  wasm-runtime --help, diagnostics --help and execute help for put, get,
  update and put contract.
* Top-level commands were init, new, build, inspect, publish, query,
  diagnostics, wasm-runtime, execute, test, network-metrics-server,
  get-contract-id, verify-state, website and verify-merge. Build packages
  contracts/delegates. Inspect reads code properties. Website and publish
  modify state and are excluded from normal health checks.
* config.rs accepts config/data/log directories, MODE (local by default),
  WS_API_PORT (7509 by default), address and FREENET_NODE_URL. commands/v1.rs
  accepts a ws/wss URL or constructs the native contract command URL. Clear
  the environment to prevent redirection. Put global flags before the mode.
* In an empty namespace, fdev -p 7501 network diagnostics exited 1 with
  connection refused. fdev network diagnostics --port 7501 failed argument
  parsing. Against real nodes the former returned peer ID, role, listener,
  connection count, peer table and hosting metrics. diagnostics.rs sends a
  NodeDiagnostics query with detailed peer info and allows 30 seconds.
  Berth caps probes at two seconds and validates the table. There is no
  diagnostics JSON switch here. A truncated pipe to head caused an upstream
  broken-pipe panic in the lab. Capture output before parsing.
* execute offers put, get, update, subscribe and get-contract-id. Raw Wasm
  with the magic header worked for put. GET -o allows binary comparisons.
  CLI timeouts override FDEV_RESPONSE_TIMEOUT for the tested operations.
  See proof-of-concept.md for the actual operations.

## Integration choice

testing.rs uses SimNetwork with node/gateway counts, seed and fault
configuration. test single-process and test network (supervisor/peer modes)
are simulation runners. Help and source were inspected, not a complete
simulation run. wasm_runtime.rs has file/terminal I/O and an unimplemented
TUI error branch. It doesn't expose project recovery. The release crate is
a binary, with no src/lib.rs public API for these commands. Reuse the
executable as a short-lived WebSocket client and the source as a guide.
Keep the actual node long-running. A stable JSON response with explicit
peer keys and listeners would remove the table dependency.
