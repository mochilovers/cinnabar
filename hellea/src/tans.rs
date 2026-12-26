use crate::bits::{High, Low};
use crate::rice::{fluff, ranges, rice_lengths};
use crate::{Out, broken};

#[derive(Clone, Copy, Default)]
struct Entry {
    symbol: u8,
    bits: u32,
    w: u32,
}

pub fn tans(src: &[u8], size: usize) -> Out<Vec<u8>> {
    if src.len() < 8 || size < 5 {
        return broken("a tans block too short");
    }

    let mut r = High::new(src);
    if r.bit() != 0 {
        return broken("a tans block with its reserved bit set");
    }

    let width = r.read(2) + 8;
    let (singles, weighted) = tans_table(&mut r, width)?;
    let s = r.used();
    if s >= src.len() {
        return broken("a tans table that fills its block");
    }

    let table = tans_lookup(&singles, &weighted, width);
    let body = &src[s..];
    let mut forward = Low::forward(body);
    let mut backward = Low::backward(body);
    let mut state = [0u32; 5];
    state[0] = forward.take(width);
    state[1] = backward.take(width);
    state[2] = forward.take(width);
    state[3] = backward.take(width);
    state[4] = forward.take(width);

    let body_size = size - 5;
    let mut out = Vec::with_capacity(size);
    if body_size > 0 {
        'all: loop {
            for stream in [&mut forward, &mut backward] {
                for held in state.iter_mut() {
                    let Some(entry) = table.get(*held as usize) else {
                        return broken("a tans state outside its table");
                    };

                    out.push(entry.symbol);
                    *held = stream.take(entry.bits) + entry.w;

                    if out.len() >= body_size {
                        break 'all;
                    }
                }
            }
        }
    }

    for held in state {
        if held > 0xff {
            return broken("a tans state that is not a byte at the end");
        }

        out.push(held as u8);
    }

    Ok(out)
}

fn tans_table(r: &mut High, width: u32) -> Out<(Vec<u8>, Vec<u32>)> {
    let whole = 1u32 << width;
    let (mut singles, mut weighted) = (Vec::new(), Vec::new());
    if r.bit() == 1 {
        let q = r.read(3);
        let count = r.read(8) as usize + 1;
        if count < 2 {
            return broken("a tans table of one symbol");
        }

        let fluff = fluff(r, count);
        let mut rice = vec![0u32; count + fluff + 16];
        rice_lengths(r, &mut rice[..count + fluff])?;

        let found = ranges(r, count, fluff, &rice[count..])?;
        let (mut k, mut average, mut sum) = (0usize, 6i32, 0i32);
        for (start, many) in found {
            for symbol in start..start + many {
                let extra = q + rice[k];
                k += 1;

                if extra > 15 {
                    return broken("a tans weight too wide");
                }

                let mut v = r.read(extra) as i32 + (1 << extra) - (1 << q);
                let quarter = average >> 2;
                let mut limit = 2 * quarter;
                if v <= limit {
                    v = quarter + (-(v & 1) ^ ((v as u32) >> 1) as i32);
                }

                if limit > v {
                    limit = v;
                }

                v += 1;
                average += limit - quarter;

                match v {
                    1 => singles.push(symbol as u8),
                    v if v >= 2 => weighted.push((symbol as u32) << 16 | v as u32),
                    _ => {}
                }

                sum += v;
            }
        }

        if sum != whole as i32 {
            return broken("tans weights that do not add up");
        }

        return Ok((singles, weighted));
    }

    let count = r.read(3) + 1;
    let wide = width.bit_width();
    let most = r.read(wide);
    if most == 0 || most > width {
        return broken("a tans table with no room for its steps");
    }

    let mut seen = [false; 256];
    let (mut weight, mut total) = (0u32, 0u32);
    for _ in 0..count {
        let symbol = r.read(8);
        if seen[symbol as usize] {
            return broken("a tans symbol named twice");
        }

        weight += r.read(most);
        if weight == 0 {
            return broken("a tans symbol of no weight");
        }

        seen[symbol as usize] = true;
        match weight {
            1 => singles.push(symbol as u8),
            _ => weighted.push(symbol << 16 | weight),
        }

        total += weight;
    }

    let symbol = r.read(8);
    if seen[symbol as usize] || total >= whole || whole - total < weight || whole - total <= 1 {
        return broken("a tans table whose last weight does not fit");
    }

    weighted.push(symbol << 16 | (whole - total));
    singles.sort_unstable();
    weighted.sort_unstable();

    Ok((singles, weighted))
}

fn tans_lookup(singles: &[u8], weighted: &[u32], width: u32) -> Vec<Entry> {
    let whole = 1usize << width;
    let mut table = vec![Entry::default(); whole];
    let left = whole.saturating_sub(singles.len());
    let quarter = left >> 2;
    let mut lanes = [0usize; 4];
    let mut at = quarter + usize::from(left & 3 > 0);
    lanes[1] = at;
    at += quarter + usize::from(left & 3 > 1);
    lanes[2] = at;
    at += quarter + usize::from(left & 3 > 2);
    lanes[3] = at;

    let mut put = |at: usize, entry: Entry| {
        if let Some(slot) = table.get_mut(at) {
            *slot = entry;
        }
    };

    for (i, &symbol) in singles.iter().enumerate() {
        put(left + i, Entry { symbol, bits: width, w: 0 });
    }

    let mut sum = 0usize;
    for &packed in weighted {
        let weight = (packed & 0xffff) as usize;
        let symbol = (packed >> 16) as u8;
        if weight > 4 {
            let top = weight.ilog2();
            let mut z = width - top;
            let mut entry = Entry {
                symbol,
                bits: z,
                w: ((whole - 1) & (weight << z)) as u32,
            };

            let mut add = 1u32 << z;
            let mut x = (1usize << (top + 1)) - weight;
            let mut lay = |dest: &mut usize, many: usize, entry: &mut Entry, add: u32| {
                for _ in 0..many {
                    put(*dest, *entry);
                    *dest += 1;
                    entry.w += add;
                }
            };

            for (j, dest) in lanes.iter_mut().enumerate() {
                let y = (weight + (sum.wrapping_sub(j + 1) & 3)) >> 2;
                if x >= y {
                    lay(dest, y, &mut entry, add);
                    x -= y;
                } else {
                    lay(dest, x, &mut entry, add);
                    z -= 1;
                    add >>= 1;
                    entry.bits = z;
                    entry.w = 0;
                    lay(dest, y - x, &mut entry, add);
                    x = weight;
                }
            }
        } else {
            let mut bits = ((1u32 << weight) - 1) << (sum & 3);
            bits |= bits >> 4;

            for w in weight..weight * 2 {
                let lane = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let dest = lanes[lane];
                lanes[lane] += 1;

                let top = w.ilog2();
                let bits_here = width - top;
                put(
                    dest,
                    Entry {
                        symbol,
                        bits: bits_here,
                        w: ((whole - 1) & (w << bits_here)) as u32,
                    },
                );
            }
        }

        sum += weight;
    }

    table
}
