# 0011 · Scope each test to a fresh lab

A test can intentionally crash a writer and interrupt traffic. Reusing
the developer's running lab would risk persistent data and stale reads
from earlier runs. Instead, project only the network configuration into
a private temporary directory. Keep the existing supervisor and lifecycle
locks. Ordinary up acknowledges launch with byte 1. A test sends byte 2
and holds the startup pipe open. The supervisor polls for hangup between
requests. This covers runner death without depending on saved PIDs or a
global cleanup service. The normal path requests shutdown, waits for
the child and verifies the lease before deleting the trial directory.

The Rust helper invokes the CLI so cwd, signals and namespace management
stay out of the calling test process. Scenarios have closed action types
and no arbitrary shell steps. Keep runtime fault evidence, graph readiness
and state assertions independent. Reproducing an exact failure schedule
or restoring node identities belongs to a later milestone.
