# Vendored PrismarineJS `minecraft-data`

Inputs for `converter/tools/gen_registry.py` (ROADMAP R.1). Vendored so the generator and
its up-to-date test never touch the network.

| File | Upstream path |
|---|---|
| `legacy.json` | `data/pc/common/legacy.json` — 1.12 `id:meta` → 1.13 flattened state |
| `blocks-1.12.json` | `data/pc/1.12/blocks.json` — 1.12 registry names, light, bounding boxes |
| `blocks-1.21.11.json` | `data/pc/1.21.11/blocks.json` — current names and property domains |

Commit: see `COMMIT` (<https://github.com/PrismarineJS/minecraft-data>). The files are
byte-for-byte upstream; to refresh, re-download all three at a new commit, update `COMMIT`,
and re-run the generator.

License: MIT, as stated in the upstream README ("## License — MIT"); the repository has no
separate LICENSE file at this commit. Copyright the PrismarineJS contributors.
