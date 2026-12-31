const IV_DEFAULT: u64 = 0x100000001b3;
const IV_32_DEFAULT: u64 = 0x1000193;
const IV_TYPE2: u64 = 0x10000000233;
const IV_TYPE3: u64 = 0x100000002C1;
const IV_TEXT: u64 = 0x10000000193;
const FNV1A_PRIME: u64 = 0xcbf29ce484222325;
const FNV1A_32_PRIME: u64 = 0x811C9DC5;
const FNV1A_32_T7_PRIME: u64 = 0x4B9ACE2F;
const FNV1A_IW_ASSET_PRIME: u64 = 0x47F5817A5EF961BA;
const FNV1A_IW_SCR_PRIME: u64 = 0x79D6530B0BB9B5D1;
const FNV1A_IW_DVAR_OFFSET: u64 = 0xD86A3B09566EBAAC;
const XHASHSEC_DVAR_STR: &[u8] = b"q6n-+7=tyytg94_*";
const FNV1A_T10_SCR_OFFSET: u64 = 0x1C2F2E3C8A257D07;
const XHASHSEC_T10_SCR_STR: &[u8] = b"zt@f3yp(d[kkd=_@";
const FNV1A_T10_OMNVAR_OFFSET: u64 = 0xCBF28CE593123345;
const XHASHSEC_T10_OMNVAR_STR: &[u8] = b"gvbs9*vpm@mh@krh";

pub const MASK60: u64 = 0x0FFF_FFFF_FFFF_FFFF;
pub const MASK63: u64 = 0x7FFF_FFFF_FFFF_FFFF;
const MASK32: u64 = 0xFFFF_FFFF;

const fn lowerc(c: u8) -> u64 {
    let c = match c {
        b'A'..=b'Z' => c + 32,
        b'\\' => b'/',
        _ => c,
    };

    c as i8 as i64 as u64
}

const fn fnv(text: &[u8], start: u64, iv: u64) -> u64 {
    let mut hash = start;
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        if c == 0 {
            break;
        }

        hash = (hash ^ lowerc(c)).wrapping_mul(iv);
        i += 1;
    }

    hash
}

// hash::Hash64
pub const fn hash64(text: &[u8]) -> u64 {
    fnv(text, FNV1A_PRIME, IV_DEFAULT) & MASK63
}

// hash::HashJupScr
pub const fn jup_scr(text: &[u8]) -> u64 {
    fnv(text, FNV1A_IW_SCR_PRIME, IV_TYPE2)
}

// hash::HashIWAsset
pub const fn iw_asset(text: &[u8]) -> u64 {
    fnv(text, FNV1A_IW_ASSET_PRIME, IV_DEFAULT) & MASK63
}

// hash::HashX32
pub const fn x32(text: &[u8]) -> u64 {
    fnv(text, FNV1A_32_PRIME, IV_32_DEFAULT) & MASK63 & MASK32
}

// hash::Hash64A
pub const fn hash64a(text: &[u8]) -> u64 {
    fnv(text, FNV1A_PRIME, IV_DEFAULT)
}

// hash::HashSecure
const fn secure(key: &[u8], start: u64, text: &[u8], iv: u64) -> u64 {
    match text.split_first() {
        Some((&first, rest)) if first != 0 => fnv(rest, fnv(key, (start ^ lowerc(first)).wrapping_mul(iv), iv), iv),
        _ => 0,
    }
}

// hash::HashIWDVar
pub const fn iw_dvar(text: &[u8]) -> u64 {
    secure(XHASHSEC_DVAR_STR, FNV1A_IW_DVAR_OFFSET, text, IV_TYPE2)
}

// hash::HashT10Scr
pub const fn t10_scr(text: &[u8]) -> u64 {
    secure(XHASHSEC_T10_SCR_STR, FNV1A_T10_SCR_OFFSET, text, IV_TYPE2)
}

// hash::HashT10OmnVar
pub const fn t10_omnvar(text: &[u8]) -> u64 {
    secure(XHASHSEC_T10_OMNVAR_STR, FNV1A_T10_OMNVAR_OFFSET, text, IV_TYPE3)
}

// hash::HashT7
pub const fn t7(text: &[u8]) -> u64 {
    (fnv(text, FNV1A_32_T7_PRIME, IV_32_DEFAULT) as u32).wrapping_mul(IV_32_DEFAULT as u32) as u64
}

// hash::HashT89Scr
pub const fn t89_scr(text: &[u8]) -> u64 {
    let mut hash = FNV1A_32_T7_PRIME as u32;
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        if c == 0 {
            break;
        }

        let sum = hash.wrapping_add(lowerc(c) as u32);
        let mixed = sum ^ (sum << 10);
        hash = mixed.wrapping_add(mixed >> 6);
        i += 1;
    }

    let nine = hash.wrapping_mul(9);

    0x8001u32.wrapping_mul(nine ^ (nine >> 11)) as u64
}

pub const fn text(text: &[u8]) -> u64 {
    let mut hash = FNV1A_PRIME;
    let mut i = 0;
    while i < text.len() && text[i] != 0 {
        hash = (hash ^ text[i] as u64).wrapping_mul(IV_TEXT);
        i += 1;
    }

    hash
}

pub fn text_or_pattern(name: &[u8]) -> u64 {
    text_pattern(name).unwrap_or_else(|| text(name))
}

pub fn text_pattern(name: &[u8]) -> Option<u64> {
    pattern(name).filter(|_| name.starts_with(b"hash_"))
}

// hash::TryHashPattern
pub fn pattern(text: &[u8]) -> Option<u64> {
    if text.is_empty() || text[0] == 0 {
        return Some(0);
    }

    let rest = match text[0] {
        b'v' => text.strip_prefix(b"var_")?,
        b'e' => text.strip_prefix(b"event_")?,
        b'f' => text.strip_prefix(b"function_").or_else(|| text.strip_prefix(b"file_"))?,
        b'n' => text.strip_prefix(b"namespace_")?,
        b's' => text.strip_prefix(b"script_")?,
        b'h' => text.strip_prefix(b"hash_")?,
        _ => return None,
    };

    let ends: [&[u8]; 4] = [b".gsc", b".csc", b"\\", b"/"];
    let bare = ends.iter().find_map(|end| rest.strip_suffix(*end)).unwrap_or(rest);
    let digits = bare.strip_prefix(b"0x").or_else(|| bare.strip_prefix(b"0X")).unwrap_or(bare);
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }

    let digits = str::from_utf8(digits).ok()?;

    Some(u64::from_str_radix(digits, 16).unwrap_or(u64::MAX))
}

// VmInfo::HashField
pub fn field(text: &str) -> u64 {
    field_by(text, jup_scr)
}

// VmInfo::HashField
pub fn t10_field(text: &str) -> u64 {
    field_by(text, t10_scr)
}

fn field_by(text: &str, scr: fn(&[u8]) -> u64) -> u64 {
    let bytes = text.as_bytes();
    if bytes.first().is_none_or(|&c| c == 0) {
        return 0;
    }

    pattern(bytes).unwrap_or_else(|| scr(bytes))
}

// VmInfo::HashField
pub fn t9_field(text: &str) -> u64 {
    field_by(text, t89_scr)
}

// VmInfo::HashPath
pub fn t9_path(text: &str) -> u64 {
    field_by(text, hash64)
}

// VmInfo::HashPath
pub fn path(text: &str) -> u64 {
    field_by(text, iw_asset)
}

pub fn std_hash(bytes: &[u8]) -> u64 {
    std_hash_on(FNV1A_PRIME, bytes)
}

pub fn std_hash_on(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash = (hash ^ b as u64).wrapping_mul(IV_DEFAULT);
    }

    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_follow_their_definitions() {
        assert_eq!(hash64(b"a"), 0xaf63dc4c8601ec8c & MASK63);
        assert_eq!(hash64(b""), FNV1A_PRIME & MASK63);
        assert_eq!(jup_scr(b"Main"), jup_scr(b"main"));
        assert_eq!(iw_asset(b"scripts\\mp\\utility.gsc"), iw_asset(b"scripts/mp/utility.gsc"));

        let high = (FNV1A_IW_SCR_PRIME ^ 0xFFFF_FFFF_FFFF_FFC3).wrapping_mul(IV_TYPE2);
        assert_eq!(jup_scr(&[0xC3]), high);
        assert_eq!(x32(b"a"), 0xe40c292c);
        assert_eq!(iw_dvar(b""), 0);
    }

    #[test]
    fn hashes_are_acts_own() {
        let ways: [fn(&[u8]) -> u64; 9] = [t7, t89_scr, t10_scr, jup_scr, t10_omnvar, iw_dvar, iw_asset, hash64a, x32];
        let rows: [(&str, [u64; 9]); 3] = [
            (
                "main",
                [
                    0xd290ebfa,
                    0xfb7d78f8,
                    0xa162a529a3f7947b,
                    0xc92dd50e8e081414,
                    0x53ed58a2eb35f982,
                    0x7206ccb3e9fe7c63,
                    0x73821445c8456ad3,
                    0x1f5962a2ce9803c8,
                    0xea90e208,
                ],
            ),
            (
                "IPrintLnBold",
                [
                    0x2e4b8c78,
                    0x61f222e,
                    0x970946cc75e015f5,
                    0xd55733a782411736,
                    0x8881b81e9ff32b56,
                    0x6a5a38d7a514198d,
                    0x3ba2f97becbe06c5,
                    0xc9f257ff4c8b5002,
                    0xb5510f22,
                ],
            ),
            (
                "scripts\\mp\\x.gsc",
                [
                    0xc10d38ff,
                    0xccd78115,
                    0x7b79cd148fbaf278,
                    0xd1f882156ae175df,
                    0x402a212ee920dd49,
                    0x999877d61fb025c4,
                    0x4a0a65f4fb4a3ae4,
                    0x26b50f782ec8ac43,
                    0xaa057643,
                ],
            ),
        ];

        for (name, wants) in rows {
            for (i, (way, want)) in ways.iter().zip(wants).enumerate() {
                assert_eq!(way(name.as_bytes()), want, "{name} {i}");
            }

            assert_eq!(hash64(name.as_bytes()), wants[7] & MASK63);
        }
    }

    #[test]
    fn a_text_is_hashed_as_it_is() {
        assert_eq!(text(b""), 0xcbf29ce484222325);
        assert_eq!(text(b"_a"), 0xfac2c5f6bddd49bd);
        assert_eq!(text(b"default"), 0x7038dec66d8275be);
        assert_eq!(text(b"MOD_MELEE"), 0xa5123f4d02745600);
        assert_ne!(text(b"MOD_MELEE"), text(b"mod_melee"));
        assert_ne!(text(b"a\\b"), text(b"a/b"));
    }

    #[test]
    fn patterns_stand_for_themselves() {
        assert_eq!(field("var_1a2b"), 0x1a2b);
        assert_eq!(field("function_0x10"), 0x10);
        assert_eq!(path("script_1a2b.gsc"), 0x1a2b);
        assert_eq!(path("script_1a2b.csc"), 0x1a2b);
        assert_eq!(field("namespace_1a2b\\"), 0x1a2b);
        assert_eq!(field("hash_ffffffffffffffffff"), u64::MAX);
        assert_eq!(field(""), 0);
        assert_eq!(path(""), 0);
        assert_eq!(field("level"), jup_scr(b"level"));
    }

    #[test]
    fn a_name_that_only_starts_like_a_pattern_is_a_name() {
        for name in [
            "script_noteworthy",
            "script_delay",
            "var_",
            "hash_0x",
            "event_1v1",
            "function_-1",
            "file_ 1",
        ] {
            assert_eq!(pattern(name.as_bytes()), None, "{name}");
            assert_eq!(field(name), jup_scr(name.as_bytes()), "{name}");
        }

        assert_eq!(path("script_noteworthy.gsc"), iw_asset(b"script_noteworthy.gsc"));
    }
}
