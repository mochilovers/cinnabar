use crate::bytes::size_at;
use crate::carve::LONGEST;
use crate::{Compiled, Game, disassemble, zlib};

pub fn write(bytecode: &[u8], stack: &[u8]) -> Vec<u8> {
    let packed = zlib::stored(stack);
    let mut out = b"GSC\0".to_vec();
    out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
    out.extend_from_slice(&(stack.len() as u32).to_le_bytes());
    out.extend_from_slice(&(bytecode.len() as u32).to_le_bytes());
    out.extend_from_slice(&packed);
    out.extend_from_slice(bytecode);

    out
}

pub fn read(bytes: &[u8]) -> Option<(&str, &[u8], usize, &[u8])> {
    let end = bytes.iter().take(256).position(|b| *b == 0)?;
    let name = str::from_utf8(&bytes[..end])
        .ok()
        .filter(|name| !name.is_empty() && name.bytes().all(|b| b.is_ascii_graphic()))?;

    let head = end + 1;
    let (packed, stack, code) = (size_at(bytes, head)?, size_at(bytes, head + 4)?, size_at(bytes, head + 8)?);
    let from = head + 12;
    let told = code > 0 || stack == 0;
    let fits = (6..=LONGEST).contains(&packed) && stack <= LONGEST && code <= LONGEST && told && bytes.len() >= from + packed + code;
    let zlib = bytes.get(from).is_some_and(|b| *b & 0x0f == 8)
        && bytes
            .get(from..)
            .and_then(|rest| rest.first_chunk())
            .is_some_and(|b| u16::from_be_bytes(*b).is_multiple_of(31));

    (fits && zlib).then(|| {
        (
            name,
            &bytes[from..from + packed],
            stack,
            &bytes[from + packed..from + packed + code],
        )
    })
}

fn parts(bytecode: &[u8], stack: Vec<u8>) -> Compiled {
    Compiled {
        bytecode: bytecode.to_vec(),
        stack,
        devmap: Vec::new(),
    }
}

fn unpacked(bytes: &[u8]) -> Result<(Compiled, bool), String> {
    let (name, packed, made, bytecode) = read(bytes).ok_or("not a .gscbin")?;
    let stack = zlib::zlib(packed, LONGEST)?;
    let whole = name.len() + 13 + packed.len() + bytecode.len() == bytes.len();

    match stack.len() == made {
        true => Ok((parts(bytecode, stack), whole)),
        false => Err("the stack length is wrong".into()),
    }
}

fn exact(bytes: &[u8]) -> Option<Compiled> {
    unpacked(bytes).ok().filter(|(_, whole)| *whole).map(|(compiled, _)| compiled)
}

pub fn mended_compiled(bytes: &[u8]) -> Option<(Vec<u8>, Compiled)> {
    let lf = |b: &[u8]| -> Option<Vec<u8>> {
        let mut i = 0;
        let mut found = false;
        while i + 1 < b.len() {
            if b[i] == b'\r' && b[i + 1] == b'\n' {
                found = true;
                break;
            }

            i += 1;
        }

        if !found {
            return None;
        }

        let mut out = Vec::with_capacity(b.len());
        out.extend_from_slice(&b[..i]);

        while i < b.len() {
            if !(b[i] == b'\r' && i + 1 < b.len() && b[i + 1] == b'\n') {
                out.push(b[i]);
            }

            i += 1;
        }

        Some(out)
    };

    let named = |b: &[u8]| -> Option<Vec<u8>> {
        let end = b.array_windows().take(256).position(|w| w == b".gsc")? + 4;
        let bare = b[..end].iter().all(|c| c.is_ascii_graphic()) && b.get(end).is_some_and(|c| *c != 0 && *c != b'b');

        bare.then(|| {
            let mut out = Vec::with_capacity(b.len() + 1);
            out.extend_from_slice(&b[..end]);
            out.push(0);
            out.extend_from_slice(&b[end..]);

            out
        })
    };

    if let Some(b) = lf(bytes)
        && let Some(c) = exact(&b)
    {
        return Some((b, c));
    }

    if let Some(n) = named(bytes) {
        if let Some(c) = exact(&n) {
            return Some((n, c));
        }

        if let Some(b) = lf(&n)
            && let Some(c) = exact(&b)
        {
            return Some((b, c));
        }
    }

    None
}

pub fn mended(bytes: &[u8]) -> Option<Vec<u8>> {
    mended_compiled(bytes).map(|(b, _)| b)
}

pub fn compiled(bytes: &[u8]) -> Result<Compiled, String> {
    let found = unpacked(bytes);

    match found {
        Ok((compiled, true)) => Ok(compiled),
        _ => match mended_compiled(bytes) {
            Some((_, compiled)) => Ok(compiled),
            None => found.map(|(compiled, _)| compiled),
        },
    }
}

pub fn listing_iw(bytecode: &[u8], stack: &[u8], game: Game) -> Result<String, String> {
    if game.acts() {
        return Err("a .gscbin is iw8's, iw9's or s4's".into());
    }

    let compiled = parts(bytecode, stack.to_vec());

    std::panic::catch_unwind(|| disassemble(&compiled, game)).map_err(|_| "not a valid script for that game".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::carve::{Kind, what};

    #[test]
    fn a_gscbin_written_in_text_mode_or_named_bare_reads_mended() {
        let mut bin = b"scripts/demo.gsc\0".to_vec();
        bin.extend_from_slice(&write(&[0x0a, 0x2e, 0x0a], b"a\nb\0")[4..]);
        let good = compiled(&bin).unwrap();
        assert_eq!(mended(&bin), None);

        let text = |b: &[u8]| {
            b.iter()
                .flat_map(|&c| if c == b'\n' { vec![b'\r', b'\n'] } else { vec![c] })
                .collect::<Vec<u8>>()
        };

        let bare = [&bin[..16], &bin[17..]].concat();
        for broken in [text(&bin), bare.clone(), text(&bare)] {
            assert_ne!(broken, bin);
            assert_eq!(mended(&broken).as_deref(), Some(&bin[..]));
            assert_eq!(what(&broken), Some(Kind::Gscbin));

            let again = compiled(&broken).unwrap();
            assert_eq!((again.bytecode, again.stack), (good.bytecode.clone(), good.stack.clone()));
        }
    }

    #[test]
    fn a_gscbin_with_nothing_in_it_reads_as_an_empty_script() {
        let empty = b"1221\0\x08\0\0\0\0\0\0\0\0\0\0\0\x78\xda\x03\0\0\0\0\x01";
        assert_eq!(what(empty), Some(Kind::Gscbin));

        let read = compiled(empty).unwrap();
        assert!(read.bytecode.is_empty() && read.stack.is_empty());

        let text = crate::decompile(&read, Game::S2).unwrap();
        assert!(text.lines().all(|line| line.is_empty() || line.starts_with("//")), "{text}");
    }

    #[test]
    fn a_gscbin_is_its_parts_and_reads_back_as_the_games_listing() {
        let bin = crate::carve::tests::built(Game::Iw8);
        let (name, packed, stack_len, bytecode) = read(&bin).unwrap();
        assert_eq!((name, bytecode.is_empty(), packed[0]), ("GSC", false, 0x78));

        let mut stack = Vec::new();
        let mut at = 2;
        loop {
            let (last, len) = (packed[at] & 1 == 1, u16::from_le_bytes([packed[at + 1], packed[at + 2]]) as usize);
            stack.extend_from_slice(&packed[at + 5..at + 5 + len]);
            at += 5 + len;

            if last {
                break;
            }
        }

        assert_eq!(stack.len(), stack_len);

        let listing = listing_iw(bytecode, &stack, Game::Iw8).unwrap();
        assert!(listing.contains("init") || listing.contains("sub_"), "{listing}");
        assert!(listing_iw(bytecode, &stack, Game::Jup).is_err());

        let mut named = b"maps/mp/demo\0".to_vec();
        named.extend_from_slice(&bin[4..]);
        assert_eq!(read(&named).map(|(name, ..)| name), Some("maps/mp/demo"));
        assert_eq!(what(&named), Some(Kind::Gscbin));
    }
}
