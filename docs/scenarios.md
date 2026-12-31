# Declarative integration tests

Run these commands from the checkout in a Linux development shell.

    make release
    target/release/berth --file examples/distributed/berth.toml test examples/distributed/recovery.toml --check
    target/release/berth --file examples/distributed/berth.toml test examples/distributed/recovery.toml
    make fixture
    target/release/berth --file tests/contract/berth.toml test tests/contract/disappearance.toml --junit > target/disappearance.xml

Use make test-scenarios for both cases, a deliberately wrong assertion,
two interruption tests and a simultaneous control project. See docs/faults.md
for Linux traffic control prerequisites. Building the counter needs the
wasm32-unknown-unknown target. Existing compiled contracts work without a compiler.

## What runs

The positional path is relative to your shell. Normal project discovery
and --file select the manifest. Berth validates the whole scenario and
manifest before launch. --check stops there, without probing binaries,
WASM behavior or kernel capabilities. Use trusted local fixtures and tools.

Every run uses a fresh directory under the system temporary directory,
a new private network and the manifest's name, node count and isolation.
The runner ignores persistence and runs no application builds, hooks,
previews or automatic deployments. It never attaches to the project's
existing lab. It reads the WASM you name from the project filesystem.
The lab shares the host filesystem. See docs/isolation.md.

## Format

Use a separate TOML file up to 1 MiB. Unknown fields are errors.
Use 1–128 ordered steps and integer node numbers starting at 1.

    schema_version = 1
    name = "peer-recovery"
    timeout_seconds = 30

    [[steps]]
    action = "loss"
    node = 2
    percent = 100

    [[steps]]
    action = "traffic"
    min_drops = 1

    [[steps]]
    action = "heal"

    [[steps]]
    action = "connected"

Names and contract aliases follow project naming rules. Optional
timeout_seconds defaults to 30 (1–300). It bounds each assertion's
observation window and the readiness wait on restart. An in-flight
diagnostic or shutdown can add time. Startup has its own 90 second
budget. PUT and UPDATE have an 18 second client limit each.

| action | Other fields | Evidence or effect |
| --- | --- | --- |
| partition | group = [1, 3] | Drop UDP across this cut in both directions |
| delay | node, ms (1–5000) | Delay peer traffic in both directions |
| loss | node, percent (1–100) | Random loss on the selected peer's links |
| traffic | min_drops and/or min_packets | Poll kernel counters since installation until all thresholds hold. Require a positive threshold |
| heal | none | Remove the active traffic rule |
| crash | node | Kill and reap a managed peer and verify absence |
| restart | node | Restart a running or crashed peer and wait for graph recovery |
| connected | none | Wait for the reciprocal diagnostic graph to connect |
| wait | ms (1–60000) | Hold the current conditions without asserting health |
| put | node, contract, code, state_hex, optional parameters_hex | Publish a raw state contract and bind a new alias to the public key |
| update | node, contract, state_hex | Submit a full state through this peer |
| converge | nodes, contract, expected_hex | Poll until a complete pass of GETs through all listed nodes returns exactly these bytes |

Heal between traffic faults and before a restart. Recover one crashed node
before crashing another. An assertion can fail even when the fault applied
correctly, for instance if no traffic crosses the cut. Diagnostics may
retain old neighbors. A connected graph alone cannot prove delivery.

Use a project-relative .wasm file up to 16 MiB with a WASM v1 header.
Avoid symlinks and parent traversal. Supply even-length hex strings
without prefixes. Parameters default to empty. Use unique, live reader
nodes and an alias introduced by an earlier put. Different aliases can
refer to the same upstream identity.

The counter scenario publishes 41, checks it through two peers, updates
to 42 and checks both readers again before and after the writer exits.
GET can route or use cached state. The successful assertion shows exact
bytes returned in one sequential pass. It cannot prove durable replication,
simultaneous global consensus or continued availability after that pass.

## CI and Rust

Use --json for one report, or --junit for XML. Both go to stdout.
Failures return nonzero. Parse errors go to stderr before any suite runs.
JSON schema_version 1 includes project, scenario, configured_nodes,
versions, passed, duration_ms and steps. Each step includes index (1-based),
action, status (passed, failed or skipped), duration_ms and human detail.
Startup and shutdown are separate cases. The first failure skips the
remaining scenario steps. Shutdown still runs. Keep an outer CI timeout.

    let report = berth::testkit::run(
        std::path::Path::new("target/release/berth"),
        std::path::Path::new("examples/distributed/berth.toml"),
        std::path::Path::new("examples/distributed/recovery.toml"),
    )?;
    assert!(report.passed, "{report:?}");

The helper returns a failed suite as data. Invalid input or missing
reports return an error. Ctrl-C and TERM request cancellation at the
next step or polling boundary. Even if the runner is killed, the scoped
supervisor exits when it detects pipe closure after any active request.
An uncatchable kill can leave the temporary directory. Confirm the lab
is stopped with berth ps there before removing that directory.

For pinned runtime checks, bounded jobs and sanitized artifacts see [downstream CI](ci.md).

For the separate fixed two-host Placeville scenario see [Lighthouse](lighthouse.md).

## Save a run

Add --bundle NEW_DIRECTORY to retain the inputs, report and stopped
volumes of a run, including failed assertions. Keep these private.
Use berth replay NEW_DIRECTORY to rerun the experiment on fresh peers.
See docs/snapshots.md for restore and security constraints.
