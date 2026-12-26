# What local isolation means

Each up starts in a separate Linux user, network, mount and PID namespace.
An unprivileged host user maps to root inside the new user namespace.
The worker checks PID 1, a different network namespace, exactly one interface
(lo), and a failed external UDP route lookup before provisioning. Only
loopback is brought up. There is no external IP route, host port mapping,
shared gateway list, container bridge or firewall modification. This blocks
ordinary inbound and outbound IP traffic to the host, other labs and the
public network. Failure to establish isolation stops startup.

Each child starts with a clean environment, a project-local HOME and
working directory, explicit paths, explicit loopback addresses and private
bootstrap flags. Update and telemetry switches are off. API TCP and peer
UDP ports are local to that namespace. The CLI runs version commands with
a temporary HOME. It never runs a publish command during normal operation.

This is a network boundary for trusted software. The host filesystem,
pathname Unix sockets and same-user processes are not sandboxed. A privileged
host, another process running as you, deliberately entered namespaces,
malicious programs on PATH, concurrent filesystem tampering or manually
added network links are outside the guarantee. Use trusted projects and
absolute PATH entries. Keep .berth private and out of version control.
Logs may contain contract or identity information despite simple redaction.

For inspection from the same account with util-linux and fdev on PATH,
take the current supervisor PID from berth ps --json, confirm the project
is still running, and use it immediately. Never signal this number.
For example in a trusted shell with jq and no simultaneous lifecycle changes

    pid=$(berth ps --json | jq -er '.supervisor_pid')
    nsenter --preserve-credentials -t "$pid" -U -n ip addr
    nsenter --preserve-credentials -t "$pid" -U -n env -i HOME="$PWD/.berth" "$(command -v fdev)" -p 7501 network diagnostics

The tests check distinct namespace inodes, loopback inventory, no default
route, a UDP sentinel, clean node environments and unchanged fake user files.
They verify a contract operation only in the test lab. There is no packet
capture or ongoing audit of a host administrator's changes.
