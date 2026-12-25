use crate::{Build, Game, compile, files};

pub(super) const SCRIPT_HASH: u64 = 0x1fe5_c0de_0000_0001;
const FOLLOWS: u64 = u64::MAX;
const SEGMENT: usize = 0x800000;
const SIGNED: usize = 0x4000;

const SOURCE: &str = "init()\n{\n    level.rounds = 3;\n    level thread watch();\n}\n\nwatch()\n{\n    wait 1;\n}\n";

pub(super) fn built(game: Game) -> Vec<u8>
{
    let compiled = compile(SOURCE, "scripts/mp/demo", game, &|_| None).unwrap();
    files(&compiled, game, Build::default()).into_iter().next().unwrap().1
}

pub(super) fn zone() -> Vec<u8>
{
    let mut zone = b"\0\0\0\0zone: ".to_vec();
    zone.extend((0..60).flat_map(|i| format!("level.rounds_{i} = {};\n", i * 7 % 13).into_bytes()));
    zone.extend(std::iter::repeat_n(0u8, 700));
    zone.extend((0..3000u32).map(|n| (n.wrapping_mul(2654435761) >> 13) as u8));
    zone
}

#[derive(Clone, Copy)]
enum Pack
{
    Stored,
    Zlib,
    Lz4,
    Oodle(u8),
    Junk,
}

fn pack(how: Pack, data: &[u8]) -> Vec<u8>
{
    match how
    {
        Pack::Stored => data.to_vec(),
        Pack::Zlib => crate::zlib_stored(data),
        Pack::Lz4 => lz4_literals(data),
        Pack::Oodle(codec) => data
            .chunks(0x40000)
            .flat_map(|quantum| [0xcc, codec].into_iter().chain(quantum.iter().copied()))
            .collect(),
        Pack::Junk => vec![0x28, 0xb5, 0x2f, 0xfd, 1, 2, 3],
    }
}

fn treyarch_pack(kind: u8) -> Pack
{
    match kind
    {
        0 | 5..=7 => Pack::Stored,
        1 | 2 => Pack::Zlib,
        3 | 4 => Pack::Lz4,
        8 => Pack::Oodle(0x06),
        9 | 10 => Pack::Oodle(0x0a),
        11 => Pack::Oodle(0x05),
        _ => Pack::Junk,
    }
}

fn iw_pack(kind: u8) -> Pack
{
    match kind
    {
        1 => Pack::Stored,
        2 | 3 | 8..=11 => Pack::Zlib,
        4 | 5 => Pack::Lz4,
        6 | 7 => Pack::Oodle(0x06),
        12 | 13 => Pack::Oodle(0x0c),
        14..=17 => Pack::Oodle(0x0a),
        _ => Pack::Junk,
    }
}

pub(super) fn deflate_stored(data: &[u8]) -> Vec<u8>
{
    if data.is_empty()
    {
        return vec![1, 0, 0, 0xff, 0xff];
    }
    let mut out = Vec::new();
    let mut chunks = data.chunks(0xffff).peekable();
    while let Some(chunk) = chunks.next()
    {
        out.push(u8::from(chunks.peek().is_none()));
        out.extend((chunk.len() as u16).to_le_bytes());
        out.extend((!(chunk.len() as u16)).to_le_bytes());
        out.extend(chunk);
    }
    out
}

fn lz4_literals(data: &[u8]) -> Vec<u8>
{
    let mut out = vec![(data.len().min(15) as u8) << 4];
    if data.len() >= 15
    {
        let mut rest = data.len() - 15;
        while rest >= 255
        {
            out.push(255);
            rest -= 255;
        }
        out.push(rest as u8);
    }
    out.extend(data);
    out
}

fn stream_header(out: &mut Vec<u8>, packed: usize, made: usize, kept: usize)
{
    let at = out.len();
    for field in [packed, made, kept, at]
    {
        out.extend((field as u32).to_le_bytes());
    }
}

fn streams(out: &mut Vec<u8>, blocks: &[(Vec<u8>, usize)], pad: Option<usize>)
{
    for (n, (packed, made)) in blocks.iter().enumerate()
    {
        if pad == Some(n)
        {
            let at = out.len();
            stream_header(out, 0, 0, 0);
            out.resize((at + 16).div_ceil(SEGMENT) * SEGMENT, 0);
        }
        let kept = packed.len().div_ceil(4) * 4;
        stream_header(out, packed.len(), *made, kept);
        out.extend(packed);
        out.resize(out.len() + kept - packed.len(), 0);
    }
    stream_header(out, 0, 0, 0);
    out.extend([0u8; 0x40]);
}

fn chunked(zone: &[u8], how: Pack, block: usize) -> Vec<(Vec<u8>, usize)>
{
    zone.chunks(block).map(|chunk| (pack(how, chunk), chunk.len())).collect()
}

fn t78_header(version: u32, kind: u8, encrypted: bool, size: usize) -> Vec<u8>
{
    let (len, size_at, name_at, signature_at) = match version
    {
        0x132 => (0x1F8, 0x50, 0xA8, 0xE8),
        0x1FB | 0x251 => (0x248, 0x90, 0xF8, 0x138),
        0x265 => (0x638, 0x490, 0x4E8, 0x528),
        _ => (0x840, 0x490, 0x6F0, 0x730),
    };
    let mut out = vec![0u8; len];
    out[..8].copy_from_slice(b"TAff0000");
    out[8..12].copy_from_slice(&version.to_le_bytes());
    out[0xD] = kind;
    out[0xF] = u8::from(encrypted);
    out[0x2C..0x32].copy_from_slice(b"linker");
    out[size_at..size_at + 8].copy_from_slice(&(size as u64).to_le_bytes());
    out[name_at..name_at + 9].copy_from_slice(b"common_mp");
    out[signature_at..signature_at + 4].fill(0x5a);
    out
}

pub(super) fn t78(version: u32, zone: &[u8], kind: u8, encrypted: bool) -> Vec<u8>
{
    let mut out = t78_header(version, kind, encrypted, zone.len());
    match version
    {
        0x132 =>
        {
            for chunk in zone.chunks(0x400)
            {
                let packed = deflate_stored(chunk);
                out.extend((packed.len() as u32).to_le_bytes());
                out.extend(packed);
            }
            out.extend(0u32.to_le_bytes());
        }
        _ => streams(&mut out, &chunked(zone, treyarch_pack(kind), 0x400), None),
    }
    out
}

pub(super) fn t78_blocks(version: u32, kind: u8, blocks: &[(&[u8], &[u8])]) -> Vec<u8>
{
    let size = blocks.iter().map(|(_, made)| made.len()).sum();
    let mut out = t78_header(version, kind, false, size);
    let blocks: Vec<(Vec<u8>, usize)> = blocks.iter().map(|(packed, made)| (packed.to_vec(), made.len())).collect();
    streams(&mut out, &blocks, None);
    out
}

pub(super) fn t78_padded(zone: &[u8]) -> Vec<u8>
{
    let mut out = t78_header(0x27F, 0, false, zone.len());
    streams(&mut out, &chunked(zone, Pack::Stored, 0x400), Some(2));
    out
}

pub(super) fn cold_war(zone: &[u8], kind: u8, encrypted: bool) -> Vec<u8>
{
    let mut info = vec![0u8; 0x150];
    info[..7].copy_from_slice(b"zm_demo");
    info[0x40..0x44].fill(0x5a);
    let sections: [(u32, Vec<u8>); 6] = [
        (0x39CB_44F1, 0x64u32.to_le_bytes().to_vec()),
        (0x2C23_81CF, vec![0, kind, 0, u8::from(encrypted)]),
        (0x37F9_D612, vec![0u8; 64]),
        (0x66C6_5056, vec![0u8; 13 * 8]),
        (
            0x0F99_2DFE,
            [zone.len() as u64, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect(),
        ),
        (0xC770_8CDA, info),
    ];
    let mut out = b"TAFF".to_vec();
    out.extend((sections.len() as u32).to_le_bytes());
    for (tag, body) in &sections
    {
        out.extend(tag.to_le_bytes());
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body);
    }
    streams(&mut out, &chunked(zone, treyarch_pack(kind), 0x400), None);
    out
}

#[derive(Clone, Copy, Default)]
pub(super) struct Iw
{
    pub encrypted: bool,
    pub counter: bool,
    pub signed: bool,
    pub sections: bool,
    pub block: usize,
}

pub(super) fn iw(version: u32, zone: &[u8], kind: u8, opts: Iw) -> Vec<u8>
{
    let block = match opts.block
    {
        0 => 0x400,
        block => block,
    };
    iw_file(version, zone.len(), kind, &chunked(zone, iw_pack(kind), block), opts)
}

pub(super) fn iw_blocks(version: u32, kind: u8, blocks: &[(&[u8], &[u8])]) -> Vec<u8>
{
    let size = blocks.iter().map(|(_, made)| made.len()).sum();
    let blocks: Vec<(Vec<u8>, usize)> = blocks.iter().map(|(packed, made)| (packed.to_vec(), made.len())).collect();
    iw_file(version, size, kind, &blocks, Iw::default())
}

fn signed_header() -> Vec<u8>
{
    let mut header = vec![0u8; SIGNED];
    header[..8].copy_from_slice(b"IWff\x00100");
    header[0x2C..0x30].fill(0x5a);
    header[0x12C..0x133].copy_from_slice(b"mp_demo");
    header
}

fn iw_file(version: u32, size: usize, kind: u8, blocks: &[(Vec<u8>, usize)], opts: Iw) -> Vec<u8>
{
    let (len, size_at, cipher) = match version
    {
        0x0B => (0x88, 0x20, 0x70),
        0x17 => (0xD8, 0x30, 0xC0),
        _ => (0xE0, 0x38, 0xC8),
    };
    let mut out = vec![0u8; len];
    out[..8].copy_from_slice(b"IWff\x00100");
    out[8..12].copy_from_slice(&version.to_le_bytes());
    out[12..16].copy_from_slice(&1u32.to_le_bytes());
    out[size_at..size_at + 8].copy_from_slice(&(size as u64).to_le_bytes());
    if opts.encrypted
    {
        out[cipher] = 1;
        out[cipher + 4..cipher + 20].fill(0x77);
    }
    if opts.sections
    {
        out.extend(b"TAFF");
        out.extend(2u32.to_le_bytes());
        for (tag, body) in [(0x8030_10a3u32, vec![0x11u8; 16]), (0x92c0_16b3, vec![0u8; 0x28])] {
            out.extend(tag.to_le_bytes());
            out.extend((body.len() as u32).to_le_bytes());
            out.extend(body);
        }
    }
    let early = version == 0x0B;
    match early && opts.signed
    {
        true =>
        {
            out.extend(signed_header());
            out.extend(vec![0u8; SIGNED]);
        }
        false => out.extend([0xEE; 5]),
    }
    let mut stream = vec![0x02, b'I', b'W', b'C'];
    if opts.signed && !early
    {
        stream.extend(signed_header());
        stream.extend(vec![0u8; SIGNED]);
    }
    stream.extend([0, 0, 0, 0, 0, 0, 0, kind]);
    for (n, (packed, made)) in blocks.iter().enumerate()
    {
        if opts.signed && !early && n % 0x200 == 0x1ff
        {
            stream.extend(vec![0x99u8; SIGNED]);
        }
        let counter = match opts.counter
        {
            true => n as u32 + 1,
            false => 0,
        };
        for field in [packed.len() as u32, *made as u32, counter]
        {
            stream.extend(field.to_le_bytes());
        }
        stream.extend(packed);
        stream.resize(stream.len() + packed.len().div_ceil(4) * 4 - packed.len(), 0);
    }
    stream.extend([0u8; 12]);
    match early && opts.signed
    {
        true =>
        {
            for chunk in stream.chunks(SEGMENT)
            {
                out.extend(chunk);
                if chunk.len() == SEGMENT
                {
                    out.extend(vec![0x99u8; SIGNED]);
                }
            }
        }
        false => out.extend(stream),
    }
    out
}

pub(super) fn iw_patch(version: u32) -> Vec<u8>
{
    let mut out = vec![0u8; 0x100];
    out[..8].copy_from_slice(b"IWffd100");
    out[8..12].copy_from_slice(&version.to_le_bytes());
    out
}

pub(super) fn remaster_file(zone: &[u8]) -> Vec<u8>
{
    let mut out = b"IWff\x00100".to_vec();
    out.extend(0x1D9u32.to_le_bytes());
    out.extend(1u32.to_le_bytes());
    for chunk in zone.chunks(0xBFC0)
    {
        let packed = deflate_stored(chunk);
        out.extend((packed.len() as u32).to_le_bytes());
        out.extend(packed);
    }
    out.extend([0u8; 12]);
    out
}

pub(super) fn black_ops_2() -> Vec<u8>
{
    let mut out = vec![0u8; 0x138];
    out[..8].copy_from_slice(b"TAff0100");
    out[8..12].copy_from_slice(&0x93u32.to_le_bytes());
    out[0xC..0x12].copy_from_slice(b"linker");
    out[0x18..0x21].copy_from_slice(b"common_mp");
    out[0x38..].fill(0x77);
    out.extend((0..0x200u32).map(|n| (n.wrapping_mul(2654435761) >> 17) as u8));
    out
}

pub(super) fn treyarch_object(vm: u8, name: u64, len: usize) -> Vec<u8>
{
    let mut object = vec![0x80, b'G', b'S', b'C', b'\r', b'\n', 0, vm];
    object.extend(0x1234_5678u32.to_le_bytes());
    object.extend(0u32.to_le_bytes());
    object.extend(name.to_le_bytes());
    object.extend((object.len()..len).map(|n| (n * 37 % 251) as u8));
    object
}

pub(super) fn treyarch_debug(len: usize) -> Vec<u8>
{
    let mut object = vec![0x80, b'G', b'D', b'B', b'\r', b'\n', 0, 0x12];
    object.extend((object.len()..len).map(|n| (n * 11 % 251) as u8));
    object
}

fn pad_to(zone: &mut Vec<u8>, align: usize)
{
    zone.resize(zone.len().div_ceil(align) * align, 0);
}

pub(super) fn put_tree(zone: &mut Vec<u8>, name: &str, object: &[u8])
{
    zone.extend(FOLLOWS.to_le_bytes());
    zone.extend((object.len() as u32).to_le_bytes());
    zone.extend(0u32.to_le_bytes());
    zone.extend(FOLLOWS.to_le_bytes());
    zone.extend(name.as_bytes());
    zone.push(0);
    zone.extend(object);
    zone.push(0);
}

pub(super) fn put_debug_tree(zone: &mut Vec<u8>, name: &str, debug: &[u8], source: &[u8])
{
    zone.extend(FOLLOWS.to_le_bytes());
    zone.extend((debug.len() as u32).to_le_bytes());
    zone.extend((source.len() as u32).to_le_bytes());
    zone.extend(FOLLOWS.to_le_bytes());
    zone.extend(FOLLOWS.to_le_bytes());
    zone.extend(name.as_bytes());
    zone.push(0);
    zone.extend(debug);
    zone.push(0);
    zone.extend(source);
    zone.push(0);
}

fn object_name(object: &[u8]) -> [u8; 8]
{
    object[0x10..0x18].try_into().unwrap()
}

pub(super) fn put_t8_object(zone: &mut Vec<u8>, object: &[u8])
{
    zone.extend(object_name(object));
    zone.extend(0u64.to_le_bytes());
    zone.extend(FOLLOWS.to_le_bytes());
    zone.extend((object.len() as u32).to_le_bytes());
    zone.extend(0u32.to_le_bytes());
    pad_to(zone, 32);
    zone.extend(object);
    zone.push(0);
}

pub(super) fn put_cw_object(zone: &mut Vec<u8>, object: &[u8])
{
    zone.extend(object_name(object));
    zone.extend(FOLLOWS.to_le_bytes());
    zone.extend((object.len() as u32).to_le_bytes());
    zone.extend(0u32.to_le_bytes());
    pad_to(zone, 32);
    zone.extend(object);
    zone.push(0);
}

pub(super) fn put_iw_object(zone: &mut Vec<u8>, name: u64, object: &[u8])
{
    zone.extend(name.to_le_bytes());
    zone.extend((object.len() as u32).to_le_bytes());
    zone.extend(0u32.to_le_bytes());
    zone.extend(FOLLOWS.to_le_bytes());
    zone.extend(object);
}

pub(super) fn put_script_file(zone: &mut Vec<u8>, name: Option<&str>, gscbin: &[u8])
{
    let (_, packed, made, bytecode) = crate::carve::gscbin(gscbin).unwrap();
    let hash = match name
    {
        Some(_) => FOLLOWS,
        None => SCRIPT_HASH,
    };
    zone.extend(hash.to_le_bytes());
    for len in [packed.len(), made, bytecode.len(), 0]
    {
        zone.extend((len as u32).to_le_bytes());
    }
    zone.extend((FOLLOWS - 1).to_le_bytes());
    zone.extend(FOLLOWS.to_le_bytes());
    if let Some(name) = name
    {
        zone.extend(name.as_bytes());
        zone.push(0);
    }
    zone.extend(packed);
    zone.extend(bytecode);
}

pub(super) fn put_remaster_script(zone: &mut Vec<u8>, name: &str, text: &[u8])
{
    let packed = crate::zlib_stored(text);
    zone.extend(name.as_bytes());
    zone.push(0);
    zone.extend((text.len() as u32).to_le_bytes());
    zone.extend((packed.len() as u32).to_le_bytes());
    zone.extend(packed);
}

const GHOSTS_CHUNK: usize = 0x2000;

pub(super) fn ghosts_zone(holds: &[u8]) -> Vec<u8>
{
    let mut zone = (holds.len() as u64).to_le_bytes().to_vec();
    zone.extend([0u8; 8]);
    zone.extend((0..7u64).flat_map(|n| (n * 0x100).to_le_bytes()));
    zone.extend(holds);
    zone
}

pub(super) fn ghosts(zone: &[u8], signed: bool, stored: bool) -> Vec<u8>
{
    let mut file = match signed
    {
        true => b"IWff0100".to_vec(),
        false => b"IWffu100".to_vec(),
    };
    file.extend(0x235u32.to_le_bytes());
    file.extend([1, if stored { 3 } else { 0 }, 8, 4]);
    file.extend([0u8; 8]);
    file.extend(2u32.to_le_bytes());
    file.extend([0x5a; 2 * 24]);
    file.extend([0u8; 16]);
    let stream = match stored
    {
        true => zone.to_vec(),
        false => crate::zlib_stored(zone),
    };
    match signed
    {
        false => file.extend(stream),
        true =>
        {
            file.extend(vec![0xa5; GHOSTS_CHUNK]);
            for run in stream.chunks(GHOSTS_CHUNK * 256)
            {
                file.extend(vec![0x3c; GHOSTS_CHUNK]);
                file.extend(run);
            }
        }
    }
    file
}
