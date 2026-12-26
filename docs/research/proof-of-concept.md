# Cross-peer proof

Host and timings are recorded in baseline-performance.md. Checked the
v1.0.0 release manifest with sha256sum -c SHA256SUMS.txt --ignore-missing
for both x86_64-unknown-linux-musl archives. The binaries printed Freenet
1.0.0 (7907b3fce619) and Freenet Development Tool 0.3.344. The initial
shell probe used unshare -Urnpf --mount-proc and ip link set lo up.
Each node received its own HOME, data, config and log directories.
The first probe without directories failed. A gateway alone answered with
zero active connections. Adding two explicit peers produced diagnostics
with two connections per node after three seconds in that sample.

## Reproduce from repository root

    nix develop -c make test-freenet

tests/integration/real.py runs the retained experiment. It creates fresh
projects and runs fdev through berth exec. The original Milestone 0
experiment used nsenter --preserve-credentials -t PID -U -n. Omitting
--preserve-credentials failed with setgroups denied on the test host.
The following are the essential commands inside the three-node namespace.
WASM denotes the absolute path of tests/contract/target/wasm32-unknown-unknown/release/berth_counter.wasm.
KEY is the instance ID printed by PUT.

    printf A > initial
    printf B > next
    fdev -p 7502 network execute put --code "$WASM" --timeout 12 contract --state initial
    fdev -p 7503 network execute get "$KEY" -o observed --timeout 12
    cmp initial observed
    fdev -p 7502 network execute update "$KEY" next --as-state --timeout 12
    fdev -p 7501 network execute get "$KEY" -o updated --timeout 12
    cmp next updated

Expected and observed in multiple runs were A at peer 3 and B at the
gateway after update. One Cargo run returned instance
6NX97282H31hs9vvu3DorXL2CYpiF9uDA5X3ZCr591wb. The fixture accepts one
byte and merges by maximum. Compiler changes can change the Wasm and key.
The harness polls the last GET, stops the network, checks supervisor and
child PID disappearance, resumes, compares the identity bytes without
printing them and fetches B again. It then destroys data explicitly.
The result proves cross-peer access in these runs. A GET can fetch over
the network. This does not establish a replica count, durability after
publisher loss, deterministic timing or availability under partition.

Repetition included the initial shell experiment and clean Cargo and Nix
development-shell runs. tests/integration/failure.py is separate. Its
deliberate adapter failures are evidence for rollback only.
