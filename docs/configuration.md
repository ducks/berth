# Manifest schema 1

The nearest berth.toml in the current directory or its ancestors wins.
--file path/to/file.toml selects exactly that path relative to the current
directory. Symlinked manifests resolve to their canonical target. Its parent
owns .berth. Only one manifest can own a directory at once. Same-name
projects in separate directories are independent. Init writes in the current
directory or at --file, without searching ancestors or overwriting.

| Field | Type | Default | Constraint and meaning |
|---|---|---|---|
| schema_version | integer | required | exactly 1 |
| project.name | string | required | 1–63 lowercase ASCII letters, digits, underscores or hyphens. First character alphanumeric |
| network.nodes | integer | 5 | 2–16 inclusive, including one gateway |
| network.persistent | boolean | true | retain volumes on down |
| network.isolation | string | local | only local is accepted. Requires namespace isolation |

The network table is optional. Init derives a lowercase label from the
directory or accepts --name. Validation rejects unknown fields, invalid TOML,
bad types and unsupported versions. No applications, includes, shell
expansion or environment interpolation. Effective values are compared with
the stored record. Reverting a change restores access. To replace the topology,
back up data while stopped and explicitly run berth down --volumes first.

Run berth schema > berth.schema.json to generate the Draft 2020-12 schema.
For Taplo, add the following to .taplo.toml beside the schema.

    [[rule]]
    include = ["**/berth.toml"]
    [rule.schema]
    path = "./berth.schema.json"

Use berth validate as the authoritative check. Run make schema-check after
changing the types.
