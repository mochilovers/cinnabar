use crate::bits::{High, Low};
use crate::rice::{fluff, ranges, rice_bits, rice_lengths};
use crate::{Out, broken, le16, le24};

const PREFIX: [usize; 12] = [0, 0, 2, 6, 14, 30, 62, 126, 254, 510, 766, 1022];

pub fn huffman(src: &[u8], size: usize, halves: bool) -> Out<Vec<u8>> {
    let mut r = High::new(src);
    let mut prefix = PREFIX;
    let mut syms = [0u8; 1280];
    let count = match (r.bit(), r.bit()) {
        (0, _) => {
            r.at -= 1;

            old_lengths(&mut r, &mut syms, &mut prefix)?
        }
        (1, 0) => new_lengths(&mut r, &mut syms, &mut prefix)?,
        _ => return broken("a huffman table of a kind not known"),
    };

    let mut s = r.used();
    if count == 1 {
        return Ok(vec![syms[0]; size]);
    }

    let table = lookup(&prefix, &syms)?;

    match halves {
        false => {
            if s + 3 > src.len() {
                return broken("a huffman block too short for its split");
            }

            let split = le16(src, s)?;
            s += 2;

            three(&src[s..], split, &table, size)
        }
        true => {
            if s + 6 > src.len() {
                return broken("a huffman block too short for its splits");
            }

            let half = size.div_ceil(2);
            let split = le24(&src[s..]);
            s += 3;

            if split > src.len() - s {
                return broken("a huffman split past the end");
            }

            let mid = s + split;
            let left = le16(src, s)?;
            s += 2;

            if mid - s < left + 2 || src.len() - mid < 3 {
                return broken("a huffman split that does not fit");
            }

            let right = le16(src, mid)?;
            if src.len() - (mid + 2) < right + 2 {
                return broken("a huffman split that does not fit");
            }

            let mut out = three(&src[s..mid], left, &table, half)?;
            out.extend(three(&src[mid + 2..], right, &table, size - half)?);

            Ok(out)
        }
    }
}

fn three(src: &[u8], split: usize, table: &[(u8, u8)], size: usize) -> Out<Vec<u8>> {
    if split > src.len() {
        return broken("a huffman split past its streams");
    }

    let mut first = Low::forward(&src[..split]);
    let mut last = Low::backward(&src[split..]);
    let mut middle = Low::forward(&src[split..]);
    let mut out = Vec::with_capacity(size);
    for i in 0..size {
        let stream = match i % 3 {
            0 => &mut first,
            1 => &mut last,
            _ => &mut middle,
        };

        let (length, symbol) = table[stream.peek(11) as usize];
        stream.skip(u32::from(length));
        out.push(symbol);
    }

    if first.used() != split || last.used() + middle.used() != src.len() - split {
        return broken("huffman streams that do not meet");
    }

    Ok(out)
}

fn lookup(prefix: &[usize; 12], syms: &[u8]) -> Out<Vec<(u8, u8)>> {
    let mut lengths = [0u8; 2048];
    let mut symbols = [0u8; 2048];
    let mut slot = 0usize;
    for length in 1..=11usize {
        let (start, count) = (PREFIX[length], prefix[length] - PREFIX[length]);
        let step = 1usize << (11 - length);
        if slot + count * step > 2048 {
            return broken("huffman code lengths that overflow");
        }

        for j in 0..count {
            lengths[slot..slot + step].fill(length as u8);
            symbols[slot..slot + step].fill(syms[start + j]);
            slot += step;
        }
    }

    if slot != 2048 {
        return broken("huffman code lengths that do not fill the table");
    }

    Ok((0..2048u16)
        .map(|i| {
            let turned = usize::from(i.reverse_bits() >> 5);

            (lengths[turned], symbols[turned])
        })
        .collect())
}

fn gamma(r: &mut High) -> Out<usize> {
    let top = r.peek();
    if top & 0xff00_0000 == 0 {
        return broken("a gamma number too long");
    }

    Ok(r.read(2 * (top.leading_zeros() + 1)) as usize - 1)
}

fn old_lengths(r: &mut High, syms: &mut [u8], prefix: &mut [usize; 12]) -> Out<usize> {
    if r.bit() == 0 {
        let count = r.read(8) as usize;
        match count {
            0 => return broken("a huffman table of no symbols"),
            1 => syms[0] = r.read(8) as u8,
            _ => {
                let width = r.read(3);
                if width > 4 {
                    return broken("a sparse huffman table too wide");
                }

                for _ in 0..count {
                    let symbol = r.read(8) as u8;
                    let length = r.read(width) as usize + 1;
                    if length > 11 {
                        return broken("a huffman code longer than eleven");
                    }

                    syms[prefix[length]] = symbol;
                    prefix[length] += 1;
                }
            }
        }

        return Ok(count);
    }

    let forced = r.read(2);
    let limit = 1u32 << (31 - (20 >> forced));
    let mut skip = r.bit() == 1;
    let (mut symbol, mut total, mut average) = (0usize, 0usize, 32i32);
    loop {
        if !skip {
            symbol += gamma(r)?;
            if symbol >= 256 {
                break;
            }
        }

        skip = false;
        let mut run = gamma(r)?;
        if symbol + run > 256 {
            return broken("a huffman run past the last symbol");
        }

        total += run;
        while run > 0 {
            let top = r.peek();
            if top < limit {
                return broken("a huffman length step too long");
            }

            let zeros = top.leading_zeros();
            let v = r.read(zeros + forced + 1) as i32 + ((zeros as i32 - 1) << forced);
            let length = (-(v & 1) ^ (v >> 1)) + ((average + 2) >> 2);
            if !(1..=11).contains(&length) {
                return broken("a huffman code of no length or longer than eleven");
            }

            average = length + ((3 * average + 2) >> 2);
            syms[prefix[length as usize]] = symbol as u8;
            prefix[length as usize] += 1;
            symbol += 1;
            run -= 1;
        }

        if symbol == 256 {
            break;
        }
    }

    match symbol == 256 && total >= 2 {
        true => Ok(total),
        false => broken("a huffman table that does not cover the bytes"),
    }
}

fn new_lengths(r: &mut High, syms: &mut [u8], prefix: &mut [usize; 12]) -> Out<usize> {
    let forced = r.read(2);
    let count = r.read(8) as usize + 1;
    let fluff = fluff(r, count);
    let mut values = vec![0u32; count + fluff + 16];
    rice_lengths(r, &mut values[..count + fluff])?;
    rice_bits(r, &mut values[..count], forced)?;

    let mut sum = 0x1ei32;
    let mut lengths = Vec::with_capacity(count);
    for &value in &values[..count] {
        let v = value as i32;
        let v = -(v & 1) ^ (v >> 1);
        let length = v + (sum >> 2) + 1;
        if !(1..=11).contains(&length) {
            return broken("a huffman code of no length or longer than eleven");
        }

        lengths.push(length as usize);
        sum += v;
    }

    let mut next = lengths.into_iter();
    for (start, many) in ranges(r, count, fluff, &values[count..])? {
        for symbol in start..start + many {
            let Some(length) = next.next() else {
                return broken("huffman ranges longer than the lengths");
            };

            syms[prefix[length]] = symbol as u8;
            prefix[length] += 1;
        }
    }

    Ok(count)
}
