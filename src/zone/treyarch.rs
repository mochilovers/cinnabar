use super::{Family, Head, PATCH, Packed, inflate, put, set, slice, text, u32_at, u64_at};

const STREAM: usize = 16;
const SEGMENT: usize = 0x800000;
const VERSION: u32 = 0x39CB_44F1;
const PLATFORM: u32 = 0x2C23_81CF;
const SIZES: u32 = 0x0F99_2DFE;
const INFO: u32 = 0xC770_8CDA;
const SECTIONS_MOST: usize = 16;
const SIGNED_TAIL: usize = 0x124;

const ENCRYPTED: &str = "encrypted, aes over every block: left as it is";

struct Layout
{
    len: usize,
    size: usize,
    name: usize,
    signature: usize,
    chunks: bool,
    game: &'static str,
}

fn layout(version: u32) -> Option<Layout>
{
    let fixed = |len, size, name, signature, game| Layout {
        len,
        size,
        name,
        signature,
        chunks: false,
        game,
    };
    Some(match version
    {
        0x132 => Layout {
            chunks: true,
            ..fixed(0x1F8, 0x50, 0xA8, 0xE8, "black ops 3 alpha")
        },
        0x1FB => fixed(0x248, 0x90, 0xF8, 0x138, "black ops 3 beta"),
        0x251 => fixed(0x248, 0x90, 0xF8, 0x138, "black ops 3"),
        0x265 => fixed(0x638, 0x490, 0x4E8, 0x528, "black ops 4 dev"),
        0x27E | 0x27F => fixed(0x840, 0x490, 0x6F0, 0x730, "black ops 4"),
        _ => return None,
    })
}

fn packed(kind: u8) -> Packed
{
    match kind
    {
        0 => Packed::Stored,
        1 | 2 => Packed::Zlib,
        3 | 4 => Packed::Lz4,
        5..=7 => Packed::Delta,
        8 => Packed::Oodle("kraken"),
        9 => Packed::Oodle("mermaid"),
        10 => Packed::Oodle("selkie"),
        11 => Packed::Oodle("lzna"),
        kind => Packed::Other(kind),
    }
}

pub(super) fn head(bytes: &[u8]) -> Option<Head>
{
    match bytes.get(..8)?
    {
        b"TAff0100" => black_ops_2(bytes),
        b"TAff0000" => streams_head(bytes),
        _ => None,
    }
}

fn black_ops_2(bytes: &[u8]) -> Option<Head>
{
    let version = u32_at(bytes, 8)?;
    (version == 0x93).then(|| Head {
        magic: "TAff0100".into(),
        version,
        game: Some("black ops 2"),
        family: Family::Treyarch,
        name: text(bytes, 0x18, 0x20),
        packed: None,
        signed: false,
        locked: Some("salsa20 over every block: left as it is".into()),
        size: None,
        patch: false,
    })
}

fn streams_head(bytes: &[u8]) -> Option<Head>
{
    let version = u32_at(bytes, 8)?;
    let layout = layout(version);
    let chunks = layout.as_ref().is_some_and(|layout| layout.chunks);
    let packed = bytes.get(0xD).map(|kind| match (packed(*kind), chunks)
    {
        (Packed::Zlib, true) => Packed::Deflate,
        (packed, _) => packed,
    });
    let locked = bytes.get(0xF).filter(|encrypted| **encrypted != 0).map(|_| ENCRYPTED.to_string());
    Some(Head {
        magic: "TAff0000".into(),
        version,
        game: layout.as_ref().map(|layout| layout.game),
        family: Family::Treyarch,
        name: layout.as_ref().and_then(|layout| text(bytes, layout.name, 0x40)),
        packed,
        signed: layout
            .as_ref()
            .and_then(|layout| set(bytes, layout.signature, 0x100))
            .unwrap_or(false),
        locked,
        size: layout.as_ref().and_then(|layout| u64_at(bytes, layout.size)),
        patch: packed == Some(Packed::Delta),
    })
}

type Sections<'a> = Vec<(u32, &'a [u8])>;

pub(super) fn sections(bytes: &[u8], at: usize) -> Option<(Sections<'_>, usize)>
{
    let tail = match bytes.get(at..at + 4)?
    {
        b"TAFF" => false,
        b"TAFA" => true,
        _ => return None,
    };
    let count = u32_at(bytes, at + 4)? as usize;
    if count > SECTIONS_MOST
    {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    let mut next = at + 8;
    for _ in 0..count
    {
        let tag = u32_at(bytes, next)?;
        let len = u32_at(bytes, next + 4)? as usize;
        out.push((tag, slice(bytes, next + 8, len)?));
        next += 8 + len;
    }
    if tail
    {
        if slice(bytes, next, SIGNED_TAIL)?.get(..4)? != b"TAFA"
        {
            return None;
        }
        next += SIGNED_TAIL;
    }
    Some((out, next))
}

fn section<'a>(sections: &[(u32, &'a [u8])], tag: u32) -> Option<&'a [u8]>
{
    sections.iter().find(|(found, _)| *found == tag).map(|(_, bytes)| *bytes)
}

pub(super) fn cold_war(bytes: &[u8]) -> Head
{
    let read = sections(bytes, 0).map(|(sections, _)| sections).unwrap_or_default();
    let version = section(&read, VERSION).and_then(|version| u32_at(version, 0)).unwrap_or(0);
    let platform = section(&read, PLATFORM);
    let packed = platform.and_then(|platform| platform.get(1)).map(|kind| packed(*kind));
    let info = section(&read, INFO);
    Head {
        magic: "TAFF".into(),
        version,
        game: (version == 0x64).then_some("black ops cold war"),
        family: Family::Treyarch,
        name: info.and_then(|info| text(info, 0, 0x40)),
        packed,
        signed: info.and_then(|info| set(info, 0x40, 0x100)).unwrap_or(false),
        locked: platform
            .and_then(|platform| platform.get(3))
            .filter(|encrypted| **encrypted != 0)
            .map(|_| ENCRYPTED.to_string()),
        size: section(&read, SIZES).and_then(|sizes| u64_at(sizes, 0)),
        patch: packed == Some(Packed::Delta),
    }
}

pub(super) fn unpack(bytes: &[u8], head: &Head) -> Result<Vec<u8>, String>
{
    let unread = || format!("{} version 0x{:x} is not one acts reads", head.magic, head.version);
    let packed = head.packed.ok_or("its header says nothing of its packing")?;
    match head.magic.as_str()
    {
        "TAFF" =>
        {
            let (_, end) = sections(bytes, 0).ok_or("its header of sections does not hold together")?;
            match head.version
            {
                0x64 => streams(bytes, end, packed, None),
                _ => Err(unread()),
            }
        }
        _ =>
        {
            let layout = layout(head.version).ok_or_else(unread)?;
            let size = u64_at(bytes, layout.size)
                .filter(|_| bytes.len() >= layout.len)
                .ok_or("its header is cut short")?;
            match layout.chunks
            {
                true => chunks(bytes, layout.len, size),
                false => streams(bytes, layout.len, packed, Some(size)),
            }
        }
    }
}

fn streams(bytes: &[u8], mut at: usize, packed: Packed, size: Option<u64>) -> Result<Vec<u8>, String>
{
    if packed == Packed::Delta
    {
        return Err(PATCH.into());
    }
    let mut zone = Vec::new();
    let mut n = 0usize;
    loop
    {
        if let Some(size) = size
            && zone.len() as u64 >= size
        {
            break;
        }
        let header = slice(bytes, at, STREAM).ok_or_else(|| format!("blocks end before block {n}"))?;
        let field = |i: usize| u32::from_le_bytes([header[i], header[i + 1], header[i + 2], header[i + 3]]) as usize;
        let (packed_len, made, kept, place) = (field(0), field(4), field(8), field(12));
        if size.is_none() && kept == 0
        {
            break;
        }
        if place != at
        {
            return Err(format!("block {n} says it lies at 0x{place:x}, not at 0x{at:x}"));
        }
        match made
        {
            0 => at = (at + STREAM).div_ceil(SEGMENT) * SEGMENT,
            _ =>
            {
                let data = slice(bytes, at + STREAM, kept).ok_or_else(|| format!("block {n} runs past the end"))?;
                let data = data
                    .get(..packed_len)
                    .ok_or_else(|| format!("block {n} says it packs more than it keeps"))?;
                put(&mut zone, super::block(packed, data, made)?)?;
                at += STREAM + kept;
            }
        }
        n += 1;
    }
    match size
    {
        Some(size) if zone.len() as u64 != size => Err(format!("blocks make 0x{:x} bytes where the header says 0x{size:x}", zone.len())),
        _ => Ok(zone),
    }
}

fn chunks(bytes: &[u8], mut at: usize, size: u64) -> Result<Vec<u8>, String>
{
    let mut zone = Vec::new();
    while (zone.len() as u64) < size
    {
        let len = u32_at(bytes, at).ok_or("chunks end before the zone does")? as usize;
        if len == 0
        {
            break;
        }
        let data = slice(bytes, at + 4, len).ok_or("chunk runs past the end")?;
        let room = usize::try_from(size - zone.len() as u64)
            .unwrap_or(usize::MAX)
            .min(super::ZONE_MOST - zone.len());
        let (made, _) = inflate::deflate(data, room)?;
        put(&mut zone, made)?;
        at += 4 + len;
    }
    match zone.len() as u64 == size
    {
        true => Ok(zone),
        false => Err(format!("chunks make 0x{:x} bytes where the header says 0x{size:x}", zone.len())),
    }
}

#[cfg(test)]
mod tests
{
    use super::super::fixture::*;
    use super::super::{Packed, head, unpack};

    #[test]
    fn black_ops_3_and_4_unpack_in_every_packing_read_here()
    {
        let zone = zone();
        for (version, kind) in [
            (0x27F, 0),
            (0x27F, 1),
            (0x27E, 2),
            (0x27F, 3),
            (0x265, 4),
            (0x27F, 8),
            (0x27F, 9),
            (0x27F, 10),
            (0x251, 1),
            (0x1FB, 0),
            (0x132, 1),
        ]
        {
            let file = t78(version, &zone, kind, false);
            assert_eq!(unpack(&file).as_deref(), Ok(&zone[..]), "version 0x{version:x}, kind {kind}");
            let head = head(&file).unwrap();
            assert_eq!((head.name.as_deref(), head.signed), (Some("common_mp"), true));
        }
        assert_eq!(head(&t78(0x132, &zone, 1, false)).unwrap().packed, Some(Packed::Deflate));
        let lzna = t78(0x27F, &zone, 11, false);
        assert!(unpack(&lzna).unwrap_err().contains("not kraken, mermaid, leviathan or lzb16"));
        let mut later = t78(0x27F, &zone, 1, false);
        later[8..12].copy_from_slice(&0x290u32.to_le_bytes());
        let said = head(&later).unwrap();
        assert_eq!((said.game, said.packed), (None, Some(Packed::Zlib)));
        assert!(unpack(&later).unwrap_err().contains("not one acts reads"));
    }

    #[test]
    fn hellea_reads_real_oodle_blocks_in_a_zone()
    {
        let blocks: [(&[u8], &[u8]); 3] = [
            (&[0x8c, 0x06, 0x07, 0xff, 0xff, 0x41], b"AAAAA"),
            (&[0xcc, 0x06, 1, 2, 3], &[1, 2, 3]),
            (
                &[
                    0x8c, 0x06, 0x00, 0x00, 0x0a, 0x30, 0x00, 0x2c, 0x00, 0x06, 0x00, b'z', b'a', b'b', 0xad, 0x01,
                ],
                b"abzzzzzzzzzz",
            ),
        ];
        let file = t78_blocks(0x27F, 8, &blocks);
        let want: Vec<u8> = blocks.iter().flat_map(|(_, made)| made.iter().copied()).collect();
        assert_eq!(unpack(&file).unwrap(), want);
        let file = t78_blocks(0x27F, 8, &[(&[0x8c, 0x0b, 0, 0, 0], b"four")]);
        assert!(unpack(&file).unwrap_err().contains("oodle codec 11"));
    }

    #[test]
    fn a_block_that_makes_nothing_moves_the_rest_to_the_next_8_mb()
    {
        let zone = zone();
        let file = t78_padded(&zone);
        assert!(file.len() > 0x800000);
        assert_eq!(unpack(&file).unwrap(), zone);
    }

    #[test]
    fn cold_war_unpacks_from_its_sections()
    {
        let zone = zone();
        for kind in [0, 1, 3, 8, 9]
        {
            let file = cold_war(&zone, kind, false);
            assert_eq!(unpack(&file).as_deref(), Ok(&zone[..]), "kind {kind}");
        }
        let head = head(&cold_war(&zone, 1, false)).unwrap();
        assert_eq!(
            (head.name.as_deref(), head.size, head.signed),
            (Some("zm_demo"), Some(zone.len() as u64), true)
        );
    }

    #[test]
    fn a_block_out_of_place_or_a_short_zone_is_refused()
    {
        let zone = zone();
        let mut moved = t78(0x27F, &zone, 0, false);
        moved[0x840 + 12] ^= 1;
        assert!(unpack(&moved).unwrap_err().contains("says it lies at"));
        let mut short = t78(0x27F, &zone, 0, false);
        short[0x490..0x498].copy_from_slice(&(zone.len() as u64 + 1).to_le_bytes());
        assert!(unpack(&short).is_err());
    }
}
