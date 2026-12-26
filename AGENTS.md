# Berth

Keep this Rust CLI focused on declarative local Freenet development.
Keep presentation in main.rs, project rules in config/state, supervision
in runtime and node-specific details in freenet. Run make fmt, make ci
and nix flake check. Run nix develop -c make test-freenet for runtime
changes and explicitly report missing prerequisites.

Maintain fail-closed private networking, scrubbed child environments,
project-local files and a strict distinction between live processes,
diagnostic connectivity and contract propagation. Never signal a saved PID
or use broad process cleanup. Preserve persistent data unless explicitly
discarded. Reject unknown configuration, version incompatible changes and
refresh berth.schema.json via make schema. Update examples, decisions and
user guides when behavior changes. Keep user changes intact.
