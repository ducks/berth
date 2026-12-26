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

## Developer command context

There are no new manifest keys. Use berth exec --node node-2 -- PROGRAM ARGS.
The default is node-1. All nodes share the same loopback network. The selected
node must be alive. The child inherits the caller's working directory,
standard streams, terminal and arguments verbatim after --. A pipeline in
your outer shell runs its other commands on the host. To run a pipeline
entirely inside, explicitly request a shell.

    berth exec -- sh -c 'ip addr | grep 127.0.0.1'
    berth exec --node node-3 -- fdev query

| Variable | Child value |
|---|---|
| BERTH_PROJECT, BERTH_PROJECT_ROOT | Declared name and absolute manifest directory |
| BERTH_RUNTIME | native |
| BERTH_NODE, BERTH_NODE_ID | Logical name and one-based number, e.g. node-3 and 3. The public Freenet peer ID is in peers --json |
| BERTH_API_ADDRESS, BERTH_API_PORT | 127.0.0.1 and private TCP port 7500 plus node number |
| MODE, WS_API_PORT | network and the selected port, understood by the pinned fdev |
| HOME | Private .berth/nodes/node-N/client under the project |

Only PATH, TERM, COLORTERM, LANG, LC_ALL, LC_CTYPE, NO_COLOR, TZ,
NIX_PROFILES and SSL_CERT_FILE are passed through when present. Use absolute
PATH entries. Child file creation uses umask 077. There is no implicit
shell expansion, credential forwarding or private key export. Trusted
programs can read host files. Use explicit arguments for additional settings.
