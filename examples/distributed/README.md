# Five-node recovery test

In this directory run the checkout binary from a Linux development shell.

    ../../target/release/berth test recovery.toml --check
    ../../target/release/berth test recovery.toml --json

The test partitions nodes 1 and 3 from the others, requires kernel drop
evidence, heals, crashes node 2 and verifies graph recovery. It creates
and removes a separate network even if berth up is already running.
See docs/scenarios.md and docs/faults.md in the repository.

To measure recovery in fresh networks from this directory run

    berth bench recovery.toml --budget budget.toml

The example ceilings are illustrative. Calibrate them for your runner.
Omit recovery.toml to measure a single node restart without traffic faults.
