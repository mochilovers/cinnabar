use std::borrow::Cow;
use std::fmt;

const HELD: std::ops::Range<u32> = 0xF780..0xF800;

fn held(byte: u8) -> char {
    char::from_u32(0xF700 + byte as u32).unwrap_or(char::REPLACEMENT_CHARACTER)
}

fn keep(out: &mut String, text: &str) {
    for c in text.chars() {
        match HELD.contains(&(c as u32)) {
            true => out.extend(c.encode_utf8(&mut [0; 4]).bytes().map(held)),
            false => out.push(c),
        }
    }
}

pub fn text_of(bytes: &[u8]) -> String {
    if bytes.is_ascii() {
        return String::from_utf8(bytes.to_vec()).unwrap_or_default();
    }

    let mut out = String::with_capacity(bytes.len());
    let mut rest = bytes;

    loop {
        match str::from_utf8(rest) {
            Ok(text) => {
                keep(&mut out, text);

                return out;
            }
            Err(e) => {
                let (good, bad) = rest.split_at(e.valid_up_to());
                keep(&mut out, str::from_utf8(good).unwrap_or_default());
                let cut = e.error_len().unwrap_or(bad.len());
                out.extend(bad[..cut].iter().copied().map(held));
                rest = &bad[cut..];
            }
        }
    }
}

pub fn bytes_of(text: &str) -> Vec<u8> {
    held_bytes(text).into_owned()
}

pub(crate) fn held_bytes(text: &str) -> Cow<'_, [u8]> {
    if text.is_ascii() {
        return text.as_bytes().into();
    }

    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        match HELD.contains(&(c as u32)) {
            true => out.push((c as u32 - 0xF700) as u8),
            false => out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }

    out.into()
}

pub(crate) const ENCSTR: &str = "_encstr_";

pub(crate) fn encrypted(bytes: &[u8]) -> bool {
    bytes.first().is_some_and(|b| b & 0xC0 == 0x80)
}

pub(crate) fn write_encstr(out: &mut impl fmt::Write, bytes: &[u8]) -> fmt::Result {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    out.write_str(ENCSTR)?;

    bytes.iter().try_for_each(|b| {
        out.write_char(HEX[usize::from(b >> 4)] as char)?;

        out.write_char(HEX[usize::from(b & 0xF)] as char)
    })
}

pub(crate) fn read_encstr(text: &str) -> Option<Vec<u8>> {
    let digit = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'A'..=b'F' => Some(b - b'A' + 10),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    };

    let (pairs, []) = text.strip_prefix(ENCSTR)?.as_bytes().as_chunks::<2>() else {
        return None;
    };

    let mut bytes = Vec::with_capacity(pairs.len());
    for &[high, low] in pairs {
        bytes.push(digit(high)? << 4 | digit(low)?);
    }

    Some(bytes).filter(|bytes| encrypted(bytes))
}

pub(crate) fn string_bytes(text: &str) -> Cow<'_, [u8]> {
    match read_encstr(text) {
        Some(bytes) => bytes.into(),
        None => held_bytes(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Build, Game, compile_build, decompile};

    #[test]
    fn bytes_that_are_not_utf8_come_back_unchanged() {
        assert_eq!(text_of(b"Anton\xedn"), "Anton\u{F7ED}n");
        assert_eq!(text_of("caf\u{e9}".as_bytes()), "caf\u{e9}");

        for bytes in [
            &b"Anton\xedn"[..],
            "caf\u{e9}".as_bytes(),
            "\u{F7ED}".as_bytes(),
            b"a\xc3",
            b"\xff\xfe x \xe9\x80",
        ] {
            assert_eq!(bytes_of(&text_of(bytes)), bytes);
        }
    }

    #[test]
    fn latin1_strings_round_trip_through_the_decompiler() {
        let source = text_of(b"main()\n{\n    level.name = \"Zerst\xf6rer\";\n}\n");
        for game in [Game::Iw5, Game::Iw6, Game::H1, Game::Iw8] {
            let first = compile_build(&source, "t.gsc", game, Build::Prod, &|_| None).unwrap();
            assert!(first.stack.windows(9).any(|w| w == b"Zerst\xf6rer"), "{game:?}");

            let text = decompile(&first, game).unwrap();
            assert!(text.contains("Zerst\u{F7F6}rer"), "{game:?}: {text}");

            let again = compile_build(&text, "t.gsc", game, Build::Prod, &|_| None).unwrap();
            assert_eq!((again.bytecode, again.stack), (first.bytecode, first.stack), "{game:?}");
        }
    }
}
