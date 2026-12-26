use crate::entropy::entropy_at;
use crate::offsets::{low_bits, scaled, unpack};
use crate::written::{copy_literals, copy_match, copy_start};
use crate::{Out, broken};

pub fn lz(mode: u32, src: &[u8], out: &mut [u8], pos: usize, count: usize) -> Out<()> {
    if mode > 1 {
        return broken("an lz chunk of a mode not known");
    }

    if src.len() < 13 {
        return broken("an lz chunk too short");
    }

    let mut s = copy_start(src, out, pos, count);
    let start = pos + s;
    if src[s] & 0x80 != 0 {
        return broken("an lz chunk with excess bytes, which hellea does not read");
    }

    let literals = entropy_at(src, &mut s, count)?;
    let commands = entropy_at(src, &mut s, count)?;
    if src.len() < s + 3 {
        return broken("an lz chunk cut short before its offsets");
    }

    let (scale, packed_offsets) = scaled(src, &mut s, commands.len())?;
    let low = low_bits(src, &mut s, scale, packed_offsets.len(), packed_offsets.len())?;
    let packed_lengths = entropy_at(src, &mut s, count >> 2)?;
    let (offsets, lengths) = unpack(&src[s..], &packed_offsets, low.as_deref(), scale, &packed_lengths)?;

    play(mode, out, start, pos + count, &literals, &commands, &offsets, &lengths)
}

#[expect(clippy::too_many_arguments)]
fn play(
    mode: u32,
    out: &mut [u8],
    start: usize,
    end: usize,
    literals: &[u8],
    commands: &[u8],
    offsets: &[i32],
    lengths: &[u32],
) -> Out<()> {
    let mut recent = [-8i32; 3];
    let mut last = -8i32;
    let (mut d, mut lit, mut off, mut len) = (start, 0usize, 0usize, 0usize);
    let next_length = |len: &mut usize| -> Out<usize> {
        let Some(&v) = lengths.get(*len) else {
            return broken("a command wants a length that is not there");
        };

        *len += 1;

        Ok(v as usize)
    };

    for &f in commands {
        let litlen = match f & 3 {
            3 => next_length(&mut len)?,
            n => usize::from(n),
        };

        let index = usize::from(f >> 6);
        let short = usize::from((f >> 2) & 0x0f);
        if d + litlen > end || lit + litlen > literals.len() {
            return broken("literals past the end");
        }

        copy_literals(mode, out, d, &literals[lit..lit + litlen], last)?;
        d += litlen;
        lit += litlen;

        let offset = match index {
            3 => {
                let Some(&o) = offsets.get(off) else {
                    return broken("a command wants an offset that is not there");
                };

                off += 1;
                recent[2] = recent[1];
                recent[1] = recent[0];

                o
            }
            i => {
                let o = recent[i];
                for k in (1..=i).rev() {
                    recent[k] = recent[k - 1];
                }

                o
            }
        };

        recent[0] = offset;
        last = offset;

        let length = match short {
            15 => 14 + next_length(&mut len)?,
            n => n + 2,
        };

        d = copy_match(out, d, offset as isize, length, end)?;
    }

    if off != offsets.len() || len != lengths.len() {
        return broken("offsets or lengths left over");
    }

    if end - d != literals.len() - lit {
        return broken("literals that do not fill the end");
    }

    copy_literals(mode, out, d, &literals[lit..], last)
}
