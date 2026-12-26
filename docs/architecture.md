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
   deadline. No ordinary operation publishes a contract.
5. Report readiness and require a client acknowledgment. EOF during startup
   triggers cleanup. The worker owns live Child handles and periodically
   reaps exits. Later commands use a local request and response, acquiring
   the supervisor's host PID through SO_PEERCRED for inspection only.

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
uses the original persistence policy. Recursive deletion has one fixed root
under .berth and does not follow symlinks. Owner, lock, lease and the last
supervisor diagnostic file can remain after deletion.

The next extension point is a stable upstream diagnostics API in freenet.rs.
Keep lifecycle commands independent of future application deployment.
