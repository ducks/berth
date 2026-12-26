# Feasibility decision

Berth is feasible on Linux with unprivileged namespaces. Ordinary Freenet
1.0.0 nodes and the paired fdev passed three- and five-node trials with a
cross-peer Wasm write, read and update. Use one short-lived CLI per action
and a project-scoped PID 1 while running. The kernel contains network traffic
and cleans the namespace on owner death. Read decisions/0001 through 0006
in the parent docs directory for the tradeoffs.

Local mode alone cannot form a network. A gateway by itself responds but
has zero peers. Data-dir alone misses bootstrap configuration. The test
crate has process lifetime semantics, fdev's version differs from core's,
and a successful peer GET doesn't prove durable independent replication.

The main risks are changes to the private key format, text diagnostics,
upstream background behavior, Nix host restrictions and tabular readiness
during churn. Request a machine-readable versioned node diagnostic command,
public transport key export, an explicit no-external-services profile and
a documented persistent test-network ownership API. Defer application
management, browser access, dashboards, snapshots, partitions and extra
backends. See ROADMAP.md.
