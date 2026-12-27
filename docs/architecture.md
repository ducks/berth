# Architecture

The Cargo workspace builds a single library and a thin CLI. config handles
TOML and schema, state handles path ownership and locking, runtime coordinates
the supervisor, freenet owns flags, key derivation and diagnostics, and logs
reads scoped files. The contract has its own workspace and lockfile so the
node SDK stays out of ordinary builds.

```mermaid
flowchart LR
    C[CLI] -->|lock and intent| S[.berth]
    C -->|Unix socket| P
    subgraph Private PID and network namespaces
        P[Berth PID 1] --> G[Gateway]
        P --> R[Regular peers]
        P --> F[fdev diagnostics]
        R <-->|UDP| G
        F -->|WebSocket| R
        F -->|WebSocket| G
    end
```

## Start and observe

1. Canonicalize the manifest, check directory ownership and acquire the
   exclusive lifecycle lock. Compare versioned resolved intent. state.json
   is written via a synced temporary file, rename and parent directory sync.
2. Check the paired executables. Use setsid and unshare with --kill-child.
   The worker verifies its namespace before opening a private lease and
   control socket. The CLI holds the lock until startup returns.
3. Create private node homes, rebuild generated configuration, start the
   gateway and query it. Derive the bootstrap public key, then launch peers.
   Node N uses TCP 7500+N and UDP 31000+N inside its namespace. There is no
   host reserve-and-release race. A recognized startup address-in-use error
   permits one fresh namespace retry within the startup budget.
4. Run bounded fdev diagnostics in parallel. Match the listener, connection
   count and local addresses. Traverse reciprocal edges. Require every
   expected peer to be reachable. Retry observations to the readiness
   deadline. Network provisioning alone never publishes a contract.
5. Report readiness and require a client acknowledgment. EOF during startup
   triggers cleanup. The worker owns live Child handles and periodically
   reaps exits. Later commands use a local request and response, acquiring
   the supervisor's host PID through SO_PEERCRED for live verification.

## Lifecycle

Absent means no saved network. Starting and stopping are exclusive
operations. Running and degraded are live observations. A missing diagnostic
can be transient. Stopped means saved intent with no held lease, including
after a crash or failed startup. ps reports errors for unreadable idle
metadata. There is no stored assertion that a node is live. Up is idempotent
for a healthy graph, rejects drift and reports degradation. Start aliases up.
Full restart stops then starts, even from stopped. Node restart replaces only
that child and waits for the graph again. Its failure can leave a degraded
environment available for diagnosis.

SIGTERM goes only to unreaped direct children. Forced kill follows the
shared grace deadline (8 seconds by default, configurable on stop and down).
Grace and rollback are additional to readiness time. A dead namespace init
causes Linux to remove the namespace processes. Stop remains usable with a
malformed manifest or corrupt state record if ownership is intact. Down
uses the saved persistence policy with the checks below. Recursive deletion has one fixed root
under .berth and does not follow symlinks. Owner, lock, lease and the last
supervisor diagnostic file can remain after deletion.

The next extension point is a stable upstream diagnostics API in freenet.rs.
The network runtime only compares network and project intent.

## Developer access

ADR 0007 extends the existing PID 1. A second exclusive lock on owner backs
up the lease. The CLI checks the UID, project cwd, supervisor argument,
PID 1 status, marker or lease device and inode, and distinct namespace
identities. It obtains a pidfd from the connected Unix peer before requesting
attachment. The kernel references the live process across namespace entry.
No PID copied from an earlier status report authorizes a later operation.

access.rs owns trusted child execution, signal forwarding and the bounded
foreground TCP relay. The lifecycle lock covers entry and setup, then releases
so stop can proceed. PID 1 reaps orphaned grandchildren between requests.
graph.rs interprets one batch of fdev observations for readiness, tables
and diagram exports. Only reciprocal, ID-matched edges join components.
A one-sided edge can coexist with another verified path. Unknown peers or
missing responses prevent readiness. Independent probes are not atomic.

The CLI's automatic ephemeral cleanup now checks current intent against the
saved policy. Unexpected files at the nodes or node-home level, hard links,
symlinks and nonprivate directories stop cleanup. Project volumes include
client homes. The CLI supplies no browser credentials and never builds or
deploys applications as part of access.

## Applications

ADR 0008 keeps the orchestrator independent of the example. src/apps/build.rs
hashes sorted declared paths, contents and executable configuration.
Version 1 build records include dependency record hashes, available tool
versions, per-file SHA-256 and an output revision. A private stage under
.berth/builds is renamed before replacing APP.json. Each host build has a
15 minute deadline and separate process group. SIGINT and SIGTERM cancel
the group while its leader remains an owned, unreaped child. Scripts must
run synchronously and avoid starting detached services.

src/apps/mod.rs takes apps.lock per batch. It drops the lifecycle lock
during builds and private client operations, reacquiring it around checks
and promotion. Watch polls content every 250 ms, coalesces saves after
300 ms of quiet and compares against the pre-build observation on return.
It keeps one active batch. Edits during a build cause stale input rejection
and a subsequent pass. The lock is free between batches. Stop cancels
work when the original namespace disappears. A watcher never calls up.
Budgets of 40 seconds or longer reserve half the startup time for one
fresh bootstrap if the peer graph times out. Both attempts need full
diagnostics. Rejection by a relay can stall an otherwise live lab.

src/apps/deploy.rs calls the same binary's exec with the expected network
namespace identity. exec checks the live owner under the project lock
before attachment. Only fixed fdev operations enter this path. The
project supplies artifacts, never an endpoint. Derive the identifier,
check launch metadata and graph, GET on node-2 and require explicit
absence on two peers before a new PUT. Require a matching initial GET
even when PUT returns an error. Existing deployments require successful
read-back. The verifier uses node-3 or node-1 on two-node networks.
A concurrent update can cause a comparison failure. Retry after convergence.

A version 1 pending record precedes PUT. Last verified deployment JSON
under .berth/nodes/node-1/apps is replaced only after confirmation and
input revalidation. It binds a build to the persistent gateway public
identity, key, client roles, runtime versions and verification time.
Journal and deployment follow node data on volume deletion. Build history
and trust outlive the network. Application edits do not alter state.json.

src/preview.rs transfers a bound listener via the local control socket.
PID 1 launches a direct child in the lab. A new preview requires an HTTP
probe and an acknowledgement within seven seconds. Aborted handshakes
are reaped. Stop closes listeners before draining nodes. A full restart
requires a new open. The lab can be running without a deployed contract,
and a verified contract can have no browser UI. No runtime health field
asserts that a browser has interacted with the application.

## Private web applications

ADR 0009 adds a second artifact shape to the existing build and deployment
journal. The website module walks the staged tree, validates the retrieved
fdev container and hashes each asset. It never unpacks a remote path onto
disk. The deployment client uses node-2's persistent client home and the
same session guard as contract publishing. A website's signing key is
independent of its asset digest. An incomplete marker gates deployment
until a successful build commits its metadata. The previous deployment
remains usable.

Lab Firefox runs in a foreground exec session. The application lock
protects selection and verification, then releases before browsing so
watch can update a website. Neither the existing PID 1 protocol nor the
preview listener is involved in serving native assets. The browser reads
from the real node. Browser actions and app-specific assertions belong in
the example tests.

## Passive observation

src/top/mod.rs projects one Snapshot for the terminal and both one-shot
formats. It bypasses lifecycle acquisition, automatic trust and artifact
revalidation. The nonblocking client in runtime.rs authenticates the same
supervisor as other commands and submits one Inspect. Graph interprets
the resulting peer diagnostics for all views. Log cursors stay inside
the viewer. A scoped collector exchanges a latest value and one pending
refresh with the terminal thread. The terminal guard restores the screen
on return or unwind. The supervisor owns and reaps diagnostic children.

Host build and deploy writers already serialize through apps.lock.
src/apps/activity.rs atomically replaces .berth/builds/activity-v1 at
attempt boundaries. That journal is optional, separate from publication
records and never used for a lifecycle decision. Output is forwarded to
the original diagnostic stream while classifying a small set of compiler
errors. No application arguments or output are persisted there.

## Snapshots and reproduction

src/snapshot.rs copies stopped volumes under the project lock and publishes
a private directory with a content inventory. state.json records the paired
runtime versions on launch. src/testkit stages scenario inputs and reuses
the disposable supervisor for replay. See docs/snapshots.md and
docs/decisions/0012-cold-snapshots.md.

## Offline project creation

The CLI selects an entry in src/templates.rs and validates a plan with
the existing manifest rules. The catalog defines supported names for
shell completion, discovery and doctor checks. New writes fixed relative
paths to a temporary sibling and uses Linux no-replace rename to publish
the complete tree. A destination appearing after planning wins the race.
Generated applications use ordinary build approvals and require review
again after changes to scripts, contract manifests or lockfiles. Creation
never allocates lab state. See docs/templates.md.

## Measurement

Following ADR 0013, src/bench.rs stages one workload with testkit and runs independent
disposable trials sequentially. A readiness callback samples authenticated
node processes. The ordinary scenario path skips this sample. The CLI
launches its own benchmark subcommand in a separate process per matrix
cell so selecting tools never mutates the parent's PATH. No extra
supervisor persists between trials. See benchmarks.md for metric scope.
