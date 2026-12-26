# 0005 · Pair and pin upstream binaries

Accepted. Pin release hashes in the flake and check both version banners.
Keep fdev as a disposable diagnostics client and freenet-stdlib in a
separately locked test fixture. No Git branch dependencies. Upgrades require
review of key serialization, defaults, listeners and output parsing plus
fresh propagation, persistence and isolation runs.
