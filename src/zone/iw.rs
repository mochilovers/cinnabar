use std::borrow::Cow;

use super::{Family, Head, Packed, inflate, magic, put, set, slice, text, treyarch, u32_at, u64_at};

const MARKER: [u8; 4] = [0x02, b'I', b'W', b'C'];
const SIGNED: usize = 0x4000;
const CHUNK: usize = 0x800000;
const HASHED_EVERY: usize = 0x200;
const BLOCK: usize = 12;
const REMASTER_FROM: usize = 16;
const REMASTER_CHUNK: usize = 0xC000;

struct Fixed
{
    len: usize,
    size: usize,
    cipher: usize,
    early: bool,
}

fn fixed(version: u32) -> Option<Fixed>
{
    match version
    {
        0x0B => Some(Fixed {
            len: 0x88,
            size: 0x20,
            cipher: 0x70,
            early: true,
        }),
        0x17 => Some(Fixed {
            len: 0xD8,
            size: 0x30,
            cipher: 0xC0,
            early: false,
        }),
        0x18 | 0x19 => Some(Fixed {
            len: 0xE0,
            size: 0x38,
            cipher: 0xC8,
            early: false,
        }),
        _ => None,
    }
}

fn packed(kind: u8) -> Packed
{
    match kind
    {
        1 => Packed::Stored,
        2 | 3 | 8..=11 => Packed::Zlib,
        4 | 5 => Packed::Lz4,
        6 | 7 => Packed::Oodle("kraken"),
        12 | 13 => Packed::Oodle("leviathan"),
        14 | 15 => Packed::Oodle("mermaid"),
        16 | 17 => Packed::Oodle("selkie"),
        18 | 19 => Packed::Zstd,
        kind => Packed::Other(kind),
    }
}

pub(super) fn head(bytes: &[u8]) -> Option<Head>
{
    let first = bytes.get(..8)?;
    if &first[5..] != b"100"
    {
        return None;
    }
    let version = u32_at(bytes, 8)?;
    let (game, family, patch) = match (first[4], version)
    {
        (b'd', 0x06) => (Some("modern warfare 2019"), Family::Iw, true),
        (b'd', 0x12) => (Some("black ops 6"), Family::Iw, true),
        (_, 0x0B) => (Some("modern warfare 2019 or vanguard"), Family::Iw, false),
        (_, 0x17) => (Some("modern warfare ii"), Family::Iw, false),
        (_, 0x18) => (Some("modern warfare iii"), Family::Iw, false),
        (_, 0x19) => (Some("black ops 6"), Family::Iw, false),
        (_, 0x1D9) => (Some("black ops, ps4 remaster"), Family::Remaster, false),
        _ => return None,
    };
    let mut head = Head {
        magic: magic(first),
        version,
        game,
        family,
        name: None,
        packed: None,
        signed: false,
        locked: None,
        size: None,
        patch,
    };
    if family == Family::Remaster
    {
        head.packed = Some(Packed::Deflate);
        return Some(head);
    }
    let Some(fixed) = fixed(version).filter(|_| !patch)
    else
    {
        return Some(head);
    };
    head.size = u64_at(bytes, fixed.size);
    head.locked = set(bytes, fixed.cipher, 20)
        .filter(|set| *set)
        .map(|_| "encrypted, its header says so: left as it is".into());
    if let Ok(frame) = frame(bytes, &fixed)
    {
        head.packed = Some(packed(frame.kind));
        head.signed = frame.signed;
        head.name = frame.name;
    }
    Some(head)
}

struct View<'a>
{
    bytes: &'a [u8],
    base: usize,
    stitched: bool,
}

impl<'a> View<'a>
{
    fn place(&self, at: usize) -> (usize, usize)
    {
        match self.stitched && at >= self.base
        {
            true =>
            {
                let into = at - self.base;
                (self.base + into + into / CHUNK * SIGNED, CHUNK - into % CHUNK)
            }
            false => (at, usize::MAX),
        }
    }

    fn len(&self) -> usize
    {
        match self.stitched
        {
            true =>
            {
                let rest = self.bytes.len() - self.base;
                self.base + rest / (CHUNK + SIGNED) * CHUNK + (rest % (CHUNK + SIGNED)).min(CHUNK)
            }
            false => self.bytes.len(),
        }
    }

    fn take(&self, at: usize, len: usize) -> Option<Cow<'a, [u8]>>
    {
        let end = at.checked_add(len)?;
        let (first, run) = self.place(at);
        if run >= len
        {
            return slice(self.bytes, first, len).map(Cow::Borrowed);
        }
        let mut out = Vec::with_capacity(len);
        let mut now = at;
        while now < end
        {
            let (from, run) = self.place(now);
            let n = run.min(end - now);
            out.extend_from_slice(slice(self.bytes, from, n)?);
            now += n;
        }
        Some(Cow::Owned(out))
    }
}

struct Frame<'a>
{
    view: View<'a>,
    kind: u8,
    first: usize,
    signed: bool,
    name: Option<String>,
    hashed: bool,
}

fn frame<'a>(bytes: &'a [u8], fixed: &Fixed) -> Result<Frame<'a>, String>
{
    let mut at = fixed.len;
    if bytes.len() < at
    {
        return Err("its header is cut short".into());
    }
    let sectioned = bytes.get(at..at + 4) == Some(b"TAFA");
    if matches!(bytes.get(at..at + 4), Some(b"TAFF" | b"TAFA"))
    {
        at = treyarch::sections(bytes, at)
            .ok_or("its header of sections does not hold together")?
            .1;
    }
    let marker = bytes
        .get(at..)
        .and_then(|rest| rest.windows(4).position(|w| w == MARKER))
        .map(|n| at + n)
        .ok_or("no marker before its blocks")?;
    match fixed.early
    {
        true =>
        {
            let header = marker
                .checked_sub(2 * SIGNED)
                .filter(|header| *header > 0 && bytes.get(*header..header + 4) == Some(b"IWff"));
            let stitched = header.is_some() && bytes.len() - marker >= CHUNK + SIGNED;
            let view = View {
                bytes,
                base: marker,
                stitched,
            };
            let kind = view.take(marker + 4, 8).ok_or("its blocks' header is cut short")?[7];
            let name = header.and_then(|header| text(bytes, header + 0x12C, 0x40));
            Ok(Frame {
                view,
                kind,
                first: marker + 12,
                signed: header.is_some() || sectioned,
                name,
                hashed: false,
            })
        }
        false =>
        {
            let signed = bytes.get(marker + 4..marker + 8) == Some(b"IWff");
            let start = marker
                + 4
                + match signed
                {
                    true => 2 * SIGNED,
                    false => 0,
                };
            let kind = slice(bytes, start, 8).ok_or("its blocks' header is cut short")?[7];
            let name = signed.then(|| text(bytes, marker + 4 + 0x12C, 0x40)).flatten();
            let view = View {
                bytes,
                base: 0,
                stitched: false,
            };
            Ok(Frame {
                view,
                kind,
                first: start + 8,
                signed: signed || sectioned,
                name,
                hashed: signed,
            })
        }
    }
}

pub(super) fn unpack(bytes: &[u8], head: &Head) -> Result<Vec<u8>, String>
{
    if head.family == Family::Remaster
    {
        return remaster(bytes);
    }
    let fixed = fixed(head.version).ok_or_else(|| format!("version 0x{:x} is not one acts reads", head.version))?;
    let frame = frame(bytes, &fixed)?;
    let end = match fixed.early
    {
        true => head.size,
        false => None,
    };
    blocks(&frame, packed(frame.kind), end)
}

fn blocks(frame: &Frame, packed: Packed, end: Option<u64>) -> Result<Vec<u8>, String>
{
    let view = &frame.view;
    let mut zone = Vec::new();
    let (mut at, mut n) = (frame.first, 0usize);
    while view.len().saturating_sub(at) >= BLOCK
    {
        if frame.hashed && n % HASHED_EVERY == HASHED_EVERY - 1
        {
            if view.len() - at < SIGNED
            {
                break;
            }
            at += SIGNED;
        }
        if let Some(end) = end
            && zone.len() as u64 >= end
        {
            break;
        }
        let header = view
            .take(at, BLOCK)
            .ok_or_else(|| format!("blocks end inside block {n}'s header"))?;
        let field = |i: usize| u32::from_le_bytes([header[i], header[i + 1], header[i + 2], header[i + 3]]) as usize;
        let (packed_len, made, counter) = (field(0), field(4), field(8));
        if packed_len == 0
        {
            break;
        }
        if counter != 0
        {
            return Err(format!("block {n} carries an encryption counter: left as it is"));
        }
        let kept = packed_len.div_ceil(4) * 4;
        let data = view.take(at + BLOCK, kept).ok_or_else(|| format!("block {n} runs past the end"))?;
        put(&mut zone, super::block(packed, &data[..packed_len], made)?)?;
        at += BLOCK + kept;
        n += 1;
    }
    Ok(zone)
}

fn remaster(bytes: &[u8]) -> Result<Vec<u8>, String>
{
    let mut zone = Vec::new();
    let mut at = REMASTER_FROM;
    while let Some(len) = u32_at(bytes, at)
    {
        if len == 0
        {
            break;
        }
        let data = slice(bytes, at + 4, len as usize).ok_or_else(|| format!("chunk at 0x{at:x} runs past the end"))?;
        let (made, _) = inflate::deflate(data, REMASTER_CHUNK)?;
        put(&mut zone, made)?;
        at += 4 + len as usize;
    }
    Ok(zone)
}

#[cfg(test)]
mod tests
{
    use super::super::fixture::*;
    use super::super::{head, unpack};

    #[test]
    fn every_version_unpacks_in_every_packing_read_here()
    {
        let zone = zone();
        for version in [0x0B, 0x17, 0x18, 0x19]
        {
            for kind in [1, 2, 3, 5, 6, 8, 10, 12, 14, 16]
            {
                let file = iw(version, &zone, kind, Iw::default());
                assert_eq!(unpack(&file).as_deref(), Ok(&zone[..]), "version 0x{version:x}, kind {kind}");
            }
        }
        let zstd = iw(0x19, &zone, 18, Iw::default());
        assert!(unpack(&zstd).unwrap_err().contains("zstd"));
    }

    #[test]
    fn hellea_reads_real_leviathan_and_mermaid_blocks()
    {
        let mut chunk = b"abcdefgh".to_vec();
        chunk.extend([
            0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 20, 0x00, 0x00, 0x03, b'x', b'y', b'z', 0x00, 0x00, 0x02, 0xf3, 0x07, 0x00, 0x80,
        ]);
        let mut leviathan = vec![0x8c, 0x0c, 0x00, 0x00, (chunk.len() + 2) as u8, 0x88, 0x00, chunk.len() as u8];
        leviathan.extend(&chunk);
        let mut want = b"abcdefghxy".to_vec();
        for _ in 0..34
        {
            want.push(want[want.len() - 8]);
        }
        want.push(b'z');
        assert_eq!(unpack(&iw_blocks(0x18, 12, &[(&leviathan, &want)])).unwrap(), want);
        let mut chunk = b"abcdefgh".to_vec();
        chunk.extend([
            0x00, 0x00, 0x03, b'x', b'y', b'z', 0x00, 0x00, 0x02, 0x2a, 0x02, 0x01, 0x00, 0x08, 0x00, 0x00, 0x10, 0x00, 0x00, 0x00, 0x00,
            0x00,
        ]);
        let mut mermaid = vec![0x8c, 0x0a, 0x00, 0x00, (chunk.len() + 2) as u8, 0x88, 0x00, chunk.len() as u8];
        mermaid.extend(&chunk);
        let mut want = b"abcdefghxy".to_vec();
        for i in 0..5
        {
            want.push(want[10 + i - 8]);
        }
        for i in 0..29
        {
            want.push(want[i]);
        }
        want.push(b'z');
        assert_eq!(unpack(&iw_blocks(0x19, 14, &[(&mermaid, &want)])).unwrap(), want);
    }

    #[test]
    fn signed_ones_step_over_their_signature_and_hashes_unchecked()
    {
        let zone: Vec<u8> = (0..1100 * 16).map(|n: u32| (n * 7 % 253) as u8).collect();
        for version in [0x17, 0x18, 0x19]
        {
            let file = iw(
                version,
                &zone,
                1,
                Iw {
                    signed: true,
                    sections: true,
                    block: 16,
                    ..Iw::default()
                },
            );
            let head = head(&file).unwrap();
            assert_eq!((head.signed, head.name.as_deref()), (true, Some("mp_demo")));
            assert_eq!(unpack(&file).as_deref(), Ok(&zone[..]), "version 0x{version:x}");
        }
    }

    #[test]
    fn a_signed_modern_warfare_2019_one_is_stitched_past_its_hashes_every_8_mb()
    {
        let zone: Vec<u8> = (0..0x880000u32).map(|n| (n.wrapping_mul(2654435761) >> 7) as u8).collect();
        let file = iw(
            0x0B,
            &zone,
            1,
            Iw {
                signed: true,
                block: 0x30000,
                ..Iw::default()
            },
        );
        assert!(file.len() > 0x808000);
        let head = head(&file).unwrap();
        assert_eq!(
            (head.signed, head.name.as_deref(), head.size),
            (true, Some("mp_demo"), Some(zone.len() as u64))
        );
        assert_eq!(unpack(&file).unwrap(), zone);
        let small = zone[..5000].to_vec();
        assert_eq!(
            unpack(&iw(
                0x0B,
                &small,
                2,
                Iw {
                    signed: true,
                    ..Iw::default()
                }
            ))
            .unwrap(),
            small
        );
    }

    #[test]
    fn the_ps4_remaster_unpacks_from_its_deflate_chunks()
    {
        let zone: Vec<u8> = (0..0x1A000u32).map(|n| (n * 13 % 249) as u8).collect();
        assert_eq!(unpack(&remaster_file(&zone)).unwrap(), zone);
        let mut broken = remaster_file(&zone);
        broken[16] = 0xff;
        assert!(unpack(&broken).is_err());
    }

    #[test]
    fn a_header_of_sections_and_bytes_before_the_marker_are_stepped_over()
    {
        let zone = zone();
        let file = iw(
            0x18,
            &zone,
            2,
            Iw {
                sections: true,
                ..Iw::default()
            },
        );
        assert_eq!(unpack(&file).unwrap(), zone);
        let mut lost = iw(0x18, &zone, 2, Iw::default());
        let at = lost.windows(4).position(|w| w == super::MARKER).unwrap();
        lost[at] = 0;
        assert!(unpack(&lost).is_err());
        assert_eq!(head(&lost).unwrap().packed, None);
    }
}
