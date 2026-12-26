# 0006 · Schema and persistence

Accepted. TOML schema 1 denies unknown fields and generates JSON Schema
from the Rust types. Compare fully resolved values so whitespace and
explicit defaults do not cause drift. Require explicit deletion or
restoration on changes. Stop preserves all data. Down retains persistent
volumes by default and discards disposable ones. The stored policy controls
deletion even after edits. One explicit --volumes removes either kind.
