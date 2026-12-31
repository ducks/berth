# Synthetic Placeville bodies

The two HTML files are byte copies of Yhteys a9426ffa2dda45ab9955d4e76de29105a87d4c1d
`examples/feed/placeville/{a,b}/news/flood.html`. They also match the corresponding
`specs/lighthouse/{a,b}/news/flood.html` assets. They contain no keys. The controller
uses them as its oracle after collection. Live builds use a private copy of the
feed example and new identities. Run `make lighthouse-suite-compare` to regenerate
the data in [comparison.json](comparison.json) with the sibling checkouts present.
Addresses there are offline vectors only.

| Source | A/B bytes | LF count per body | Domain |
|---|---:|---:|---|
| Berth | 127/128 | 0 | compact guestbook state JSON with a shortened hash for the entry ID |
| Yhteys | 227/211 | 1 | title changes from bridge closed to bridge reopened, hill road, news/flood.html |
| Majakka and Tributary | 209/196 | 5 | fixed Placeville flood bulletin title, ridge road, /news/flood-1.html |
| Everyware | 145/147 | 3 | shorter article with revision attributes, /news/flood-1.html |

All HTML ends in LF. None of these bodies contains CR. Majakka and Tributary
agree on the article pair. Their JSON wrappers differ. No other pair matches.
The common logical ID is `placeville/flood-1`. Directory name `moist/news` and
publisher origin are independent trust inputs.

For each file SHA-256 covers every byte, including the final LF if present.
The live HTTP target prepends /v1/contract/web/ and the contract ID to the
exact resource path. There is no HTML parsing, JSON reserialization, trimming
or hash conversion during verification. We require the raw HTTP entity to equal
the authenticated feed blob. Inventory SHA-256 covers the raw inventory.json
response, checked against the verified envelope. Yhteys content IDs cover
different data. The live Majakka hash is the CLI's BLAKE3 of its complete
signed directory file. Fixture wrapper and snapshot SHA-256 values in the
comparison describe the original files, distinct from those live hashes.
