# Fault injection and recovery

From a **disposable** project on Linux, start a network of three or more
nodes. These commands affect the selected running project immediately.
Only use synthetic data. Abrupt exits can lose writes.

    berth up --network-only
    berth fault partition --group node-1,node-3
    berth ps --json
    berth top --once
    berth heal
    berth fault delay --node node-2 --ms 150
    berth heal
    berth fault loss --node node-3 --percent 20
    berth heal
    berth fault crash --node node-2
    berth restart --node node-2
    berth peers
    berth down

Partition separates the listed group from all other managed peers,
in both directions. Choose a nonempty proper subset without duplicates.
Delay adds 1–5000 ms per crossing packet. Loss requests a random 1–100
percent drop rate. Both apply between one node and the rest. TCP API
access and diagnostics remain available. Traffic faults last until heal
or full shutdown. An individual restart preserves the network rules.
Heal is repeatable and clears only the traffic policy. Restart a crashed
node explicitly. A full restart recovers multiple crashed peers.

The optional ps JSON fault object (null in inactive top snapshots)
records traffic, installed and counters. packets counts dequeued packets,
drops counts queue drops and backlog_packets counts queued packets since
installation. No traffic can mean zero. Unavailable counters are null.
Installed records setup success. A running graph may reflect old links
even while packets drop. Recheck peers and the application's state after
healing. A successful heal alone makes neither claim.

Use the current supervisor. After an upgrade restart older labs.
Traffic shaping needs tc from iproute2 plus Linux sch_prio, sch_netem
and cls_flower support. Missing support fails the request. Check your
kernel or use a compatible machine. No host qdisc or firewall change is
required. If rollback fails, retry heal or stop the private network.
See docs/decisions/0010-traffic-faults.md and make test-faults.
