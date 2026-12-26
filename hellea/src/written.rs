use crate::{Out, broken};

pub fn copy_start(src: &[u8], out: &mut [u8], pos: usize, count: usize) -> usize {
    match pos {
        0 if count >= 8 => {
            out[..8].copy_from_slice(&src[..8]);

            8
        }
        _ => 0,
    }
}

pub fn copy_literals(mode: u32, out: &mut [u8], at: usize, literals: &[u8], last: i32) -> Out<()> {
    match mode {
        1 => out[at..at + literals.len()].copy_from_slice(literals),
        _ => {
            let back = (-last) as usize;
            if back > at {
                return broken("delta literals before the start");
            }

            for (i, &byte) in literals.iter().enumerate() {
                out[at + i] = byte.wrapping_add(out[at + i - back]);
            }
        }
    }

    Ok(())
}

pub fn copy_match(out: &mut [u8], at: usize, offset: isize, length: usize, end: usize) -> Out<usize> {
    let back = offset.unsigned_abs();
    if offset >= 0 || back > at || at + length > end {
        return broken("a match outside what has been written");
    }

    repeat(out, at, back, length);

    Ok(at + length)
}

pub fn repeat(out: &mut [u8], at: usize, back: usize, length: usize) {
    for i in at..at + length {
        out[i] = out[i - back];
    }
}
