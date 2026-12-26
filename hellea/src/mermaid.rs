use crate::entropy::entropy_at;
use crate::written::{copy_literals, copy_match, copy_start};
use crate::{Out, broken, le16, le24};

pub fn mermaid(mode: u32, src: &[u8], out: &mut [u8], pos: usize, count: usize) -> Out<()> {
    if mode > 1 {
        return broken("a mermaid chunk of a mode not known");
    }

    if src.len() < 10 {
        return broken("a mermaid chunk too short");
    }

    let skip = copy_start(src, out, pos, count);
    let mut s = skip;
    let literals = entropy_at(src, &mut s, count)?;
    let commands = entropy_at(src, &mut s, count)?;
    let split = match count <= 0x10000 {
        true => commands.len(),
        false => {
            let split = le16(src, s)?;
            s += 2;

            if split > commands.len() {
                return broken("a mermaid command split past its commands");
            }

            split
        }
    };

    let near = match le16(src, s)? {
        0xffff => {
            s += 2;
            let high = entropy_at(src, &mut s, count >> 1)?;
            let low = entropy_at(src, &mut s, count >> 1)?;
            if low.len() != high.len() {
                return broken("near offsets whose halves differ in length");
            }

            low.iter()
                .zip(&high)
                .map(|(&low, &high)| u16::from(low) | u16::from(high) << 8)
                .collect()
        }
        many => {
            let Some(words) = src.get(s + 2..s + 2 + 2 * many) else {
                return broken("near offsets past the end");
            };

            s += 2 + 2 * many;

            words.as_chunks().0.iter().map(|w| u16::from_le_bytes(*w)).collect::<Vec<u16>>()
        }
    };

    let Some(b) = src.get(s..s + 3) else {
        return broken("a mermaid chunk cut short before its far offsets");
    };

    let sizes = le24(b);
    s += 3;

    let (mut first, mut second) = (sizes >> 12, sizes & 0xfff);
    if sizes != 0 && first == 4095 {
        first = le16(src, s)?;
        s += 2;
    }

    if sizes != 0 && second == 4095 {
        second = le16(src, s)?;
        s += 2;
    }

    let far = [
        far_offsets(src, &mut s, first, pos)?,
        far_offsets(src, &mut s, second, pos + 0x10000)?,
    ];

    let mut tape = Tape {
        literals: &literals,
        lit: 0,
        near: &near,
        next_near: 0,
        lengths: &src[s..],
        len: 0,
        recent: -8,
    };

    let end = pos + count;
    for (half, commands) in [&commands[..split], &commands[split..]].into_iter().enumerate() {
        let begin = pos + half * 0x10000;
        if begin >= end {
            break;
        }

        let start = match half {
            0 => begin + skip,
            _ => begin,
        };

        tape.half(mode, out, begin, start, (begin + 0x10000).min(end), commands, &far[half])?;
    }

    if tape.lit != literals.len() || tape.next_near != near.len() || tape.len != tape.lengths.len() {
        return broken("a mermaid chunk with literals, offsets or lengths left over");
    }

    Ok(())
}

fn far_offsets(src: &[u8], s: &mut usize, many: usize, reach: usize) -> Out<Vec<usize>> {
    let mut out = Vec::with_capacity(many);
    for _ in 0..many {
        let Some(b) = src.get(*s..*s + 3) else {
            return broken("far offsets past the end");
        };

        let mut offset = le24(b);
        *s += 3;

        if reach >= 0xc0_0000 - 1 && offset >= 0xc0_0000 {
            let Some(&top) = src.get(*s) else {
                return broken("a far offset missing its top byte");
            };

            offset += usize::from(top) << 22;
            *s += 1;
        }

        if offset > reach {
            return broken("a far offset before the start");
        }

        out.push(offset);
    }

    Ok(out)
}

struct Tape<'a> {
    literals: &'a [u8],
    lit: usize,
    near: &'a [u16],
    next_near: usize,
    lengths: &'a [u8],
    len: usize,
    recent: isize,
}

impl Tape<'_> {
    #[expect(clippy::too_many_arguments)]
    fn half(&mut self, mode: u32, out: &mut [u8], begin: usize, start: usize, end: usize, commands: &[u8], far: &[usize]) -> Out<()> {
        let (mut d, mut next_far) = (start, 0usize);
        for &flag in commands {
            match flag {
                24.. => {
                    let many = usize::from(flag & 7);
                    self.literals(mode, out, d, many, end)?;
                    d += many;

                    if flag < 0x80 {
                        self.recent = -(self.near_offset()? as isize);
                    }

                    d = copy_match(out, d, self.recent, usize::from((flag >> 3) & 0x0f), end)?;
                }
                0 => {
                    let many = self.long()? + 64;
                    self.literals(mode, out, d, many, end)?;
                    d += many;
                }
                1 => {
                    let length = self.long()? + 91;
                    self.recent = -(self.near_offset()? as isize);
                    d = copy_match(out, d, self.recent, length, end)?;
                }
                _ => {
                    let length = match flag {
                        2 => self.long()? + 29,
                        _ => usize::from(flag) + 5,
                    };

                    let Some(&offset) = far.get(next_far) else {
                        return broken("a command wants a far offset that is not there");
                    };

                    next_far += 1;
                    self.recent = (begin - offset) as isize - d as isize;
                    d = copy_match(out, d, self.recent, length, end)?;
                }
            }
        }

        if next_far != far.len() {
            return broken("far offsets left over");
        }

        self.literals(mode, out, d, end - d, end)
    }

    fn near_offset(&mut self) -> Out<u16> {
        let Some(&offset) = self.near.get(self.next_near) else {
            return broken("a command wants a near offset that is not there");
        };

        self.next_near += 1;

        Ok(offset)
    }

    fn long(&mut self) -> Out<usize> {
        let Some(&byte) = self.lengths.get(self.len) else {
            return broken("a command wants a length that is not there");
        };

        let mut length = usize::from(byte);
        if length > 251 {
            length += 4 * le16(self.lengths, self.len + 1)?;
            self.len += 2;
        }

        self.len += 1;

        Ok(length)
    }

    fn literals(&mut self, mode: u32, out: &mut [u8], at: usize, many: usize, end: usize) -> Out<()> {
        if at + many > end || self.lit + many > self.literals.len() {
            return broken("literals past the end");
        }

        copy_literals(mode, out, at, &self.literals[self.lit..self.lit + many], self.recent as i32)?;
        self.lit += many;

        Ok(())
    }
}
