# Fastfiles

> the fastfiles of ghosts, black ops 2 on and modern warfare 2019 on: heads, zones unpacked where nothing locks them, and the scripts their records name

`cinnabar::zone` reads the fastfiles of ghosts, black ops 2 on and modern warfare 2019 on: the head, the zone unpacked
where nothing locks it, and the scripts it holds found by the records that name them. A port of what acts reads in
`src/core/acts/tools/fastfile/`: its decompressors (`decompressor_{t6,t78,t9,iw}`) and its gsc handler's search
for script records (`handler_gsc`, `bo1_remaster_scripts`). Ghosts' is
cinnabar's own (`src/zone/ghosts.rs`).

> [!IMPORTANT]
> Nothing is unlocked. acts carries keys for some of these; none is used, tried or kept here. An encrypted
> fastfile is read as far as its plain head, which says why it is left, and `unpack` refuses it with the same
> words. A signature or block hashes beside plain blocks unlock nothing and are stepped over, unchecked.

| format | game | here |
| --- | --- | --- |
| `IWff?100`, 0x235 | ghosts | read, signed or not: one zlib or stored stream behind a table of streamed images; script names given as a number read by iw6's tokens |
| `TAff0100`, 0x93 | black ops 2 | locked (salsa20): head and name only |
| `TAff0000`, 0x132 | black ops 3 alpha | read; locked where the encrypted byte is set |
| `TAff0000`, 0x1fb, 0x251 | black ops 3 | read; locked where encrypted (aes) |
| `TAff0000`, 0x265, 0x27e, 0x27f | black ops 4 | read; locked where encrypted |
| `TAFF`, version section 0x64 | cold war | read; locked where encrypted |
| `IWff?100`, 0x0b | modern warfare 2019, vanguard | read, signed or not; locked where its encryption header is set |
| `IWff?100`, 0x17, 0x18, 0x19 | modern warfare ii, iii, black ops 6 | read; locked where encrypted |
| `IWff?100`, 0x1d9 | black ops, ps4 remaster | read |
| `TAff0000` kinds 5 to 7, `IWffd100` 0x06, 0x12 | patches (`.fd`, `.fp`, `.fc`) | told apart, not applied |

Blocks: stored, zlib and deflate (`src/zone/inflate.rs`, by hand from rfc 1950 and 1951, adler-32 checked), lz4
(`src/zone/lz4.rs`), and oodle kraken, mermaid, selkie and leviathan through `hellea/`, a decoder in this
repo and cinnabar's one dependency; zstd and oodle's other codecs are named and left. `zone::scripts` runs acts' record
searches in its order (black ops 3's trees and debug trees, black ops 4's and cold war's objects by the tree
before them, mwiii's and black ops 6's objects by their entry, the iw games' two-part script files built into a
`.gscbin`, the remaster's scripts as words); a script no record names is left to `carve::scan`. acts' per-game
asset pools run the game's own loader over a zone, which cinnabar never does.

| acts | cinnabar |
| --- | --- |
| a block whose encryption counter is set read as plain in a main file | refused: in doubt, it is left locked |
| the remaster's chunks read from byte 0 | from byte 16, as `bo1_remaster_scripts` does |
| a block out of place, or a zone short of its size, logged and kept part filled | refused, with where |
| no bound on a block or a zone | 64 mb a block, 2 gb a zone, 3 gb a ghosts zone |
