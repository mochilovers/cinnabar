use crate::bits::High;
use crate::{Out, broken};

pub fn fluff(r: &mut High, count: usize) -> usize {
    if count == 256 {
        return 0;
    }

    let x = (257 - count).min(count) * 2;
    let y = (x - 1).bit_width();
    let v = (r.peek() >> (32 - y)) as usize;
    let z = (1usize << y) - x;

    match (v >> 1) >= z {
        true => {
            r.skip(y);

            v - z
        }
        false => {
            r.skip(y - 1);

            v >> 1
        }
    }
}

pub fn rice_lengths(r: &mut High, out: &mut [u32]) -> Out<()> {
    for value in out.iter_mut() {
        let mut zeros = 0u32;
        loop {
            if r.left() == 0 {
                return broken("rice lengths run past the end");
            }

            match r.bit() {
                1 => break,
                _ => zeros += 1,
            }
        }

        *value = zeros;
    }

    Ok(())
}

pub fn rice_bits(r: &mut High, out: &mut [u32], width: u32) -> Out<()> {
    if width == 0 {
        return Ok(());
    }

    if r.left() < out.len() * width as usize {
        return broken("rice bits run past the end");
    }

    for value in out.iter_mut() {
        *value = *value << width | r.read(width);
    }

    Ok(())
}

pub fn ranges(r: &mut High, count: usize, fluff: usize, gaps: &[u32]) -> Out<Vec<(usize, usize)>> {
    let mut k = 0;
    let mut symbol = 0usize;
    if fluff & 1 == 1 {
        let v = gaps[0];
        k = 1;

        if v >= 8 {
            return broken("a symbol range starting too far out");
        }

        symbol = (r.read(v + 1) + (1 << (v + 1)) - 1) as usize;
    }

    let (mut used, mut out) = (0usize, Vec::new());
    for _ in 0..fluff >> 1 {
        let (v, w) = (gaps[k], gaps[k + 1]);
        if v >= 9 || w >= 8 {
            return broken("a symbol range too wide");
        }

        let many = (r.read(v) + (1 << v)) as usize;
        let space = (r.read(w + 1) + (1 << (w + 1)) - 1) as usize;
        out.push((symbol, many));
        used += many;
        symbol += many + space;
        k += 2;
    }

    if symbol >= 256 || used >= count || symbol + count - used > 256 {
        return broken("symbol ranges past the last byte");
    }

    out.push((symbol, count - used));

    Ok(out)
}
