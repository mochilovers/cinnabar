use crate::written::repeat;
use crate::{Out, broken};

const SMALL_QUANTUM: usize = 0x4000;

pub fn small_quanta(packed: &[u8], mut src: usize, out: &mut [u8], start: usize, end: usize, summed: bool) -> Out<usize> {
    let mut pos = start;
    while pos < end {
        let left = (end - pos).min(SMALL_QUANTUM);
        let top = be16(packed, src)?;
        let length = top & 0x3fff;
        if length == 0x3fff {
            if top >> 14 != 1 {
                return broken("an lzb16 quantum header of a kind not known");
            }

            let Some(&byte) = packed.get(src + 2) else {
                return broken("a filled lzb16 quantum with no byte to fill it");
            };

            out[pos..pos + left].fill(byte);
            src += 3;
            pos += left;
            continue;
        }

        let length = length + 1;
        src += match summed {
            true => 5,
            false => 2,
        };

        let Some(body) = packed.get(src..src + length) else {
            return broken("an lzb16 quantum runs past the end of the stream");
        };

        match length.cmp(&left) {
            std::cmp::Ordering::Equal => out[pos..pos + left].copy_from_slice(body),
            std::cmp::Ordering::Less => lzb16(body, out, pos, pos + left)?,
            std::cmp::Ordering::Greater => return broken("an lzb16 quantum longer than what it makes"),
        }

        src += length;
        pos += left;
    }

    Ok(src)
}

fn lzb16(body: &[u8], out: &mut [u8], start: usize, end: usize) -> Out<()> {
    let mut read = Bytes { data: body, at: 0 };
    let mut at = start;
    while at < end {
        let control = read.byte()?;
        let mut literals = usize::from(control & 0x0f);
        if literals == 15 {
            literals += read.count()?;
        }

        let literals = literals.min(end - at);
        let Some(run) = body.get(read.at..read.at + literals) else {
            return broken("lzb16 literals past the quantum");
        };

        out[at..at + literals].copy_from_slice(run);
        read.at += literals;
        at += literals;

        if at == end {
            break;
        }

        let (length, back) = match control >> 4 {
            15 => {
                let escape = read.byte()?;

                match escape & 0x80 {
                    0 => {
                        let back = read.word()?;
                        let more = match escape {
                            127 => read.count()?,
                            _ => 0,
                        };

                        (19 + usize::from(escape) + more, back)
                    }
                    _ => {
                        let short = usize::from(escape >> 3 & 0x0f);
                        let more = match short {
                            15 => read.count()?,
                            _ => 0,
                        };

                        (short + 4 + more, usize::from(escape & 0x07))
                    }
                }
            }
            code => (usize::from(code) + 4, read.word()?),
        };

        if back == 0 || back > at || at + length > end {
            return broken("an lzb16 match outside what has been written");
        }

        repeat(out, at, back, length);
        at += length;
    }

    match read.at == body.len() {
        true => Ok(()),
        false => broken("an lzb16 quantum with bytes left over"),
    }
}

struct Bytes<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bytes<'_> {
    fn byte(&mut self) -> Out<u8> {
        let Some(&byte) = self.data.get(self.at) else {
            return broken("an lzb16 quantum ends inside a command");
        };

        self.at += 1;

        Ok(byte)
    }

    fn word(&mut self) -> Out<usize> {
        Ok(usize::from(self.byte()?) | usize::from(self.byte()?) << 8)
    }

    fn count(&mut self) -> Out<usize> {
        let first = self.byte()?;

        match first < 0xc0 {
            true => Ok(usize::from(first)),
            false => Ok(usize::from(first & 0x3f) << 8 | usize::from(self.byte()?)),
        }
    }
}

fn be16(bytes: &[u8], at: usize) -> Out<usize> {
    match bytes.get(at..at + 2) {
        Some(b) => Ok(usize::from(b[0]) << 8 | usize::from(b[1])),
        None => broken("a quantum header runs past the end"),
    }
}
