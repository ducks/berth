# 0016 · Two private islands over operator SSH

A persistent agent would need installation, authentication, upgrades,
durable scheduling and a new privileged interface. One disposable exercise
needs none of those. Use the operator's pinned OpenSSH aliases and existing
host keys, with no forwarding, prompts, dynamic shell text or service.
Require trusted accounts, tools and files on both Linux machines. No sudo,
TUN device, management route change or host firewall privilege.

Each SSH session starts the same Berth protocol version on demand. Check
the exact tested runtime hashes, doctor and free space before provisioning.
Each side runs PID 1 in Berth's loopback-only namespaces. Stand-ins bind
only the other side's assigned UDP ports. Carry those datagrams in structured
SSH frames and reconstruct the source port on the opposing loopback.
This preserves Freenet's advertised addresses. It adds stream head-of-line
blocking, so timings describe this experiment only. Apply faults at this
relay. Never tunnel the API.

A private run receipt addresses two locked directories. EOF, explicit stop
or a hard lease deadline ends PID 1 and the kernel tears down its peers.
Reconcile both leases over fresh SSH even after partial startup. Only
remove matching unlocked scratch. Report unknown ownership or unreachable
hosts until the operator can retry. Keep the local supervisor and its
persistent state outside this opt-in protocol.
