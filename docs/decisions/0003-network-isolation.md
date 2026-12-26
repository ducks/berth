# 0003 · Loopback-only network namespace

Accepted. Use a rootless user and network namespace and verify isolation
before launching nodes. A private bootstrap list alone cannot constrain
outbound packets. No automatic fallback. Identical ports in distinct
namespaces simplify resumption and prevent host collisions. Clients need
namespace access. A host proxy would need a separate security decision.
