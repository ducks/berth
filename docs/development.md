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

## Application checks

make test-apps runs compiled CLI fixtures and the native Placeville merge
tests independently of Freenet. make ci also covers the CLI fixtures.
Use nix develop .#guestbook -c make test-guestbook for real Chromium,
Firefox and two concurrent private networks. make demo-guestbook runs
the same test and reports the screenshot locations. The shell pins a
matching Playwright driver and browsers. Outside Nix use npm ci --prefix
site, then run npx playwright install chromium firefox inside site.
Initial toolchain and Cargo dependency provisioning can require Internet.
Runtime and example tools are separate from the ordinary CLI package.
The manual integration workflow fails on missing capabilities. Run
berth doctor to distinguish namespace denial from application failures.

### JSON additions

apps --json returns schema_version 1, network (observed status), and
applications in name order. Each item has app, built and deployed revision
digests, inputs_match (direct declared inputs), key, kind, writer, reader,
verified_at (Unix seconds), pending and listener. Unknown values are null.
A listener means a managed child at observation time. Verification is
historical. open --json --print-url returns schema_version, kind and url.
up for app projects retains network fields and adds schema_version and
events. build and deploy return schema_version and events. watch --json
streams one JSON object per completed stage with schema_version, app,
operation, result, duration_ms and id (revision or key, null on failure).
Build output and error details go to stderr. Preflight errors may have no
stdout. Always check exit status. Never put secrets into manifest argv.

## Upstream compatibility

Use nix develop .#guestbook -c nu from the checkout. It adds Git, xxd,
b3sum, Node, npm and a Playwright driver and browsers. Before each fetch
review examples/upstream/fetch.py and the example's manifest. Fetches
access GitHub but never install or run project code.

    make fetch-ping fetch-raven
    # Inspect both source trees, sidecars and their dependencies first.
    make test-compatibility

This includes test-website, test-freenet, test-guestbook, test-ping, test-raven and
test-native. Run them individually to isolate failures. Each upstream
test clones the reviewed revision into a fresh directory with spaces and
uses a temporary approval store. Build tools use the host network and
caches. Keep multiple GiB free under TMPDIR. A missing checkout or
capability fails the selected suite. Avoid replacing the test executable
during a run. Set BERTH_BIN to an absolute stable binary for experiments.

Run make fetch-river separately. Inspect the source, provision dx as
described in examples/upstream/river/README.md and run make test-river.
The Dioxus toolchain is separate from the flake. See
docs/reviews/milestone-2.5.md for results and limitations.

## Dashboard tests

Run make ci for model, cursor, terminal backend, journal and executable
tests. They require no Freenet runtime, browser or namespace privileges.
A Linux PTY, Python 3.11+ and the usual runtime are needed for make test-top.
It starts disposable labs, exercises resize, interruption, a stalled request
and lifecycle recovery, and checks termios and peer isolation. The real
integration workflow runs it separately. make measure-top adds a minute
each with and without the observer. See docs/reviews/milestone-3.md.

make test-raven checks the snapshot during a broken watch rebuild and
after repair. make test-river checks that the snapshot excludes both
test participants and the generated message. These require the reviewed
sources and application toolchains described above. Tests clean up their
own labs. Keep the original checkout separate from test work directories.

## Project templates

src/templates.rs owns the catalog and file plans. src/onboarding.rs
handles terminal, JSON and preview output. Keep approval and execution
out of generation. Reuse the locked examples. The relative links under
templates/ allow Cargo to package files from nested Rust workspaces as
ordinary source assets. Check cargo package --list and build the package
after changing them. Never include build outputs, local keys or node data.

Run make test-templates for the guided terminal and all four real examples.
Make test-guestbook also tests the generated guestbook alongside the
repository example using actual browsers. See docs/templates.md.

## Benchmark checks

Use make bench in a project or make compat for a real runtime sweep.
Run make test-benchmarks with the same prerequisites as test-freenet.
It keeps a control network running while testing disposable workloads,
failure reports and mixed runtime selections. Use make test-nixos on a
KVM-capable Nix builder. See benchmarks.md and compatibility.md.
