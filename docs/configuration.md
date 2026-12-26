# Manifest schema 1

The nearest berth.toml in the current directory or its ancestors wins.
--file path/to/file.toml selects exactly that path relative to the current
directory. Symlinked manifests resolve to their canonical target. Its parent
owns .berth. Only one manifest can own a directory at once. Same-name
projects in separate directories are independent. Init writes in the current
directory or at --file, without searching ancestors or overwriting.

| Field | Type | Default | Constraint and meaning |
|---|---|---|---|
| schema_version | integer | required | exactly 1 |
| project.name | string | required | 1–63 lowercase ASCII letters, digits, underscores or hyphens. First character alphanumeric |
| network.nodes | integer | 5 | 2–16 inclusive, including one gateway |
| network.persistent | boolean | true | retain volumes on down |
| network.isolation | string | local | only local is accepted. Requires namespace isolation |

The network table is optional. Init derives a lowercase label from the
directory or accepts --name. Validation rejects unknown fields, invalid TOML,
bad types and unsupported versions. No includes, shell
expansion or environment interpolation. Resolved project and network values are compared with
the stored record. Reverting a change restores access. To replace the topology,
back up data while stopped and explicitly run berth down --volumes first.

Run berth schema > berth.schema.json to generate the Draft 2020-12 schema.
For Taplo, add the following to .taplo.toml beside the schema.

    [[rule]]
    include = ["**/berth.toml"]
    [rule.schema]
    path = "./berth.schema.json"

Use berth validate as the authoritative check. Run make schema-check after
changing the types.

## Developer command context

Use berth exec --node node-2 -- PROGRAM ARGS.
The default is node-1. All nodes share the same loopback network. The selected
node must be alive. The child inherits the caller's working directory,
standard streams, terminal and arguments verbatim after --. A pipeline in
your outer shell runs its other commands on the host. To run a pipeline
entirely inside, explicitly request a shell.

    berth exec -- sh -c 'ip addr | grep 127.0.0.1'
    berth exec --node node-3 -- fdev query

| Variable | Child value |
|---|---|
| BERTH_PROJECT, BERTH_PROJECT_ROOT | Declared name and absolute manifest directory |
| BERTH_RUNTIME | native |
| BERTH_NODE, BERTH_NODE_ID | Logical name and one-based number, e.g. node-3 and 3. The public Freenet peer ID is in peers --json |
| BERTH_API_ADDRESS, BERTH_API_PORT | 127.0.0.1 and private TCP port 7500 plus node number |
| MODE, WS_API_PORT | network and the selected port, understood by the pinned fdev |
| HOME | Private .berth/nodes/node-N/client under the project |

Only PATH, TERM, COLORTERM, LANG, LC_ALL, LC_CTYPE, NO_COLOR, TZ,
NIX_PROFILES and SSL_CERT_FILE are passed through when present. Use absolute
PATH entries. Child file creation uses umask 077. There is no implicit
shell expansion, credential forwarding or private key export. Trusted
programs can read host files. Use explicit arguments for additional settings.

## Optional applications (since 20261226.2.0)

Schema 1 adds an optional applications table. Older clients reject the
new field. Omit the table for unchanged network-only behavior. Use at most
32 apps with unique project-style names. TOML and dependency validation run
before execution. For example, from a parent with guestbook/ beside the
manifest, use the following in addition to schema_version and project.

    [applications.book]
    path = "guestbook"
    build = ["python3", "build.py"]
    watch = ["build.py", "contract", "web", "initial.bin", "parameters.bin", "preview.py"]
    depends_on = []

| Field | Value |
|---|---|
| path | Relative app directory under the manifest, default "." |
| build | Required nonempty array of strings. Program followed by exact arguments. Executes in path with the host environment and absolute BERTH_OUT |
| watch | Required nonempty array of files or directories under path. Include every input. Missing inputs fail builds and watch retries on recreation |
| review | Optional array of files also listed individually in watch. Default empty. Changes to these files require fresh approval, including during watch |
| depends_on | Ordered array of other app names, default empty. Unknown, repeated, self and cyclic edges fail |

Use plain relative paths without parent traversal, .git, .berth or symlinks.
Traversal skips target, dist, node_modules, __pycache__, .cache, .direnv,
.git, .berth, swap files and common backup suffixes. Keep other generated
output outside watched roots. Choose explicit roots if CARGO_TARGET_DIR
uses an unusual path. A build can be an intentional script. No command
string evaluation or implicit shell. Use absolute executable paths or PATH.

Review the whole checkout before berth trust. Interactive use also offers a
prompt. This authorizes future source edits under the same resolved application
configuration and canonical manifest path. Review changes before rebuilding.
A digest is kept under XDG_STATE_HOME/berth or HOME/.local/state/berth
outside the checkout. Use a fresh private XDG_STATE_HOME to isolate CI
approval. Remove the corresponding approval file to revoke. Noninteractive
execution requires prior approval. Passive commands never run builds.

build, deploy and watch accept an optional app name and include prerequisites
depth first, once, with alphabetical root order. Without a name they process
all apps. open requires a name with multiple apps. Up builds every time.
A failing build leaves the previous successful artifact set and deployment
for that app. Earlier apps may have succeeded. There is no multi-app rollback.
A new network stays running for diagnosis. Use down to close it.

## Adapt an existing project

1. Keep your upstream freenet.toml, source, lockfiles and packaging logic.
   Add a host build script that writes only finished files into BERTH_OUT.
   Copy raw contract.wasm, parameters.bin and initial.bin. Use empty binary
   files for empty values. Never publish from the host build.
2. For a preview, also supply index.html, any local assets and a trusted
   preview.py implementing the application-specific interface. See
   examples/guestbook/preview.py. Python runs with -I -B from the manifest
   directory. Its stdin is the listening socket. Arguments are host:port,
   verified key and deployment JSON path. Read build.revision from that
   record for each request and check build.files hashes under
   .berth/builds/REVISION. Restrict operations to the selected key, validate
   Host and Origin and keep CSP restrictive. Never proxy arbitrary API calls.
   For native delivery use the website layout below instead.
3. Declare all inputs, run berth build and inspect berth apps. Outputs are
   flat, up to 64 regular owned single-link files of at most 8 MiB each,
   using ASCII alphanumerics, dots, hyphens and underscores. Only initial
   state and parameters may be empty. Wasm structure and four contract
   function exports are checked. Freenet enforces actual ABI and state rules.
4. Run berth up --network-only and berth deploy. Read back through another
   peer before adding your UI. Apps using identical code and parameters
   share the same contract in one lab. Use distinct parameters for distinct
   datasets. A changed key under an existing name stops deployment.
   Restore the original toolchain and inputs or migrate in a separate lab.
   Editing initial.bin never overwrites established state.
5. Rebuild explicitly with berth build. To discard build history while
   stopped, move only the verified .berth/builds directory to a backup
   outside the checkout and rebuild. Keep node data, deployment records and
   shared Cargo targets. Old revisions otherwise accumulate locally.

## Native website handoff

A build may instead produce a directory BERTH_OUT/website with nonempty
UTF-8 index.html and regular single-link assets. Use relative asset URLs
or arrange a private base path as in examples/upstream/river. No links,
more than 16 path components, more than 1024 files or over 32 MiB total.
Only one sibling is permitted, an optional file named delegate containing
the fdev V1 packaged delegate (8 MiB maximum). Keep it outside the web
root. Never put secrets in assets. To combine a website with a state
contract use separate applications with depends_on. The guestbook native
example derives its state ID from the dependency's raw Wasm and parameters.

For web-container deployments node-2 owns the local fdev website signing
key named berth-APP. Protect .berth and keep the name stable. Losing the
key prevents updates. The reader is node-3 or node-1 for two peers.
A matching publish is reused. Different website contents can replace
the last recorded version under the same key. Conflicting contents or a
different delegate stop deployment. Stop and persistent down preserve
keys and application state. Down --volumes discards them.

Commands and the resolved application table already affect approval.
Use review for helper contents that cannot be represented by argv alone.
A reviewed script must be a regular file. Source edits, external tools,
package caches and environment variables remain trusted. Restart watch
after reapproval. Builds can access the host network. A failed build leaves
the verified deployment openable but requires a successful build before
deploy. Commands propagate direct host build exit codes.

apps --json keeps schema_version 1. Each row adds artifacts (local file
digests, with website representing the sorted asset map), build_incomplete,
delivery (kind), browser_location (intended host or lab, otherwise null),
independent_read (last verified artifact GET on a different peer, otherwise
null), browser_authority and browser_verified (null without application
evidence). These are historical, even while stopped. A frame check via
open --lab-browser --headless --json reports frame_loaded separately.
Listener still refers only to a host preview. No access URL or cookies
are returned for lab Firefox.

## berth top · since 20261226.3.0

    berth top [--theme dark|light|mono] [--ascii]
    berth top --once
    berth --file path/to/berth.toml top --once --json

The interactive command needs terminal input and output. Dark is the
default. The background is inherited. NO_COLOR selects monochrome.
Use --ascii for plain separators. Redirected input or output requires
--once or --json. Both are noninteractive and --json implies --once.
One valid snapshot exits 0 even for a stopped or partially observed lab.
Check state and sources in scripts. Missing or invalid manifests exit 1
with guidance on stderr. Argument errors exit 2.

|Keys|Effect|
|---|---|
|1–4, Tab|Overview, Nodes, Apps, Events|
|j/k or arrows, Enter|Move, open or close details. PgUp/PgDn scroll details|
|/ then Enter|Filter by source substring. Esc cancels, backs out or clears|
|f|Follow newest events after scrolling back|
|Space, r|Freeze or resume display, request a sample. Collection continues while frozen|
|?, q, Ctrl-C|Help, quit viewer, quit viewer|

At 60×16 use the individual lists. At 80×24 and above Overview includes
recent activity. Resize smaller windows to continue. The viewer reads
the manifest once. Reopen after changing project configuration.

### Snapshot schema 1

docs/reviews/top.json contains a complete one-shot capture with whitespace
added. Arrays preserve numeric node order, alphabetical app order and
ascending event time. Edges sort by name. Null and the text question mark
mean unknown or inapplicable. Zero is a measured count. Times are UTC.
No peer observation survives a failed sample as a current value.

* project and configured_nodes come from the manifest. project_id is the
  first 12 hex digits of SHA-256 of its canonical path. generation identifies
  the active lab using a digest of the boot ID, supervisor PID and
  start ticks and network namespace. Treat it as an opaque correlation ID.
* sampled_at_ms is Unix time at completion. duration_ms uses a monotonic
  clock. observed_at_ms is the supervisor's row timestamp. age_ms measures
  the interval to sample completion when the clocks agree. The viewer adds
  monotonic elapsed time and marks samples at least three seconds old STALE.
* state is absent, stopped, unavailable, running or degraded. A supervisor
  timeout is unavailable. Each node has name, role, process (running, exited,
  stopped or unknown), responsive, peer_id, error, reported and neighbors.
  A live child can fail its diagnostics. reported is the returned count,
  neighbors the outgoing observations matched by port and identity.
* reciprocal contains each mutual edge once. one_sided contains directed
  pairs. unmatched counts distinct graph anomalies. connected requires
  the existing conservative reciprocal graph check, including no unexpected
  peers. Missing diagnostics leave it null. Independently sampled rows may
  disagree. No live rows means no measured edges, regardless of gateway setup.
* applications contains name, built (last indexed digest), incomplete
  (marker), build and deploy (latest retained attempts). Attempt id is local
  to the writer journal. phase, started_ms, finished_ms, duration_ms, result
  (started, ok, failed), reason, exit_code, revision and generation describe
  that operation. Started means completion unrecorded. A host build may
  have no generation. A failed compile may have no revision. Failure
  categories are hints derived from bounded diagnostic prefixes.
* deployed ties key and revision to mode, writer, reader and verified_at_s
  (Unix seconds). pending is separate with no verification. browser_location
  means host for local-preview, lab for web-container and null otherwise.
  preview_listener records supervisor registration. available stays null.
  The observation reads metadata without hashing the artifact tree or
  fetching current state. Atomic files can describe different instants.
* events carry id, time_ms, severity, source and description. One job row
  advances from start to completion. Viewer-local IDs reset on reopening.
  Log counts are historical and stamped when collected. dropped_events
  combines journal and viewer evictions. skipped_bytes counts intentional
  log tail skips in this viewer generation. Neither measures message loss.
* sources maps checked operations to ok, inactive, failed or unavailable.
  A successful lookup can return no record. Unattempted sources may be
  absent. Existing ps, apps, watch and logs retain their own output schemas.
