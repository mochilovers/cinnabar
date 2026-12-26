#[inline]
pub fn hash_bytes(bytes: &[u8]) -> u64 {
    const K: u64 = 0x517cc1b727220a95;
    let mut h: u64 = bytes.len() as u64;
    let (words, rem) = bytes.as_chunks();
    for w in words {
        h = (h.rotate_left(5) ^ u64::from_le_bytes(*w)).wrapping_mul(K);
    }

    if !rem.is_empty() {
        let mut tail = 0u64;
        for (i, &b) in rem.iter().enumerate() {
            tail |= (b as u64) << (i * 8);
        }

        h = (h.rotate_left(5) ^ tail).wrapping_mul(K);
    }

    h ^= h >> 33;

    h
}

#[inline]
pub fn mix64(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51afd7ed558ccd);
    x ^= x >> 33;

    x
}

pub fn fnv(name: &str) -> u64 {
    let mut hash: u64 = 0x79D6530B0BB9B5D1;
    for mut byte in name.bytes() {
        if byte == 0 {
            break;
        }

        if byte.wrapping_sub(65) <= 25 {
            byte += 32;
        }

        hash = 0x10000000233u64.wrapping_mul(byte as u64 ^ hash);
    }

    hash
}

pub fn fnv_path(name: &str) -> u64 {
    let mut hash: u64 = 0x47F5817A5EF961BA;
    for mut byte in name.bytes() {
        if byte == 0 {
            break;
        }

        if byte == b'\\' {
            byte = b'/';
        } else if byte.wrapping_sub(65) <= 25 {
            byte += 32;
        }

        hash = 0x100000001B3u64.wrapping_mul(byte as u64 ^ hash);
    }

    hash & 0x7FFFFFFFFFFFFFFF
}
