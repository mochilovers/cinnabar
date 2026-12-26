mod bits;
mod entropy;
mod huffman;
mod kraken;
mod leviathan;
mod lzb16;
mod mermaid;
mod offsets;
mod rice;
mod tans;
mod written;

use entropy::entropy;
use kraken::lz;
use leviathan::leviathan;
use lzb16::small_quanta;
use mermaid::mermaid;

const KRAKEN: u8 = 6;
const MERMAID: u8 = 10;
const LEVIATHAN: u8 = 12;
const LZB16: u8 = 2;
const QUANTUM: usize = 0x40000;
const CHUNK: usize = 0x20000;

type Out<T> = Result<T, String>;

fn broken<T>(what: &str) -> Out<T> {
    Err(format!("kraken: {what}"))
}

pub fn can_read(packed: &[u8]) -> bool {
    packed.len() >= 2 && packed[0] & 0x0f == 0x0c && matches!(packed[1] & 0x7f, KRAKEN | MERMAID | LEVIATHAN | LZB16)
}

pub fn expand(packed: &[u8], size: usize) -> Out<Vec<u8>> {
    let mut out = vec![0u8; size];
    let (mut src, mut pos, mut base) = (0usize, 0usize, 0usize);
    while pos < size {
        let Some(head) = packed.get(src..src + 2) else {
            return broken("the stream ends before a quantum's header");
        };

        if head[0] & 0x0f != 0x0c {
            return broken("a quantum header that is not oodle's");
        }

        let codec = head[1] & 0x7f;
        if !matches!(codec, KRAKEN | MERMAID | LEVIATHAN | LZB16) {
            return Err(format!(
                "oodle codec {codec} is not kraken, mermaid, leviathan or lzb16, the four read without the game's library"
            ));
        }

        if head[0] & 0x80 != 0 {
            base = pos;
        }

        let stored = head[0] & 0x40 != 0;
        let summed = head[1] & 0x80 != 0;
        src += 2;

        let left = (size - pos).min(QUANTUM);
        if stored {
            let Some(body) = packed.get(src..src + left) else {
                return broken("a stored quantum runs past the end");
            };

            out[pos..pos + left].copy_from_slice(body);
            src += left;
            pos += left;
            continue;
        }

        if codec == LZB16 {
            src = small_quanta(packed, src, &mut out, pos, pos + left, summed)?;
            pos += left;
            continue;
        }

        let top = be24(packed, src)?;
        let length = top & 0x3ffff;
        if length == 0x3ffff {
            if top >> 18 != 1 {
                return broken("a quantum header of a kind not known");
            }

            let Some(&byte) = packed.get(src + 3) else {
                return broken("a filled quantum with no byte to fill it");
            };

            out[pos..pos + left].fill(byte);
            src += 4;
            pos += left;
            continue;
        }

        let length = length as usize + 1;
        src += match summed {
            true => 6,
            false => 3,
        };

        let Some(body) = packed.get(src..src + length) else {
            return broken("a quantum runs past the end of the stream");
        };

        match length == left {
            true => out[pos..pos + left].copy_from_slice(body),
            false => quantum(codec, &mut out[base..], pos - base, pos - base + left, body)?,
        }

        src += length;
        pos += left;
    }

    Ok(out)
}

fn be24(bytes: &[u8], at: usize) -> Out<u32> {
    match bytes.get(at..at + 3) {
        Some(b) => Ok(u32::from(b[0]) << 16 | u32::from(b[1]) << 8 | u32::from(b[2])),
        None => broken("a header runs past the end"),
    }
}

fn le16(bytes: &[u8], at: usize) -> Out<usize> {
    match bytes.get(at..at + 2) {
        Some(b) => Ok(usize::from(b[0]) | usize::from(b[1]) << 8),
        None => broken("a split runs past the end"),
    }
}

fn le24(bytes: &[u8]) -> usize {
    usize::from(bytes[0]) | usize::from(bytes[1]) << 8 | usize::from(bytes[2]) << 16
}

fn quantum(codec: u8, out: &mut [u8], start: usize, end: usize, body: &[u8]) -> Out<()> {
    let (mut s, mut pos) = (0usize, start);
    while pos < end {
        let count = (end - pos).min(CHUNK);
        let src = &body[s.min(body.len())..];
        if src.len() < 4 {
            return broken("a chunk with no room for its header");
        }

        let top = be24(src, 0)?;
        if top & 0x80_0000 == 0 {
            let (used, bytes) = entropy(src, count)?;
            if bytes.len() != count {
                return broken("a chunk that came out the wrong length");
            }

            out[pos..pos + count].copy_from_slice(&bytes);
            s += used;
        } else {
            let used = (top & 0x7ffff) as usize;
            let mode = (top >> 19) & 0x0f;
            let Some(run) = src.get(3..3 + used) else {
                return broken("an lz chunk runs past its quantum");
            };

            match used.cmp(&count) {
                std::cmp::Ordering::Less => match codec {
                    KRAKEN => lz(mode, run, out, pos, count)?,
                    MERMAID => mermaid(mode, run, out, pos, count)?,
                    _ => leviathan(mode, run, out, pos, count)?,
                },
                std::cmp::Ordering::Equal if mode == 0 => out[pos..pos + count].copy_from_slice(run),
                _ => return broken("an lz chunk longer than what it makes"),
            }

            s += 3 + used;
        }

        pos += count;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_streams_come_out_whole() {
        assert_eq!(expand(&[0x8c, 0x06, 0x07, 0xff, 0xff, 0x41], 5).unwrap(), b"AAAAA");
        assert_eq!(expand(&[0xcc, 0x06, 1, 2, 3], 3).unwrap(), [1, 2, 3]);

        let runs = [0x00, b'z', b'a', b'b', 0xad, 0x01];
        let mut stream = vec![0x8c, 0x06, 0x00, 0x00, 0x0a, 0x30, 0x00, 0x2c, 0x00, 0x06];
        stream.extend(runs);
        assert_eq!(expand(&stream, 12).unwrap(), b"abzzzzzzzzzz");
        assert!(expand(&stream, 13).is_err());

        let refused = expand(&[0x8c, 0x0b, 0x00, 0x00, 0x00], 4).unwrap_err();
        assert!(refused.contains("not kraken, mermaid, leviathan or lzb16"));

        assert!(
            can_read(&stream) && can_read(&[0x8c, 0x0a]) && can_read(&[0x8c, 0x0c]) && can_read(&[0x8c, 0x02]) && !can_read(&[0x8c, 0x0b])
        );
    }

    #[test]
    fn an_lzb16_quantum_comes_out_whole() {
        let mut body = vec![0xfa];
        body.extend(b"abcdefghij");
        body.push(0x99);
        body.push(0x3f);
        body.push(17);
        body.extend(b"0123456789ABCDEFGHIJKLMNOPQRSTUV");
        body.extend([16, 0]);
        body.extend([0xf0, 0x05, 32, 0]);
        body.extend([0x02, b'y', b'z']);

        let mut want = b"abcdefghij".to_vec();
        for _ in 0..7 {
            want.push(want[want.len() - 1]);
        }

        want.extend(b"0123456789ABCDEFGHIJKLMNOPQRSTUV");
        for back in [16; 7].into_iter().chain([32; 24]) {
            want.push(want[want.len() - back]);
        }

        want.extend(b"yz");
        let size = (body.len() - 1) as u16;
        let mut stream = vec![0x8c, 0x02];
        stream.extend(size.to_be_bytes());
        stream.extend(&body);
        assert_eq!(expand(&stream, want.len()).unwrap(), want);
        assert!(expand(&stream, want.len() + 1).is_err());

        let mut far = stream.clone();
        far[2 + 2 + 1 + 10] = 0x9f;
        assert!(expand(&far, want.len()).is_ok());

        far[2 + 2 + 1 + 10] = 0xc8;
        assert!(expand(&far, want.len()).is_err());
        assert!(expand(&[0x8c, 0x02, 0x00, 0x02, 0x80, 0x01, 0x00], 5).is_err());

        let mut long = stream.clone();
        long.push(0);
        long[3] += 1;
        assert!(expand(&long, want.len()).is_err());
    }

    #[test]
    #[ignore]
    fn dumped_lzb16_blocks() {
        let Ok(dir) = std::env::var("HELLEA_LZB16") else { return };
        let (mut ok, mut why) = (0, std::collections::BTreeMap::<String, usize>::new());
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let Some(size) = name.split('.').nth(1).and_then(|size| size.parse::<usize>().ok()) else {
                continue;
            };

            match expand(&std::fs::read(entry.path()).unwrap(), size) {
                Ok(_) => ok += 1,
                Err(refused) => {
                    if why.values().sum::<usize>() < 4 {
                        eprintln!("{name}: {refused}");
                    }

                    *why.entry(refused).or_default() += 1
                }
            }
        }

        eprintln!("{ok} expand, refused: {why:?}");
        assert!(ok > 0 && why.is_empty());
    }

    fn a_leviathan_stream() -> (Vec<u8>, Vec<u8>) {
        let mut chunk = b"abcdefgh".to_vec();
        chunk.extend([0x00, 0x00, 0x01, 0x00]);
        chunk.extend([0x00, 0x00, 0x01, 20]);
        chunk.extend([0x00, 0x00, 0x03, b'x', b'y', b'z']);
        chunk.extend([0x00, 0x00, 0x02, 0xf3, 0x07]);
        chunk.extend([0x00, 0x80]);
        let mut stream = vec![0x8c, 0x0c, 0x00, 0x00, (chunk.len() + 2) as u8];
        stream.extend([0x80 | 0x08, 0x00, chunk.len() as u8]);
        stream.extend(&chunk);

        let mut want = b"abcdefghxy".to_vec();
        for _ in 0..5 + 29 {
            want.push(want[want.len() - 8]);
        }

        want.push(b'z');

        (stream, want)
    }

    #[test]
    fn a_leviathan_chunk_comes_out_whole() {
        let (mut stream, want) = a_leviathan_stream();
        assert_eq!(expand(&stream, want.len()).unwrap(), want);
        assert!(expand(&stream, want.len() + 1).is_err());

        let at = 5 + 1;
        stream[at - 1] = 0x80;
        let made = expand(&stream, want.len()).unwrap();
        assert_eq!(&made[8..10], &[b'x'.wrapping_add(b'a'), b'y'.wrapping_add(b'b')]);
    }

    fn a_mermaid_stream() -> (Vec<u8>, Vec<u8>) {
        let mut chunk = b"abcdefgh".to_vec();
        chunk.extend([0x00, 0x00, 0x03, b'x', b'y', b'z']);
        chunk.extend([0x00, 0x00, 0x02, 0x2a, 0x02]);
        chunk.extend([0x01, 0x00, 0x08, 0x00]);
        chunk.extend([0x00, 0x10, 0x00]);
        chunk.extend([0x00, 0x00, 0x00]);
        chunk.push(0x00);
        let mut stream = vec![0x8c, 0x0a, 0x00, 0x00, (chunk.len() + 2) as u8];
        stream.extend([0x80 | 0x08, 0x00, chunk.len() as u8]);
        stream.extend(&chunk);

        let mut want = b"abcdefghxy".to_vec();
        for i in 0..5 {
            want.push(want[10 + i - 8]);
        }

        for i in 0..29 {
            want.push(want[i]);
        }

        want.push(b'z');

        (stream, want)
    }

    #[test]
    fn a_mermaid_chunk_comes_out_whole() {
        let (stream, want) = a_mermaid_stream();
        assert_eq!(expand(&stream, want.len()).unwrap(), want);
        assert!(expand(&stream, want.len() + 1).is_err());
    }

    #[test]
    fn a_quantum_that_starts_the_stream_again_reads_as_its_first() {
        for (stream, want) in [a_leviathan_stream(), a_mermaid_stream()] {
            let mut twice = Vec::new();
            for &byte in b"AB" {
                twice.extend([0x8c, stream[1], 0x07, 0xff, 0xff, byte]);
            }

            let at = twice.len();
            twice.extend(&stream);
            let mut all = vec![b'A'; QUANTUM];
            all.extend(vec![b'B'; QUANTUM]);
            all.extend(&want);
            assert!(expand(&twice, all.len()).unwrap() == all);

            twice[at] = 0x0c;
            assert!(expand(&twice, all.len()).is_err());
        }
    }

    #[test]
    #[ignore]
    fn dumped_blocks() {
        let Ok(dir) = std::env::var("HELLEA_KRAKEN_DUMP") else { return };
        let (mut ok, mut bad) = (0, 0);
        for i in 0..40 {
            let Ok(packed) = std::fs::read(format!("{dir}/{i}.in")) else {
                break;
            };

            let theirs = std::fs::read(format!("{dir}/{i}.out")).unwrap();
            match expand(&packed, theirs.len()) {
                Ok(ours) if ours == theirs => ok += 1,
                Ok(_) => {
                    bad += 1;

                    eprintln!("{i}: different")
                }
                Err(why) => {
                    bad += 1;

                    eprintln!("{i}: {why}")
                }
            }
        }

        eprintln!("{ok} ok, {bad} bad");
    }
}
