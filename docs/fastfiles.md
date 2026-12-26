# Fastfiles

`cinnabar::zone` reads the fastfiles of ghosts, black ops 2 and later, and modern warfare 2019 and later. It reads the
header, unpacks the zone if it isn't encrypted, and finds the scripts through the records that name them. It is a port
of the fastfile code in acts' `src/core/acts/tools/fastfile/`, using its decompressors
(`decompressor_{t6,t78,t9,iw}`) and its gsc handler's search for script records (`handler_gsc`,
`bo1_remaster_scripts`). The ghosts reader is cinnabar's own (`src/zone/ghosts.rs`).

> [!IMPORTANT]
> cinnabar doesn't decrypt anything. acts includes keys for some of these files, but cinnabar doesn't use or keep any
> of them. For an encrypted fastfile it reads only the plain header, and `unpack` returns an error saying why.
> Signatures and block hashes next to plain blocks are skipped without being checked.

| format | game | support |
| --- | --- | --- |
| `IWff?100`, 0x235 | ghosts | read, signed or not. One zlib or stored stream behind a table of streamed images. Script names stored as numbers are looked up in iw6's tokens |
| `TAff0100`, 0x93 | black ops 2 | encrypted (salsa20), header and name only |
| `TAff0000`, 0x132 | black ops 3 alpha | read, unless the encrypted byte is set |
| `TAff0000`, 0x1fb, 0x251 | black ops 3 | read, unless encrypted (aes) |
| `TAff0000`, 0x265, 0x27e, 0x27f | black ops 4 | read, unless encrypted |
| `TAFF`, version section 0x64 | cold war | read, unless encrypted |
| `IWff?100`, 0x0b | modern warfare 2019, vanguard | read, signed or not, unless the encryption header is set |
| `IWff?100`, 0x17, 0x18, 0x19 | modern warfare ii, iii, black ops 6 | read, unless encrypted |
| `IWff?100`, 0x1d9 | black ops, ps4 remaster | read |
| `TAff0000` kinds 5 to 7, `IWffd100` 0x06, 0x12 | patches (`.fd`, `.fp`, `.fc`) | recognized but not applied |

Blocks can be stored, zlib or deflate (`src/zlib.rs`, by the `miniz_oxide` crate, a zlib stream's adler-32 checked), lz4
(`src/zone/lz4.rs`, by `lz4_flex`), or oodle kraken, mermaid, selkie and leviathan. Oodle is decoded by `hellea/`, a
decoder in this repo with a file for each codec. zstd and the other oodle codecs are reported as unsupported.

`zone::scripts` runs acts' record searches in the same order (black ops 3's trees and debug trees, black ops 4's and
cold war's objects by the tree before them, mwiii's and black ops 6's objects by their entry, the iw games' two-part
script files built into a `.gscbin`, and the remaster's scripts as words). Scripts that no record names are left to
`carve::scan`. acts' per-game asset pools run the game's own loader over a zone, which cinnabar never does.

| acts | cinnabar |
| --- | --- |
| reads a block with its encryption counter set as plain in a main file | refuses it and treats it as encrypted |
| reads the remaster's chunks from byte 0 | reads them from byte 16, as `bo1_remaster_scripts` does |
| logs a misplaced block or a short zone and keeps it partly filled | refuses it and says where |
| has no size limit for a block or a zone | allows up to 64 mb a block, 2 gb a zone and 3 gb a ghosts zone |
