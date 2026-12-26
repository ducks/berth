# freenet-test-network 0.1.25

Retrieved with cargo info freenet-test-network. Inspected the published
src/builder.rs, network.rs, process.rs, peer.rs, docker.rs and logs.rs.
References are https://docs.rs/freenet-test-network/0.1.25/ and
https://github.com/freenet/freenet-test-network .

NetworkBuilder configures gateways and peers separately, default and
per-node binaries, CLI additions, locations, backend, startup staggering,
connectivity ratio and deadline. build is asynchronous, with build_sync
also available. The implementation uses Tokio. It manages per-run roots,
allocates addresses/ports, configures gateway discovery and returns
TestNetwork with TestPeer handles. Accessors expose WebSocket URLs, sockets,
data paths, gateway roles, running checks, kill, log paths and parsed logs.

wait_until_ready_with_timeout, check_connectivity_detailed, topology,
collect_diagnostics, ring_snapshot and visualization exports are useful
references. A ring snapshot describes topology. It cannot restore node data.
No durable attach, state restore or high-level contract deployment lifecycle
was identified. A client can use the exposed API endpoints for PUT/GET.
The Docker backend has DockerNatConfig, NAT types/topologies, network
emulation, iptables and conntrack inspection and cleanup. Killing a peer is
possible. No general persistent partition controller was found. Local
processes and SSH machines are alternatives to Docker. NAT tooling adds
network privileges and infrastructure that this milestone can avoid.

LocalProcess::drop takes the Child, kills and waits. SshProcess::drop calls
kill. DockerProcess and DockerNatBackend also implement Drop. Preserve-temp
flags retain files on success/failure, not a transferable process owner.
Ordinary destruction stops the network. An abrupt exit could skip destructors
and strand resources. Another invocation could query known endpoints but
cannot reconstruct those owners using the documented API. Embedding it for
a detached CLI would still require a resident owner.

The intended use is integration testing. Its 0.1 API warrants a pin. The
published lock had 269 package entries versus 75 in the initial CLI lock
(including each root, optional and target-specific entries can differ).
This is a size indicator only. No comparative compilation benchmark was
run. Revisit for fault scenarios if restart/reattach becomes public.
