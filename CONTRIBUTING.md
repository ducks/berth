# Contributing

Read docs/development.md and docs/architecture.md. Use small commits with
tests and document changes to the manifest, state format or isolation
boundary. Include the commands you ran, pinned runtime versions and any
checks that were unavailable. Run make ci and, for runtime changes,
make test-freenet. Never use the public network for tests. Keep secrets,
data directories and raw user logs out of patches. Use git merge --no-ff
when merging branches.
