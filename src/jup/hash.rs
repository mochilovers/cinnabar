const IV_DEFAULT: u64 = 0x100000001b3;
const IV_32_DEFAULT: u64 = 0x1000193;
const IV_TYPE2: u64 = 0x10000000233;
const IV_TYPE3: u64 = 0x100000002C1;
const FNV1A_PRIME: u64 = 0xcbf29ce484222325;
const FNV1A_32_PRIME: u64 = 0x811C9DC5;
const FNV1A_IW_ASSET_PRIME: u64 = 0x47F5817A5EF961BA;
const FNV1A_IW_SCR_PRIME: u64 = 0x79D6530B0BB9B5D1;
const FNV1A_IW_DVAR_OFFSET: u64 = 0xD86A3B09566EBAAC;
const XHASHSEC_DVAR_STR: &[u8] = b"q6n-+7=tyytg94_*";
const FNV1A_T10_SCR_OFFSET: u64 = 0x1C2F2E3C8A257D07;
const XHASHSEC_T10_SCR_STR: &[u8] = b"zt@f3yp(d[kkd=_@";
const FNV1A_T10_OMNVAR_OFFSET: u64 = 0xCBF28CE593123345;
const XHASHSEC_T10_OMNVAR_STR: &[u8] = b"gvbs9*vpm@mh@krh";

pub const MASK60: u64 = 0x0FFF_FFFF_FFFF_FFFF;
const MASK63: u64 = 0x7FFF_FFFF_FFFF_FFFF;
const MASK32: u64 = 0xFFFF_FFFF;

const fn lowerc(c: u8) -> u64
{
    let c = match c
    {
        b'A'..=b'Z' => c + 32,
        b'\\' => b'/',
        _ => c,
    };
    c as i8 as i64 as u64
}

const fn fnv(text: &[u8], start: u64, iv: u64) -> u64
{
    let mut hash = start;
    let mut i = 0;
    while i < text.len()
    {
        let c = text[i];
        if c == 0
        {
            break;
        }
        hash = (hash ^ lowerc(c)).wrapping_mul(iv);
        i += 1;
    }
    hash
}

// hash::Hash64
pub const fn hash64(text: &[u8]) -> u64
{
    fnv(text, FNV1A_PRIME, IV_DEFAULT) & MASK63
}

// hash::HashJupScr
pub const fn jup_scr(text: &[u8]) -> u64
{
    fnv(text, FNV1A_IW_SCR_PRIME, IV_TYPE2)
}

// hash::HashIWAsset
pub const fn iw_asset(text: &[u8]) -> u64
{
    fnv(text, FNV1A_IW_ASSET_PRIME, IV_DEFAULT) & MASK63
}

// hash::HashX32
pub const fn x32(text: &[u8]) -> u64
{
    fnv(text, FNV1A_32_PRIME, IV_32_DEFAULT) & MASK63 & MASK32
}

// hash::Hash64A
pub const fn hash64a(text: &[u8]) -> u64
{
    fnv(text, FNV1A_PRIME, IV_DEFAULT)
}

// hash::HashSecure
const fn secure(key: &[u8], start: u64, text: &[u8], iv: u64) -> u64
{
    if text.is_empty() || text[0] == 0
    {
        return 0;
    }
    let mut hash = fnv(key, (start ^ lowerc(text[0])).wrapping_mul(iv), iv);
    let mut i = 1;
    while i < text.len()
    {
        let c = text[i];
        if c == 0
        {
            break;
        }
        hash = (hash ^ lowerc(c)).wrapping_mul(iv);
        i += 1;
    }
    hash
}

// hash::HashIWDVar
pub const fn iw_dvar(text: &[u8]) -> u64
{
    secure(XHASHSEC_DVAR_STR, FNV1A_IW_DVAR_OFFSET, text, IV_TYPE2)
}

// hash::HashT10Scr
pub const fn t10_scr(text: &[u8]) -> u64
{
    secure(XHASHSEC_T10_SCR_STR, FNV1A_T10_SCR_OFFSET, text, IV_TYPE2)
}

// hash::HashT10OmnVar
pub const fn t10_omnvar(text: &[u8]) -> u64
{
    secure(XHASHSEC_T10_OMNVAR_STR, FNV1A_T10_OMNVAR_OFFSET, text, IV_TYPE3)
}

fn strtoull16(text: &[u8]) -> u64
{
    let mut at = 0;
    while at < text.len() && matches!(text[at], b' ' | b'\t'..=b'\r')
    {
        at += 1;
    }
    let mut minus = false;
    if at < text.len() && (text[at] == b'+' || text[at] == b'-')
    {
        minus = text[at] == b'-';
        at += 1;
    }
    if at + 1 < text.len() && text[at] == b'0' && (text[at + 1] | 0x20) == b'x' && text.get(at + 2).is_some_and(u8::is_ascii_hexdigit)
    {
        at += 2;
    }
    let mut value: u64 = 0;
    let mut over = false;
    while at < text.len()
    {
        let digit = match text[at]
        {
            b'0'..=b'9' => (text[at] - b'0') as u64,
            b'a'..=b'f' => (text[at] - b'a' + 10) as u64,
            b'A'..=b'F' => (text[at] - b'A' + 10) as u64,
            _ => break,
        };
        match value.checked_mul(16).and_then(|v| v.checked_add(digit))
        {
            Some(v) => value = v,
            None => over = true,
        }
        at += 1;
    }
    match (over, minus)
    {
        (true, _) => u64::MAX,
        (false, true) => value.wrapping_neg(),
        (false, false) => value,
    }
}

// hash::TryHashPattern
pub fn pattern(text: &[u8]) -> Option<u64>
{
    if text.is_empty() || text[0] == 0
    {
        return Some(0);
    }
    let rest = match text[0]
    {
        b'v' => text.strip_prefix(b"var_")?,
        b'e' => text.strip_prefix(b"event_")?,
        b'f' => text.strip_prefix(b"function_").or_else(|| text.strip_prefix(b"file_"))?,
        b'n' => text.strip_prefix(b"namespace_")?,
        b's' => text.strip_prefix(b"script_")?,
        b'h' => text.strip_prefix(b"hash_")?,
        _ => return None,
    };
    Some(strtoull16(rest))
}

// VmInfo::HashField
pub fn field(text: &str) -> u64
{
    field_by(text, jup_scr)
}

// VmInfo::HashField
pub fn t10_field(text: &str) -> u64
{
    field_by(text, t10_scr)
}

fn field_by(text: &str, scr: fn(&[u8]) -> u64) -> u64
{
    let bytes = text.as_bytes();
    if bytes.first().is_none_or(|&c| c == 0)
    {
        return 0;
    }
    pattern(bytes).unwrap_or_else(|| scr(bytes))
}

// VmInfo::HashPath
pub fn path(text: &str) -> u64
{
    let bytes = text.as_bytes();
    if bytes.first().is_none_or(|&c| c == 0)
    {
        return 0;
    }
    pattern(bytes).unwrap_or_else(|| iw_asset(bytes))
}

pub fn std_hash(bytes: &[u8]) -> u64
{
    std_hash_on(FNV1A_PRIME, bytes)
}

pub fn std_hash_on(mut hash: u64, bytes: &[u8]) -> u64
{
    for &b in bytes
    {
        hash = (hash ^ b as u64).wrapping_mul(IV_DEFAULT);
    }
    hash
}

pub fn crc32(bytes: &[u8]) -> u32
{
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut table = [0u32; 256];
        for (i, slot) in table.iter_mut().enumerate()
        {
            let mut c = i as u32;
            for _ in 0..8
            {
                c = match c & 1
                {
                    1 => 0xEDB88320 ^ (c >> 1),
                    _ => c >> 1,
                };
            }
            *slot = c;
        }
        table
    });
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes
    {
        crc = table[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn hashes_follow_their_definitions()
    {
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
    fn patterns_stand_for_themselves()
    {
        assert_eq!(field("var_1a2b"), 0x1a2b);
        assert_eq!(field("function_0x10"), 0x10);
        assert_eq!(field("hash_zz"), 0);
        assert_eq!(field("hash_ffffffffffffffffff"), u64::MAX);
        assert_eq!(field(""), 0);
        assert_eq!(path(""), 0);
        assert_eq!(field("level"), jup_scr(b"level"));
    }

    #[test]
    fn crc_is_the_standard_one()
    {
        assert_eq!(crc32(b"123456789"), 0xCBF43926);
    }
}
