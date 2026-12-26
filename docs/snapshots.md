# Snapshots and experiment replay

**Keep every capture private.** These directories contain unencrypted node
identities, client files, possible signing keys and application data.
Use trusted projects, machines and local filesystems. Never attach a full
bundle to a public issue or publish it as a CI artifact.

## Move a stopped lab

Use the current checkout in a Linux development shell. From an existing
project with three nodes, choose a new destination in an existing directory.

    berth stop
    berth snapshot ../before-change
    berth verify ../before-change --json
    mkdir ../investigation
    cd ../investigation
    berth init --nodes 3
    berth restore ../before-change
    berth up --network-only
    berth peers
    berth down

A path argument is relative to the invoking shell. --file selects the
source project for snapshot or destination project for restore. Verify
and replay work outside a project. Each command supports --json.

Snapshot takes the lifecycle lock and refuses a running lab. It never
stops peers on its own. Stop any trusted tools writing to the lab first.
Use stop even if the manifest has persistent = false. Down can remove
ephemeral state. Older labs without version history need one start and
stop using this checkout before capture. Stay on this version afterward
because older releases may reject the added state metadata.

Restore requires an initialized, empty project with the same node count.
No force option exists. A stopped lab with existing volumes is occupied.
Use a separate directory for comparison. Restore leaves all peers stopped,
keeps the destination manifest and persistence policy, and imports no
build approvals. With persistent = false a later down removes the restored
copy. Removing the project volumes leaves the external snapshot alone.

Restore copies identities. Treat copies as the same principals, even in
independent network namespaces. Avoid using a clone as an independent
signer. Up regenerates addresses and configuration in the new location.
Use --network-only to avoid triggering application workflows.

## Reproduce a test

From the repository root in nix develop, using the checkout CLI:

    make release fixture
    target/release/berth --file tests/contract/berth.toml test tests/contract/disappearance.toml --bundle ../counter-run
    target/release/berth verify ../counter-run
    target/release/berth replay ../counter-run --json

Bundle capture copies the selected WASM inputs before launch and uses
those copies for the original run. It writes a normalized scenario.toml,
fixtures, network.toml and report.json, even for a failed assertion.
The exit code still reflects failure. A startup failure can yield a
replay-only bundle with has_state = false. Invalid plans, abrupt runner
death or a failed capture can prevent publication.

Compare report.json with the new report. Replay uses fresh identities
and follows the captured steps, including fault injection. --junit emits
the new suite. Scheduling, routing, random packet loss, keys and timing
can change. A different result is useful evidence. No original checkout,
build commands, Rust compiler or original lab are required for replay.

To examine the original run's data, use restore on the bundle in an empty
project. This gives the on-disk state after shutdown. In-flight messages,
running processes, packet queues, faults and memory are gone. Verify
contract state through peers after startup. A checksum alone cannot
establish database consistency, graph connectivity or replication.

## Format and recovery

Snapshot schema 1 stores snapshot.json and network.toml. Stateful captures
include node data, client homes and node-1 deployment records. They omit
generated configuration, runtime locks, startup logs, event logs, compiler
caches, previews, source files and build outputs outside the node tree.
Rebuild matching applications separately when needed. See
docs/decisions/0012-cold-snapshots.md for ownership and write ordering.

Verify checks the BLAKE3 inventory and structural requirements without
launching peers. JSON reports schema_version, berth, created_unix, versions,
project, nodes, files, bytes, digest, has_state and scenario_passed (null
for ordinary snapshots). File count and byte totals exclude snapshot.json.
The digest detects accidental changes. Anyone with write access can
recompute it. It provides no authentication or encryption.

Copy the complete directory including .gitignore, keeping directories
private (0700) and files owner-only (0600). Use the same x86_64 Linux
runtime pair. Stateful restore and replay compare the recorded Freenet
and fdev versions to the installed tools. No automatic downloads,
cross-version migration or cross-architecture guarantees are provided.

Never edit a capture during use. Use a fresh path after a failed restore.
If interrupted between publishing nodes and metadata, ordinary startup
refuses the orphaned directory. Preserve that project and retry with a
fresh one. After a hard kill, inspect any private .berth-capture-* staging
directory before discarding it. Treat partial captures as sensitive too.

Run make test-snapshots for real relocation and replay tests.
