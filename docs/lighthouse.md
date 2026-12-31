# Lighthouse · One private scenario on two Linux hosts

See [the Lighthouse suite](lighthouse-suite.md) for the five-project website experiment and measured results.

Run the synthetic Placeville bridge bulletin against two machines you own.
This opt-in command has one fixed four-peer protocol. Existing berth.toml,
local scenarios and local persistent volumes are independent. See the
[decision](decisions/0016-two-host.md) and [test results](reviews/lighthouse.md).

## Clean start with two disposable guests

On x86_64 Linux, use Nix with flakes, writable /dev/kvm, Make, Python 3.11+,
Rust with wasm32-unknown-unknown and sufficient disk for NixOS and Cargo.
The two VMs each have 2 vCPUs and 2 GiB RAM. From the checkout root run

    make test-lighthouse-portable
    make test-lighthouse

The first command checks fixtures and simulated diagnostics offline.
The second builds the CLI, the existing guestbook Wasm and a NixOS test
driver. It boots east and west with fresh disks, generates temporary SSH
credentials in the guests and installs their host keys from the VM consoles.
East also runs the controller. Look for LIGHTHOUSE lines in the driver log.
Both positive reports should pass. The negative cases must fail for the
expected reasons. The driver destroys the guests. Treat the full driver log
as private. On GitHub, the manual Real Freenet workflow offers a lighthouse
checkbox for a KVM-capable runner.

## Operator-managed machines

Both SSH aliases must identify distinct Linux kernels. Use a dedicated
unprivileged account with a private writable home on a local filesystem
supporting flock. Supply the same checkout and CLI version on both, Python
3.11+, iproute2, util-linux with unshare --kill-child and unprivileged user,
network, PID and mount namespaces. Each run compares both executable hashes
to [the pinned pair](../ci/baseline.json) before doctor runs. Install the
locked package on each machine with the following command from this checkout.

    nix profile install .

Make sure the noninteractive SSH PATH includes the installed berth and that
the controller has OpenSSH. Use trusted SSH configuration, direct aliases,
independently verified known_hosts entries and noninteractive authentication.
Keep host key checking enabled. No ssh-keyscan trust shortcut, port forward,
sudo, route change or persistent Berth service is needed. Check each login.

    ssh -oBatchMode=yes -oStrictHostKeyChecking=yes east berth --version
    ssh -oBatchMode=yes -oStrictHostKeyChecking=yes west berth --version

Use the reviewed [inventory](../examples/lighthouse/inventory.toml), replacing
only the aliases as needed. On the controller run

    make release lighthouse-fixture
    target/release/berth lighthouse plan examples/lighthouse/inventory.toml
    target/release/berth lighthouse run examples/lighthouse/inventory.toml --wasm examples/guestbook/contract/target/wasm32-unknown-unknown/release/placeville.wasm --output target/bulletin
    target/release/berth lighthouse status target/bulletin/receipt.json
    target/release/berth lighthouse down target/bulletin/receipt.json

Plan is offline. It lists placement, private endpoints, node ceilings,
scratch reservations and the exact scope of cleanup. Each run requires a
new output directory. For the interruption repeat, run

    sed -e 's/partition_ms = 0/partition_ms = 3500/' -e 's/delay_ms = 0/delay_ms = 2/' examples/lighthouse/inventory.toml > target/cut.toml
    target/release/berth lighthouse run target/cut.toml --wasm examples/guestbook/contract/target/wasm32-unknown-unknown/release/placeville.wasm --output target/cut

Schema 1 requires every field in the example. Use two distinct lower-case
SSH aliases and assign 1–4 exactly once. Put 2 and 4 opposite 3. Node 1
is the gateway. max_nodes is a per-host, per-run ceiling of 1–3 including
the late reader. Reserve at least 128 MiB per assigned node, up to 65536
MiB per host. Workers check free space at admission and stop on sampled
scratch overrun. This does not preallocate blocks, impose a kernel quota or
coordinate independent runs. Budget separately for concurrent jobs.

The controller uses one monotonic 30–600 second deadline, 40 seconds per
diagnostic graph and 30 seconds per GET assertion. Individual SSH connects
have a six-second timeout. Allow another 90 seconds for cancellation and
reconciliation. delay_ms (0–250) applies per direction on the SSH relay.
partition_ms (0–10000) discards peer datagrams after the publisher exits.
A requested partition needs observed drops. SSH management remains live.

## Evidence and handoff

The gateway and replica must have a reciprocal diagnostic edge before the
publisher starts and again before publishing. The controller sends the
reviewed Wasm to node 2 only, PUTs A and verifies a complete GET through
node 3. UPDATE B must produce the exact expected bytes through 3. PID 1
then kills and reaps only its own publisher child. After optional link loss
and healing, 3 must return B again. Node 4 starts for the first time with
empty storage and must independently return B. A stale diagnostic reference
to the confirmed dead publisher is excluded by its recorded identity.
A GET may route or use a cache. This does not identify the serving replica,
prove durable storage or verify any external publication.

Only export the reports subdirectory. report.json contains the public
contract destination returned by fdev, Wasm and observed state SHA-256,
version pins, placement, ordered events, reciprocal edges, deadline, drop
counts, failure phase and per-host cleanup. Sequence and elapsed_ms are
from the controller. junit.xml contains one scenario result. Never upload
the receipt, SSH logs, node volumes, raw frames or snapshots. The
[handoff](../examples/lighthouse/README.md) explains exact content encoding.

## Recovery

SIGINT or TERM requests teardown. SSH loss fails the run. The controller
closes both streams and reconnects independently. The kernel tears down
each island on PID 1 exit. A worker also has a timeout of the scenario
budget plus 20 seconds. Keep the private receipt until both hosts say
absent. From the same controller login, restore access to the same machines
and retry the status and down commands above with the original receipt.
Status reads the directory lease. Active describes ownership only, stopped
means scratch remains and unknown means reconciliation was inconclusive.
Down requests stop using that run's marker, waits for lease release and
removes only matching private scratch. Repeating it is safe. A lost receipt
or changed alias requires manual ownership review. Never signal a stored
PID, delete other labs, or disable strict host checks to recover.
