use crate::entropy::{arrays, entropy_at};
use crate::offsets::{low_bits, scaled, unpack};
use crate::written::{copy_start, repeat};
use crate::{Out, broken};

pub fn leviathan(mode: u32, src: &[u8], out: &mut [u8], pos: usize, count: usize) -> Out<()> {
    if mode > 5 {
        return broken("a leviathan chunk of a mode not known");
    }

    if src.len() < 13 {
        return broken("a leviathan chunk too short");
    }

    let mut s = copy_start(src, out, pos, count);
    let start = pos + s;
    let (scale, packed_offsets) = scaled(src, &mut s, count / 3)?;
    let low = low_bits(src, &mut s, scale, packed_offsets.len(), count / 3)?;
    let packed_lengths = entropy_at(src, &mut s, count / 5)?;
    let literals = match mode {
        0 | 1 => vec![entropy_at(src, &mut s, count)?],
        _ => {
            let streams = match mode {
                2 => 2,
                3 => 4,
                _ => 16,
            };

            let (used, literals) = arrays(&src[s..], count, streams)?;
            s += used;

            literals
        }
    };

    let commands = match src.get(s) {
        None => return broken("a leviathan chunk cut short before its commands"),
        Some(&b) if b & 0x80 == 0 => vec![entropy_at(src, &mut s, count)?],
        Some(0x83) => {
            let (used, commands) = arrays(&src[s + 1..], count, 8)?;
            s += 1 + used;

            commands
        }
        Some(_) => return broken("leviathan commands of a kind not known"),
    };

    let (offsets, lengths) = unpack(&src[s..], &packed_offsets, low.as_deref(), scale, &packed_lengths)?;

    Walk {
        out,
        chunk: pos,
        d: start,
        end: pos + count,
        last: -8,
    }
    .play(mode, &literals, &commands, &offsets, &lengths)
}

struct Walk<'a> {
    out: &'a mut [u8],
    chunk: usize,
    d: usize,
    end: usize,
    last: i32,
}

impl Walk<'_> {
    fn play(&mut self, mode: u32, literals: &[Vec<u8>], commands: &[Vec<u8>], offsets: &[i32], lengths: &[u32]) -> Out<()> {
        let mut recent = [-8i32; 8];
        let (mut off, mut front, mut back) = (0usize, 0usize, lengths.len());
        let mut taken = vec![0usize; literals.len()];
        let mut read = vec![0usize; commands.len()];
        let total: usize = commands.iter().map(Vec::len).sum();
        for _ in 0..total {
            let stream = match commands.len() {
                1 => 0,
                _ => (self.d - self.chunk) & 7,
            };

            let Some(&cmd) = commands[stream].get(read[stream]) else {
                return broken("a leviathan command stream that runs dry");
            };

            read[stream] += 1;
            let litlen = match (cmd >> 3) & 3 {
                3 => {
                    if front >= back {
                        return broken("a leviathan literal count that is not there");
                    }

                    front += 1;

                    lengths[front - 1] as usize
                }
                n => usize::from(n),
            };

            self.literals(mode, literals, &mut taken, litlen)?;
            let index = usize::from(cmd >> 5);
            if index == 7 {
                let Some(&o) = offsets.get(off) else {
                    return broken("a leviathan command wants an offset that is not there");
                };

                off += 1;
                recent[7] = o;
            }

            let offset = recent[index];
            recent.copy_within(0..index, 1);
            recent[0] = offset;
            self.last = offset;

            let length = match cmd & 7 {
                7 => {
                    if front >= back {
                        return broken("a leviathan match length that is not there");
                    }

                    back -= 1;

                    lengths[back] as usize + 6
                }
                n => usize::from(n) + 2,
            };

            if offset >= 0 || (-offset) as usize > self.d || self.d + length > self.end {
                return broken("a leviathan match outside what has been written");
            }

            repeat(self.out, self.d, (-offset) as usize, length);
            self.d += length;
        }

        if read.iter().zip(commands).any(|(&at, stream)| at != stream.len()) {
            return broken("leviathan commands left over");
        }

        if off != offsets.len() || front != back {
            return broken("leviathan offsets or lengths left over");
        }

        let rest = self.end - self.d;
        if rest > 0 {
            self.literals(mode, literals, &mut taken, rest)?;
        }

        if taken.iter().zip(literals).any(|(&at, stream)| at != stream.len()) {
            return broken("leviathan literals left over");
        }

        Ok(())
    }

    fn literals(&mut self, mode: u32, literals: &[Vec<u8>], taken: &mut [usize], many: usize) -> Out<()> {
        if self.d + many > self.end {
            return broken("leviathan literals past the end");
        }

        let back = (-self.last) as usize;
        if mode != 1 && mode != 4 && (self.last >= 0 || back > self.d) {
            return broken("leviathan delta literals before the start");
        }

        for i in 0..many {
            let at = self.d + i;
            let stream = match mode {
                0 | 1 => 0,
                2 => match i {
                    0 => 1,
                    _ => 0,
                },
                3 => (at - self.chunk) & 3,
                5 => (at - self.chunk) & 15,
                _ => usize::from(self.out[at - 1] >> 4),
            };

            let Some(&byte) = literals[stream].get(taken[stream]) else {
                return broken("a leviathan literal stream that runs dry");
            };

            taken[stream] += 1;
            self.out[at] = match mode {
                1 | 4 => byte,
                _ => byte.wrapping_add(self.out[at - back]),
            };
        }

        self.d += many;

        Ok(())
    }
}
