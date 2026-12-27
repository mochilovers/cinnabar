use crate::encoding::encrypted;

pub struct Crypt {
    pub routines: &'static [u8],
    pub turns: &'static [u8],
}

pub const ROW: usize = 254;

const GROUPS: usize = 43;

fn routine(crypt: &Crypt, kind: u8, seed: u8) -> Option<(u8, i32)> {
    let group = seed.checked_sub(6).map_or(0, |past| usize::from(past) / 6 + 1);
    let entry = crypt.routines.as_chunks::<5>().0.get(usize::from(kind & 0x3F) * GROUPS + group)?;
    let [way, key @ ..] = *entry;

    Some((way, i32::from_le_bytes(key)))
}

// context::decrypt_string
pub fn decrypt_string(crypt: &Crypt, bytes: &[u8]) -> Option<Vec<u8>> {
    let [kind, seed, size, data @ ..] = bytes else { return None };
    if usize::from(*size) != data.len() + 1 {
        return None;
    }

    let (way, mut key) = routine(crypt, *kind, *seed)?;
    let turns = match way {
        b'n' => return None,
        b'r' => crypt.turns.get(key as usize * ROW..)?,
        _ => &[],
    };

    let mut out = Vec::with_capacity(data.len());
    for (i, &byte) in data.iter().enumerate() {
        let step = i as i32;

        key = match way {
            b'r' => {
                out.push(byte.rotate_left(turns[i].into()));
                continue;
            }
            b'm' => key.wrapping_mul(256 + step) >> 8,
            b'a' => key.wrapping_add(step),
            _ => key.wrapping_sub(step),
        };

        let plain = match key as u8 {
            low if low == byte => byte,
            low => byte ^ low,
        };

        out.push(plain.rotate_right(key as u32 & 7));
    }

    Some(out).filter(|out| !out.contains(&0) && !encrypted(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iw::tables::iw8;

    fn read(bytes: &[u8]) -> Option<Vec<u8>> {
        decrypt_string(iw8().crypt().unwrap(), bytes)
    }

    #[test]
    fn each_kind_of_routine_gives_the_text_gsc_tool_gives() {
        let arrival = [0x9A, 0x87, 0x0C, 0xBA, 0xB0, 0xB0, 0x18, 0x9E, 0x98, 0xDB, 0x11, 0x8B, 0x91, 0xAB];
        let salter = [0xA2, 0x66, 0x0C, 0xE0, 0xF2, 0x3A, 0x77, 0x46, 0x7F, 0xD9, 0x89, 0xFD, 0xB5, 0x13];
        let height = [0xB2, 0x98, 0x0B, 0x28, 0xE7, 0x2E, 0xD6, 0xE9, 0x62, 0x74, 0x94, 0x2B, 0x0B];
        let length = [0x8A, 0xE9, 0x0B, 0xB5, 0xB4, 0xDC, 0xEB, 0x1B, 0x95, 0xE6, 0x9D, 0xD1, 0xD0];

        assert_eq!(read(&arrival).unwrap(), b"arrival_yaw");
        assert_eq!(read(&salter).unwrap(), b"hero_salter");
        assert_eq!(read(&height).unwrap(), b"min_height");
        assert_eq!(read(&length).unwrap(), b"min_length");
    }

    #[test]
    fn what_no_routine_fits_is_left() {
        let mut bytes = [0x9A, 0x87, 0x0C, 0xBA, 0xB0, 0xB0, 0x18, 0x9E, 0x98, 0xDB, 0x11, 0x8B, 0x91, 0xAB];
        bytes[0] = 0x90;
        assert_eq!(read(&bytes), None);

        bytes[0] = 0x9A;
        bytes[2] = 0x0D;
        assert_eq!(read(&bytes), None);
        assert_eq!(read(&[0x9A, 0x87]), None);
        assert_eq!(read(b""), None);
    }

    #[test]
    fn every_routine_takes_the_longest_string() {
        for kind in 0x80..=0xBF {
            for seed in 0..=255 {
                let mut bytes = vec![0x55; 257];
                bytes[..3].copy_from_slice(&[kind, seed, 255]);
                read(&bytes);
            }
        }
    }
}
