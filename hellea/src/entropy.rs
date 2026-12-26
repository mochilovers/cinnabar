use crate::bits::High;
use crate::huffman::huffman;
use crate::tans::tans;
use crate::{Out, be24, broken, le16};

pub fn entropy(src: &[u8], most: usize) -> Out<(usize, Vec<u8>)> {
    if src.len() < 2 {
        return broken("an entropy block with no header");
    }

    let kind = (src[0] >> 4) & 7;
    if kind == 0 {
        let (length, head) = match src[0] >= 0x80 {
            true => ((usize::from(src[0]) << 8 | usize::from(src[1])) & 0xfff, 2),
            false => {
                let v = be24(src, 0)? as usize;
                if v & !0x3ffff != 0 {
                    return broken("a stored block with its reserved bits set");
                }

                (v, 3)
            }
        };

        let Some(body) = src.get(head..head + length) else {
            return broken("a stored block runs past the end");
        };

        if length > most {
            return broken("a stored block bigger than its room");
        }

        return Ok((head + length, body.to_vec()));
    }

    let (packed, size, head) = match src[0] >= 0x80 {
        true => {
            let v = be24(src, 0)? as usize;
            let packed = v & 0x3ff;

            (packed, packed + ((v >> 10) & 0x3ff) + 1, 3)
        }
        false => {
            let Some(b) = src.get(1..5) else {
                return broken("a long entropy header runs past the end");
            };

            let v = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize;
            let packed = v & 0x3ffff;
            let size = ((v >> 18 | usize::from(src[0]) << 14) & 0x3ffff) + 1;
            if packed >= size {
                return broken("an entropy block no smaller than what it makes");
            }

            (packed, size, 5)
        }
    };

    let Some(body) = src.get(head..head + packed) else {
        return broken("an entropy block runs past the end");
    };

    if size > most {
        return broken("an entropy block bigger than its room");
    }

    let made = match kind {
        1 => tans(body, size)?,
        2 => huffman(body, size, false)?,
        3 => runs(body, size)?,
        4 => huffman(body, size, true)?,
        5 => several(body, size)?,
        _ => return broken("an entropy block of a kind not known"),
    };

    Ok((head + packed, made))
}

pub fn entropy_at(src: &[u8], at: &mut usize, most: usize) -> Out<Vec<u8>> {
    let (used, made) = entropy(&src[*at..], most)?;
    *at += used;

    Ok(made)
}

fn several(src: &[u8], size: usize) -> Out<Vec<u8>> {
    if src.len() < 6 {
        return broken("a recursive block too short");
    }

    let mut count = src[0] & 0x7f;
    if count < 2 {
        return broken("a recursive block of fewer than two");
    }

    if src[0] & 0x80 != 0 {
        return multi_array(src, size);
    }

    let mut out = Vec::with_capacity(size);
    let mut s = 1;
    while count > 0 {
        let made = entropy_at(src, &mut s, size - out.len())?;
        out.extend_from_slice(&made);
        count -= 1;
    }

    if out.len() != size || s != src.len() {
        return broken("a recursive block that does not add up");
    }

    Ok(out)
}

fn multi_array(src: &[u8], size: usize) -> Out<Vec<u8>> {
    let (used, mut made) = arrays(src, size, 1)?;

    match (used == src.len(), made.pop()) {
        (true, Some(one)) if one.len() == size => Ok(one),
        _ => broken("a multi-array block that does not add up"),
    }
}

pub fn arrays(src: &[u8], most: usize, outputs: usize) -> Out<(usize, Vec<Vec<u8>>)> {
    let Some(&first) = src.first() else {
        return broken("a multi-array block with no header");
    };

    if first & 0x80 == 0 {
        return broken("a multi-array block without its flag");
    }

    let count = usize::from(first & 0x3f);
    let mut s = 1;
    let mut total = 0usize;
    let many = match count {
        0 => outputs,
        _ => count,
    };

    let mut arrays = Vec::with_capacity(many);
    for _ in 0..many {
        let made = entropy_at(src, &mut s, most - total)?;
        total += made.len();
        arrays.push(made);
    }

    if count == 0 {
        return Ok((s, arrays));
    }

    let q = le16(src, s)?;
    s += 2;

    let mut indexes = entropy_at(src, &mut s, usize::MAX)?;
    let every = q & 0x8000 != 0;
    let widths: Vec<u8> = match q & 0x8000 {
        0 => {
            let many = match indexes.len().checked_sub(outputs) {
                Some(many) if many > 0 => many,
                _ => return broken("a multi-array block with no runs"),
            };

            let widths = entropy_at(src, &mut s, many)?;
            if widths.len() != many || widths.iter().any(|&w| w > 16) {
                return broken("multi-array run widths that do not fit");
            }

            widths
        }
        _ => {
            let widths = indexes
                .iter()
                .map(|&t| match t & 0x0f {
                    0 => 0,
                    _ => t >> 4,
                })
                .collect();

            for index in indexes.iter_mut() {
                *index &= 0x0f;
            }

            widths
        }
    };

    let bits = q & 0x3fff;
    let Some(packed) = src.get(s..s + bits) else {
        return broken("multi-array run lengths past the end");
    };

    s += bits;
    let turned: Vec<u8> = packed.iter().rev().copied().collect();
    let mut ends = [High::new(packed), High::new(&turned)];
    let lengths: Vec<usize> = widths
        .iter()
        .enumerate()
        .map(|(i, &width)| 1usize << width | ends[i % 2].read(u32::from(width)) as usize)
        .collect();

    if ends[0].used() + ends[1].used() > packed.len() {
        return broken("multi-array run lengths that do not meet");
    }

    let mut taken = vec![0usize; count];
    let mut next = lengths.into_iter();
    let mut indexes = indexes.into_iter();
    let mut made = Vec::with_capacity(outputs);
    for _ in 0..outputs {
        let mut out = Vec::new();
        loop {
            let Some(source) = indexes.next() else {
                return broken("a multi-array block that never ends");
            };

            if source == 0 {
                if every && next.next().is_none() {
                    return broken("a multi-array nought with no length");
                }

                break;
            }

            let Some(array) = arrays.get(usize::from(source) - 1) else {
                return broken("a multi-array run from an array that is not there");
            };

            let at = &mut taken[usize::from(source) - 1];
            let Some(length) = next.next() else {
                return broken("a multi-array run with no length");
            };

            let Some(run) = array.get(*at..*at + length) else {
                return broken("a multi-array run past the end of its array");
            };

            out.extend_from_slice(run);
            *at += length;
        }

        made.push(out);
    }

    if indexes.next().is_some() || next.next().is_some() {
        return broken("a multi-array block with runs left over");
    }

    if taken.iter().zip(&arrays).any(|(&at, array)| at != array.len()) {
        return broken("a multi-array block that does not add up");
    }

    Ok((s, made))
}

fn runs(src: &[u8], size: usize) -> Out<Vec<u8>> {
    if src.len() <= 1 {
        return match src.first() {
            Some(&byte) => Ok(vec![byte; size]),
            None => broken("an empty run length block"),
        };
    }

    let commands = match src[0] {
        0 => src[1..].to_vec(),
        _ => {
            let (used, mut made) = entropy(src, usize::MAX)?;
            made.extend_from_slice(&src[used..]);

            made
        }
    };

    let (mut front, mut back) = (0usize, commands.len());
    let mut out = Vec::with_capacity(size);
    let mut fill = 0u8;
    let word = |at: usize| match at < 2 {
        true => broken("a run command cut short"),
        false => Ok(usize::from(commands[at - 2]) | usize::from(commands[at - 1]) << 8),
    };

    while front < back {
        let cmd = u32::from(commands[back - 1]);
        let (copy, run) = if cmd.wrapping_sub(1) >= 0x2f {
            back -= 1;

            ((!cmd & 0x0f) as usize, (cmd >> 4) as usize)
        } else if cmd >= 0x10 {
            let data = word(back)? - 4096;
            back -= 2;

            (data & 0x3f, data >> 6)
        } else if cmd == 1 {
            fill = commands[front];
            front += 1;
            back -= 1;

            (0, 0)
        } else if cmd >= 9 {
            let run = (word(back)? - 0x8ff) * 128;
            back -= 2;

            (0, run)
        } else {
            let copy = (word(back)? - 511) * 64;
            back -= 2;

            (copy, 0)
        };

        if front + copy > back || out.len() + copy + run > size {
            return broken("a run that goes past its room");
        }

        out.extend_from_slice(&commands[front..front + copy]);
        front += copy;
        out.resize(out.len() + run, fill);
    }

    if front != back || out.len() != size {
        return broken("a run length block that does not add up");
    }

    Ok(out)
}
