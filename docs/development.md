# Development

Use x86_64 Linux with Rust stable, Cargo, rustfmt, Clippy, a linker and GNU
Make. The checked-in flake pins the full shell. From the checkout run

    nix develop
    make ci
    make test-freenet
    make release
    ./target/release/berth --help

## Release versioning

Use Python 3.11+ for DateVer checks. Cargo.toml records the version for
Cargo, the CLI and Nix. Use UTC and the daily Cargo mapping from
https://date-ver.com/ . Before preparing a new release, start from the last
published version and run `make datever` once. It increments the middle
number on the same UTC day or resets it to zero on a later date. It updates
Cargo.toml and refreshes Cargo.lock offline using the local Cargo cache.
It does not create a tag or publish. Review the diff, update CHANGELOG.md,
run `make ci` and `cargo publish --dry-run --locked`, then check that the
date still matches the UTC publication day. Use the exact Cargo version
prefixed with v for Git tags. A new day counts as a new Cargo major
version, so caret requirements stay on one day.

## Checks

The ordinary suite runs cargo test --workspace --locked, including compiled
CLI tests with a scrubbed environment. make test-unit and make test-integration
select the library and binary tests separately. make schema-check compares
generated JSON. make docs builds API docs. make dist creates a native CLI
tarball and checksum without the upstream runtime. make clean only runs
Cargo clean in the two workspaces. make install installs to Cargo's prefix.

Real tests require unprivileged user/network/PID namespaces, a usable procfs,
setsid, unshare, ip, Python 3.10+ with pidfd support, Freenet 1.0.0,
fdev 0.3.344 and the Rust wasm32-unknown-unknown target. Use default Cargo
target directories. The shell includes these dependencies on the tested
platform. The test command fails when prerequisites are missing. For an
alternate compiled CLI set BERTH_BIN to an absolute executable path before
running the Python scripts. Adapter injection assumes an unwrapped CLI.
The real suite exercises temporary two-, three- and five-node labs. Run it
on a host with capacity for eight concurrent nodes. Tests close environments
in finally blocks. An uncatchable kill of the entire runner can prevent
that cleanup. Preserve any surviving temp directory and use berth down there.

See src/lib.rs for module boundaries, tests/cli.rs for subprocess assertions,
tests/integration/real.py for scenarios A–H, failure.py for injected faults
and tests/contract for the Wasm fixture. Use -v for manifest discovery and
--json for inspections. logs emits JSON Lines with --json, by default the
last 100 lines per node from the newest main log (startup.log fallback).
It samples at most 1 MiB initially and splits long lines at 16 KiB. Follow
tracks inode changes and truncation. Rotation can lose final old lines.
Ctrl-C exits the follower. Diagnostic logs stay in the private node home.

Run make fmt and make ci before contributing. Run make test-freenet after
runtime changes. CI separates normal Cargo/Nix checks and manual real tests.
A v-prefixed tag creates a GitHub Actions artifact only. Review license
notices and verify real tests before any public distribution.

## Developer access checks

nix develop includes the wrapped berth and retains the existing PATH.
For in-progress edits use target/debug/berth after make build. make demo
builds the contract and runs the example in a temporary project.
make test-runtime adds signal, argument, environment, owner-loss and
cross-project relay checks. make test-freenet includes this suite and
the existing A–H and failure scenarios. CI's manual integration job runs
that target. make completions writes generated files to target/completions.
For Nushell, generate a file with berth completions nushell and source it
in a subsequent shell command.

## JSON contracts

Use --json for scripting. Logs emit one node and message object per line.
exec passes through arbitrary child output and exits with the program status
or 128 plus the terminating signal number. Other commands return 0 on
success, 1 on operational error and 2 on CLI syntax errors. Read status
for degradation. Diagnostic text is on stderr.

* config returns the resolved schema-1 manifest. ps retains status,
  supervisor_pid and nodes, adding versions and forwards. A version list
  describes tools checked at launch. It is empty when unavailable.
* inspect, peers and topology return schema_version 1, project, status,
  selected_node, nodes and network. The optional filter narrows nodes.
  The graph remains project-wide. Node fields include namespace_pid, api,
  udp, uptime_secs, observed_at_ms (Unix milliseconds), peer_id, peers
  (UDP ports), peer_ids (port to ID) and error. Null means unavailable.
  For exited nodes uptime_secs measures time since launch.
* network includes directed adjacency, reciprocal edges and components,
  missing nodes, unexpected diagnostics and asymmetric pairs. connected
  means full reciprocal reachability was established. Empty observations
  never verify connectivity. Diagrams show only reciprocal edges.
* inspect adds runtime with backend, isolation, berth version, versions,
  supervisor_pid, forwards, manifest and state paths, configured network,
  provisioned intent and metadata_error. Missing saved state is null.
* doctor returns schema_version 1, berth, ready and checks with name, ok
  and detail, even on a failed capability probe. It exits nonzero on failure.
  This replaces the initial bare string array.
* forward emits one registration object with numeric node, port and
  local_port. --list returns an array of those objects. --stop returns
  a status response. There is no persistent registration after shutdown.
