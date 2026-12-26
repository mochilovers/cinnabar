use crate::bytes::{u32_at, u64_at};
use crate::iw::tables::Sort;
use crate::zlib;
use std::borrow::Cow;

use super::{Family, Head, Packed, magic};

pub(super) const VERSION: u32 = 0x235;
const FRONT: usize = 28;
const STREAMED: usize = 24;
const LENGTHS: usize = 16;
const CHUNK: usize = 0x2000;
const PER_HASHES: usize = 256;
const ZONE_HEAD: usize = 16 + 7 * 8;
const ZONE_MOST: usize = 3 << 30;

pub(super) fn head(first: &[u8], bytes: &[u8]) -> Head {
    let packed = match (bytes.get(12), bytes.get(13)) {
        (Some(0), _) | (_, Some(3)) => Some(Packed::Stored),
        (_, Some(0 | 1)) => Some(Packed::Zlib),
        (_, Some(kind)) => Some(Packed::Other(*kind)),
        _ => None,
    };

    Head {
        magic: magic(first),
        version: VERSION,
        game: Some("ghosts"),
        family: Family::Ghosts,
        name: None,
        packed,
        signed: first[4] == b'0',
        locked: None,
        size: None,
        patch: false,
    }
}

pub(super) fn unpack(bytes: &[u8], head: &Head) -> Result<Vec<u8>, String> {
    let count = u32_at(bytes, 24).ok_or("its header is cut short")? as usize;
    let data = count
        .checked_mul(STREAMED)
        .and_then(|table| table.checked_add(FRONT + LENGTHS))
        .and_then(|from| bytes.get(from..))
        .ok_or("its table of streamed images runs past the file")?;

    let stream = match head.signed {
        true => Cow::Owned(unsigned(data)),
        false => Cow::Borrowed(data),
    };

    let zone = match head.packed {
        Some(Packed::Stored) => stream.into_owned(),
        Some(Packed::Zlib) => zlib::zlib(&stream, ZONE_MOST)?,
        Some(other) => return Err(format!("ghosts doesn't use this packing ({})", other.word())),
        None => return Err("its header is cut short".into()),
    };

    let said = u64_at(&zone, 0).ok_or("its zone is cut short")?;
    let held = zone.len().saturating_sub(ZONE_HEAD) as u64;

    match said == held && zone.len() >= ZONE_HEAD {
        true => Ok(zone),
        false => Err(format!("the zone says it holds {said} bytes but holds {held}")),
    }
}

fn unsigned(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut at = CHUNK.min(data.len());
    while at < data.len() {
        at = (at + CHUNK).min(data.len());
        let end = (at + CHUNK * PER_HASHES).min(data.len());
        out.extend_from_slice(&data[at..end]);
        at = end;
    }

    out
}

pub(super) fn named(name: String) -> String {
    let (stem, end) = name.rsplit_once('.').unwrap_or((name.as_str(), ""));
    let path = stem
        .parse::<u32>()
        .ok()
        .and_then(|id| crate::iw::tables::iw6().name(Sort::Token, id as u64));

    match (path, end.is_empty()) {
        (Some(path), true) => path.to_string(),
        (Some(path), false) => format!("{path}.{end}"),
        (None, _) => name,
    }
}
