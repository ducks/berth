# Troubleshooting

Start with berth --version, berth doctor, berth -v ps --json and
berth logs --tail 50. Record the kernel and Nix versions. Review output
for sensitive information before sharing it.

| Symptom | What to do |
|---|---|
| Missing freenet or fdev, wrong version | Use nix build and result/bin/berth, or nix develop. Check PATH and both --version banners. An ordinary Cargo installation includes only the CLI |
| Operation not permitted from unshare or proc | Check whether your Linux session allows rootless user, PID and network namespaces and mounting proc. Containers, AppArmor or host policy can prohibit them. Use a compatible host. There is no host-network fallback |
| Nix command disabled | Follow docs/getting-started.md for NIX_CONFIG. If a downloaded binary cannot load, use the pinned musl builds via the flake |
| Missing close_range support | Use Linux with CLOSE_RANGE_CLOEXEC (5.11 or later) and compatible syscall policy |
| Missing Wasm target | Use nix develop or rustup target add wasm32-unknown-unknown for the active toolchain. Only the propagation test needs it |
| Connection refused from the host | Ports live in the private namespace. See docs/isolation.md. A host port conflict cannot compete with these listeners |
| Bind failure | A detected startup collision is retried once in a fresh namespace. Inspect startup.log and remove any manually introduced in-namespace service. Use full restart to recreate the namespace |
| Slow startup or degraded graph | Check .berth/supervisor.log and .berth/nodes/node-N/startup.log, then berth logs --node node-N. Allow for load with berth up --timeout 120s. For a live degraded graph use berth restart --node node-N or full restart |
| Concurrent command or interrupted stop | Wait for the operation or rollback to finish, retry ps and then stop. Never delete locks to bypass ownership |
| Stale PID | There is no PID file to clean. A released lease plus saved intent means stopped. Resume using up. Never kill a process based on a PID from old output |
| Missing manifest | Restore it at the original canonical path. Invalid contents still allow stop and down when the path is intact |
| Corrupt state or missing control socket | Keep the directory in place. Try stop first. Restore metadata only from the same stopped project. If a live lease remains unreachable, preserve the files and investigate the owning session before moving anything |
| Manifest changed | Restore original values or deliberately back up the stopped data and use down --volumes, then up |
| Unexpected ownership or symlinks | Do not redirect cleanup. Restore the original directory and permissions, inspect the owner file and check for a moved project |

If metadata cannot be restored, first positively verify the environment is
stopped and preserve the entire private directory as a backup outside
version control. A new project directory can start independently. Never
merge two projects' secret stores. Do not use process-name-wide cleanup.

## Access failures

* If attach fails after a CLI upgrade, stop the existing environment and
  run up with the new binary. Verify the same user can inspect its own
  /proc/PID/fd and namespace links and that pidfd_open and setns are
  permitted. Doctor checks creation. Entry can still be restricted by
  local policy. Never substitute a host execution.
* If a command is missing, check PATH from nix develop. Use the wrapped
  CLI or an absolute executable path. A shell can read its own startup
  files. The selected HOME is private to the node.
* For an unknown peer, missing ID or one-sided connection run berth peers
  --json again, then query the affected node with exec and fdev network
  diagnostics. Inspect logs before restarting. A contract read requires
  separate verification.
* For a rejected relay, check that an app is listening inside the project
  on 127.0.0.1 in 8000–8999. Omit --local-port on conflict. Check active
  host ports with berth forward --list. The native API is deliberately
  excluded. Recreate relays after full restart.
* A private directory with unexpected content blocks deletion. Inspect
  files while stopped, preserve anything valuable outside .berth and
  restore the expected layout. Never change ownership of unrelated paths.
