use crate::bits::High;
use crate::entropy::entropy_at;
use crate::{Out, broken};

pub fn scaled(src: &[u8], at: &mut usize, most: usize) -> Out<(i32, Vec<u8>)> {
    let scale = match src[*at] & 0x80 {
        0 => 0,
        _ => {
            *at += 1;

            i32::from(src[*at - 1]) - 127
        }
    };

    Ok((scale, entropy_at(src, at, most)?))
}

pub fn low_bits(src: &[u8], at: &mut usize, scale: i32, many: usize, most: usize) -> Out<Option<Vec<u8>>> {
    if scale < 2 {
        return Ok(None);
    }

    let low = entropy_at(src, at, most)?;

    match low.len() == many {
        true => Ok(Some(low)),
        false => broken("scaled offsets without their low bits"),
    }
}

pub fn unpack(src: &[u8], packed_offsets: &[u8], low: Option<&[u8]>, scale: i32, packed_lengths: &[u8]) -> Out<(Vec<i32>, Vec<u32>)> {
    let turned: Vec<u8> = src.iter().rev().copied().collect();
    let mut b = High::new(&turned);
    let top = b.peek();
    if top < 0x2000 {
        return broken("an lz chunk whose long lengths cannot be counted");
    }

    let zeros = top.leading_zeros();
    b.skip(zeros);

    let long_count = b.read(zeros + 1) as usize - 1;
    if long_count > 512 {
        return broken("more long lengths than a chunk can hold");
    }

    let mut ends = [High::new(src), b];
    let mut offsets = Vec::with_capacity(packed_offsets.len());
    for (i, &v) in packed_offsets.iter().enumerate() {
        let r = &mut ends[i % 2];
        let offset = match scale {
            0 => -(distance(r, u32::from(v)) as i32),
            _ => {
                let n = u32::from(v >> 3);
                if n > 26 {
                    return broken("an offset too wide");
                }

                let far = (8 + u32::from(v & 7)) << n | r.read(n);

                8 - far as i32
            }
        };

        offsets.push(offset);
    }

    if let Some(low) = low {
        for (offset, &bits) in offsets.iter_mut().zip(low) {
            *offset = scale * *offset - i32::from(bits);
        }
    }

    let mut long = Vec::with_capacity(long_count);
    for i in 0..long_count {
        long.push(length(&mut ends[i % 2])?);
    }

    if ends[0].used() + ends[1].used() != src.len() {
        return broken("offset streams that do not meet");
    }

    let mut long = long.into_iter();
    let mut lengths = Vec::with_capacity(packed_lengths.len());
    for &v in packed_lengths {
        let v = match v {
            255 => match long.next() {
                Some(more) => more + 255,
                None => return broken("a long length that is not there"),
            },
            v => u32::from(v),
        };

        lengths.push(v + 3);
    }

    if long.next().is_some() {
        return broken("long lengths left over");
    }

    Ok((offsets, lengths))
}

fn distance(r: &mut High, v: u32) -> u32 {
    match v < 0xf0 {
        true => {
            let n = (v >> 4) + 4;
            let x = 1 << n | r.read(n);

            (x << 4) + (v & 0x0f) - 248
        }
        false => {
            let n = v - 0xf0 + 4;
            let x = 1 << n | r.read(n);

            8_322_816 + (x << 12) + r.read(12)
        }
    }
}

fn length(r: &mut High) -> Out<u32> {
    let top = r.peek();
    let zeros = top.leading_zeros();
    if top == 0 || zeros >= 12 {
        return broken("a long length too long");
    }

    r.skip(zeros);

    Ok(r.read(zeros + 7) - 64)
}
