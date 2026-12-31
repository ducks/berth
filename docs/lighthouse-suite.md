# The Lighthouse Test · five projects

A fresh peer found and authenticated both bulletins after publisher loss in
five of five planned local trials. One KVM pair also delivered both links
through Tributary and fetched both articles through Everyware. Subsequent
runs exposed intermittent update timeouts. Read the
[research notes](research/lighthouse-suite/README.md) and
[measured report](research/lighthouse-suite/report.md) before interpreting a pass.

## Decision and scope

Keep the [fixed two-host control](lighthouse.md) intact. Its bounded worker
accepts one guestbook Wasm contract, a fixed state encoding and four named
peers. Website publication, River and long-lived API access require different
operations. This experiment uses a disposable local Berth project with
`up --network-only`, `exec`, scoped faults and `down --volumes`. It adds no
remote command protocol. In guest mode the NixOS test console provisions a
fresh pair. Only the application read crosses the VM boundary.

| Product and tested version | Input → output | Trust, owner and lifetime | Test |
|---|---|---|---|
| Berth 20261227.0.0 | manifest → private loopback and JSON diagnostics | supervisor owns managed peers for one trial | reciprocal graph and API refusal after crash |
| Yhteys 20261227.0.0 | feed example → fdev website, signed inventory, HTML | new publisher DID pinned before publication, short CLI calls | content-verified feed and byte equality over HTTP |
| Majakka 20261229.0.0 checkout | signed directory → exact contract plus path | separate signing fingerprint, v3 subscriber profile per reader | follow, fetch, preview, token apply, resolve, compare BLAKE3 |
| Tributary 20261229.0.0 | UTF-8 revision and destination → two PTYs | ephemeral private room, distinct River identities | recipient screen and exact author and body via riverctl JSON |
| Everyware 20261229.1 | Connect → HTTP entity over SSH | separate west client and temporary tunnel per revision | compare raw length and SHA-256 |

Freenet 1.0.0 and fdev 0.3.344 are the pinned Linux x86-64 binaries in
ci/baseline.json. The suite uses the website and River contracts shipped
with these tools. No guestbook Wasm is substituted. The separate control
builds wasm32-unknown-unknown. Use riverctl 0.2.38 with version checks off.
The older standalone Tributary lab pins a different Berth release. This
adapter invokes the checked-out TUI directly. See the
[fixture inventory](../experiments/lighthouse/fixture/README.md).

## Clean start

Use a disposable Linux development account with user, PID and network
namespaces enabled. Trust the local binaries, checkouts, test driver and
other users able to inspect the experiment's processes. Use no personal
profiles. For clean rebuilds use isolated build copies or existing binaries
at the revisions recorded in [the manifest](research/lighthouse-suite/guests/manifest.json).
Use checkout builds for Majakka with directory support.

    make release
    make lighthouse-suite-offline
    make lighthouse-suite-compare
    nix --extra-experimental-features 'nix-command flakes' develop .#lighthouse

Within that shell, these commands use sibling checkouts ../yhteys and
../majakka with target/debug binaries by default. Optional chat uses
../tributary and its target/py with pyte 0.8.2 and wcwidth, plus riverctl on
PATH. The guest path adds ../everyware/scripts/everyware, Nix and /dev/kvm.
Set YHTEYS_ROOT, MAJAKKA_ROOT, TRIBUTARY_ROOT, EVERYWARE_ROOT and corresponding
YHTEYS_BIN, MAJAKKA_BIN, TRIBUTARY_BIN or BERTH_BIN for other locations.
For example, from Berth with Rust and the sibling build prerequisites
installed, this builds from disposable copies without changing siblings.

    build=$(mktemp -d)
    for project in yhteys majakka tributary; do
      mkdir "$build/$project"
      git -C "../$project" archive HEAD | tar -x -C "$build/$project"
      (cd "$build/$project" && cargo build --locked) || exit 1
    done
    export YHTEYS_BIN="$build/yhteys/target/debug/yhteys"
    export MAJAKKA_BIN="$build/majakka/target/debug/majakka"
    export TRIBUTARY_BIN="$build/tributary/target/debug/tributary"

For chat without an existing target/py, point TRIBUTARY_ROOT to a
disposable Git checkout, then provision dependencies only in that copy.

    git clone --local ../tributary "$build/chat"
    export TRIBUTARY_ROOT="$build/chat"
    python3 -m pip install --target "$TRIBUTARY_ROOT/target/py" pyte==0.8.2

The binaries and fixture trees should correspond to the same revisions.
Checkout versions and input executable hashes are recorded separately.
NixOS relinks ELF loaders on private copies. The preflight also checks
headroom (1 GiB disk and 2 GiB available memory locally, 5 and 6 in guest
mode). The namespace probe is ephemeral. Run with a new output path.

    make lighthouse-suite-preflight
    make lighthouse-suite-local RUN_DIR="$PWD/target/first"
    make lighthouse-suite-report RUN_DIR="$PWD/target/first"
    make lighthouse-suite-down RUN_DIR="$PWD/target/first"
    make lighthouse-suite-local CASE=baseline RUN_DIR="$PWD/target/baseline"
    make lighthouse-suite-local TRIALS=5 RUN_DIR="$PWD/target/five"
    make lighthouse-suite-local CASE=chat RUN_DIR="$PWD/target/room"
    make lighthouse-suite-guests RUN_DIR="$PWD/target/pair"

Run VM drivers serially. Multiple concurrent Nix test drivers can contend
for virtual LAN resources. Only the guest pair uses SSH. A guest run never
falls back to local. The physical entry point returns blocked without
opening inventory or contacting machines.

    make lighthouse-suite-physical INVENTORY=/absolute/path/to/inventory.toml

Expect ready, unknown, pins, publish, warm, announce, discover, stop,
unreachable, survivor and cold receipts, then restore and a second cycle
including negative checks. Cleanup must say pass. A good local loss run
scores core 1/1 with no eligible suite runs. The guest pair also requires
chat and connect for both revisions. The Python entry point exits 1 on
failed assertions, 2 for blocked prerequisites or usage, 130 on cancellation.
GNU Make maps recipe failures to 2. A failure in any measured trial makes
the aggregate report command nonzero. Failures stay in the denominator.

## Observation boundaries

* One network namespace per run. Peer 1 is bootstrap R and warm W, 2 is P,
  3 hosts D, 4 is another survivor. T1 uses 4 and T2 uses 1. R's successful
  GET may itself seed a replica. No contract storage is inferred from edges.
  TCP 7501–7506 and UDP 31001–31006 are freshly scoped per lab.
* The controller supplies W with the live website address and publisher pin.
  It passes the resulting contract and resource path to D and chat. This is
  explicit orchestration. The projects do not automatically subscribe to
  each other. The controller also supplies the directory address and signer
  pin, plus publisher DID, to the independent cold path. No invitation, chat
  transcript, article contract, expected body or publisher tree goes to C.
* P's one-shot publishing clients have exited when Berth crashes node 2.
  Its API must refuse connections. D stays up. C5 for A and C6 for B
  start only after the crash in the loss case. Each has empty directories
  and a new Freenet transport key. A direct child bootstraps solely via
  R's public key. Each reader CLI runs under bubblewrap with its own profile,
  the executable and system libraries. The trusted adapter compares fetched
  bytes separately. Reader processes stop via direct child handles.
  A restart can report a departed C as an unmatched peer. We retain
  readiness_timeout and require reciprocal reachability among all four
  managed nodes before B. Only the signed application checks prove delivery.
* The article address and local bridge alias stay unchanged. Both the
  publisher and directory signer persist into B. A content pin would
  require a separate historical retrieval mechanism. There is no claim
  of historical A availability. The signed B inventory drops detour.html,
  whose direct GET must return 404. A quarantine verifies the real B tree
  before changing a byte or using the wrong signer. A loopback simulation
  challenges the subscriber with the captured signed A directory. Newer
  runs also replay the signed A feed to a copy of warm state. They require
  stale status with B still active. These replay receipts are simulated.
* riverctl creates a private Builders room and accepts a throwaway invitation.
  This build requires an argv invitation. Use only disposable, trusted
  environments with no untrusted process observers. The invite is never
  logged. Tributary sends and receives live. The message prefix identifies
  the revision. The exact suffix is checked in the independent River view.
  The room path proves transport. C uses only directory discovery.
* In guests, east holds the entire private ring. The controller gives west
  the public destination after discovery. East exposes only a readiness
  root and the exact GET via a short-lived adapter on 8123 and Berth
  loopback forward on 7509. West pins the SSH host key via console, uses
  an ephemeral restricted key and launches Everyware with local port 8511.
  A fresh HTTP client uses EVERYWARE_URL. It reads through warm W.
  No host dashboard, general Freenet API, public room or origin is exposed.

## Cases, recovery and evidence

Choose CASE=loss (default), baseline, chat, early, empty, directory,
partition or restart. Early announces first and crashes P immediately
after submission, before delivery confirmation. Empty probes the real
address on a standalone unconnected peer. Directory stops D instead of P
and checks cached resolution, direct access and a new subscription.
Partition isolates W with Berth's managed UDP cut during the B attempt,
samples stale bytes and heals after two seconds. Check dropped packets,
the post-heal update and final retrieval. Restart reopens the same C
storage after stopping that child. For cancellation and prolonged checks
use fresh output directories.

    make lighthouse-suite-cancel RUN_DIR="$PWD/target/cancel"
    make lighthouse-suite-local CASE=partition RUN_DIR="$PWD/target/cut"
    make lighthouse-suite-local CASE=restart RUN_DIR="$PWD/target/restart"

Only when authorized, launch separate independent cohorts using
`CASE=probed HOURS=24` and `CASE=untouched HOURS=24` with the local target.
Use 1–24 real hours. W reads hourly or first at the deadline after shutdown,
respectively. Peer maintenance, subscriptions and replication continue
in both. These foreground runs do not start an Everyware operator pilot.

A new directory and exclusive lease prevent overlapping ownership. On
Ctrl-C or TERM the controller attempts cleanup. After abrupt termination
use the original checkout and RUN_DIR with lighthouse-suite-down.
An active lease, wrong generation or changed directory identity blocks
cleanup. Preserve private/ in place when this happens. Do not reuse that
directory or signal saved PIDs. Inspect the manifest and labeled receipts,
then retry after the owner exits. Recovery never changes a failed verdict.
VM disks are temporary and discarded by the driver. If a VM is lost before
receipt collection, there is no guest pass. For diagnosis use, for example,

    make lighthouse-suite-report RUN_DIR=docs/research/lighthouse-suite/guests-2
    make lighthouse-suite-down RUN_DIR=docs/research/lighthouse-suite/guests-2

Share only validated manifest.json, events.json, results.json and report.md.
Never share private scratch, .lease, VM console logs or a raw run directory.
Manifest schema 1 records trial, mode, placements, run, tools and dirty flags.
Events are ordered stage receipts, with run and seq as their joint key.
Each UTC timestamp is descriptive. Elapsed and duration milliseconds are
monotonic at the controller. Deadlines bound calls, attempts count the
observed stage operation, excluding internal node retries. The last failed
probe time is unknown. Stage durations include setup and verification.
For partition, publication starts during the cut and its receipt duration
measures the remaining wait after heal. Results summarize observed checks.
[The validator](../experiments/lighthouse/evidence.py) defines field sets,
stage order and correlations. It detects inconsistency and missing evidence,
but cannot authenticate intentionally fabricated observation logs.

## Stop the publisher and the warm bootstrap

Use two new private labs. The closure and reopening each need a fresh
bootstrap outage. In dual-b the controller publishes and observes A and
then B under one identity before removing either peer. There is no restore
between revisions in this control.

    nix --extra-experimental-features 'nix-command flakes' develop .#lighthouse
    make lighthouse-suite-local CASE=dual-a RUN_DIR="$PWD/target/closure-outage"
    make lighthouse-suite-local CASE=dual-b RUN_DIR="$PWD/target/reopening-outage"
    make lighthouse-suite-report RUN_DIR="$PWD/target/reopening-outage"
    make lighthouse-suite-down RUN_DIR="$PWD/target/reopening-outage"

Nodes 1–3 are the ordinary managed W, P and D. The manifest's fourth
peer (`other`) joins node 1 as a second gateway before publication.
It has fresh storage, API 7504 and UDP 31004. A fixed helper under
`berth exec` holds this direct child while the controller's pipe is open.
The only readiness request to 4 is network diagnostics. No application GET
is issued through it before the outage.

The supervisor crashes 2 then 1 and waits for their processes. Before and
after the empty reader runs, the adapter requires connection refusal on
7501 and 7502 and live listeners on 7503 and 7504. It attaches through
the surviving node 3 to enter the same network namespace. C's only
bootstrap is the independent key and UDP port of 4. C gets the original
public trust inputs and discovers the article through the signed directory.
These single-outage cases score separately from the original two-revision
core and suite. See the [observations](research/lighthouse-dual/README.md).
