use std::str::FromStr;

fn signed(text: &str) -> (bool, &str) {
    match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    }
}

fn decimal<T: FromStr>(text: &str) -> Option<T> {
    let t = text.trim_start();
    let body = signed(t).1;
    let end = body.find(|c: char| !c.is_ascii_digit()).unwrap_or(body.len());
    if end == 0 {
        return None;
    }

    t[..t.len() - body.len() + end].parse().ok()
}

pub fn stoul(text: &str) -> Option<u64> {
    let (negative, t) = signed(text.trim_start());
    let end = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
    let value: u64 = t[..end].parse().ok()?;
    if value > u32::MAX as u64 {
        return None;
    }

    Some(match negative {
        true => (value as u32).wrapping_neg() as u64,
        false => value,
    })
}

pub fn stoll(text: &str) -> Option<i64> {
    decimal(text)
}

pub fn strtoll(text: &str) -> i64 {
    let (negative, t) = signed(text.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']));
    let bytes = t.as_bytes();
    let (radix, digits) = match bytes {
        [b'0', b'x' | b'X', next, ..] if next.is_ascii_hexdigit() => (16, &t[2..]),
        [b'0', ..] => (8, t),
        _ => (10, t),
    };

    let mut magnitude: u128 = 0;
    for c in digits.chars() {
        let Some(d) = c.to_digit(radix) else { break };
        magnitude = (magnitude * radix as u128 + d as u128).min(1u128 << 64);
    }

    match negative {
        true => (magnitude as i128).wrapping_neg().max(i64::MIN as i128) as i64,
        false => magnitude.min(i64::MAX as u128) as i64,
    }
}

pub fn stoi(text: &str) -> Option<i32> {
    decimal(text)
}

pub fn atoll(text: &str) -> i64 {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };

    let mut value: i128 = 0;
    for b in digits.bytes().take_while(u8::is_ascii_digit) {
        value = (value * 10 + (b - b'0') as i128).min(i64::MAX as i128 + 1);
    }

    let value = match negative {
        true => -value,
        false => value,
    };

    value.clamp(i64::MIN as i128, i64::MAX as i128) as i64
}

pub fn reads_nonzero(text: &str) -> bool {
    let text = signed(text.trim_start()).1;
    let (digits, radix) = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(rest) if rest.starts_with(|c: char| c.is_ascii_hexdigit()) => (rest, 16),
        _ if text.starts_with('0') => (text, 8),
        _ => (text, 10),
    };

    digits.chars().take_while(|c| c.is_digit(radix)).any(|c| c != '0')
}

pub fn strtoll_in(text: &str, radix: u32) -> i64 {
    let (minus, digits) = signed(text);
    let mut value: u64 = 0;
    let mut over = false;
    for c in digits.chars() {
        let Some(d) = c.to_digit(radix) else { break };
        match value.checked_mul(radix as u64).and_then(|v| v.checked_add(d as u64)) {
            Some(v) => value = v,
            None => over = true,
        }
    }

    match minus {
        true if over || value > i64::MAX as u64 + 1 => i64::MIN,
        true => (value as i64).wrapping_neg(),
        false if over || value > i64::MAX as u64 => i64::MAX,
        false => value as i64,
    }
}

pub fn parse_hex(text: &str, bits: u32) -> Option<u64> {
    let (negative, text) = signed(text.trim_start());
    let text = match text.get(..2) {
        Some("0x" | "0X") if text[2..].starts_with(|c: char| c.is_ascii_hexdigit()) => &text[2..],
        _ => text,
    };

    let digits: &str = &text[..text.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(text.len())];
    if digits.is_empty() {
        return None;
    }

    let value = u64::from_str_radix(digits, 16).ok()?;
    if bits < 64 && value >> bits != 0 {
        return None;
    }

    let mask = match bits {
        64 => u64::MAX,
        _ => (1u64 << bits) - 1,
    };

    Some(match negative {
        true => value.wrapping_neg() & mask,
        false => value,
    })
}

pub fn stof(text: &str) -> Option<f32> {
    let bytes = text.as_bytes();
    let mut end = 0;
    if bytes.first() == Some(&b'-') || bytes.first() == Some(&b'+') {
        end = 1;
    }

    let digits = end;
    while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b'.') {
        end += 1;
    }

    let body = &text[..end];
    if end == digits || body[digits..] == *"." {
        return None;
    }

    let value: f32 = body.parse().ok()?;
    let nonzero = body.bytes().any(|b| (b'1'..=b'9').contains(&b));
    if value.is_infinite() || (nonzero && (value == 0.0 || value.is_subnormal())) {
        return None;
    }

    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_as_windows_reads_them() {
        assert_eq!(stoul("255"), Some(255));
        assert_eq!(stoul("4294967296"), None);
        assert_eq!(stoll("-9223372036854775808"), Some(i64::MIN));
        assert_eq!(stoll("x"), None);
    }

    #[test]
    fn wide_literals_truncate_as_gsc_tool_main_does() {
        assert_eq!(strtoll("100000000000") as i32, 1215752192);
        assert_eq!(strtoll("9999999999") as i32, 1410065407);
        assert_eq!(strtoll("0100000"), 32768);
        assert_eq!(strtoll("-0100009"), -4096);
        assert_eq!(strtoll("-0x10"), -16);
        assert_eq!(strtoll("0x"), 0);
        assert_eq!(strtoll("99999999999999999999"), i64::MAX);
        assert_eq!(strtoll("-99999999999999999999"), i64::MIN);
        assert_eq!(strtoll("-9223372036854775808"), i64::MIN);
    }

    #[test]
    fn literals_and_integers() {
        assert_eq!(atoll("-0005"), -5);
        assert_eq!(atoll("99999999999999999999999"), i64::MAX);
        assert_eq!(stoi("2147483647"), Some(i32::MAX));
        assert_eq!(stoi("2147483648"), None);
    }

    #[test]
    fn hex_reads_up_to_its_width() {
        assert_eq!(parse_hex(" 0x1F", 32), Some(0x1F));
        assert_eq!(parse_hex("12zz", 32), Some(0x12));
        assert_eq!(parse_hex("1FFFFFFFF", 32), None);
    }

    #[test]
    fn stof_reads_like_c() {
        assert_eq!(stof("1.5f"), Some(1.5));
        assert_eq!(stof(".5"), Some(0.5));
        assert_eq!(stof("5."), Some(5.0));
        assert_eq!(stof("-2"), Some(-2.0));
        assert_eq!(stof("1e"), Some(1.0));
        assert_eq!(stof(&"9".repeat(60)), None);
    }
}
