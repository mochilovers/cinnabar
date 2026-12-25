mod hks;
mod jit;

const DEEPEST: usize = 250;

pub fn listing(bytes: &[u8]) -> Result<String, String>
{
    match kind(bytes)?
    {
        Kind::Havok => hks::read(bytes).map(|chunk| hks::listing(&chunk, bytes.len())),
        Kind::Jit => jit::read(bytes).map(|chunk| jit::listing(&chunk, bytes.len())),
    }
}

pub fn size(bytes: &[u8]) -> Result<usize, String>
{
    match kind(bytes)?
    {
        Kind::Havok => hks::read(bytes).map(|chunk| chunk.size),
        Kind::Jit => jit::read(bytes).map(|chunk| chunk.size),
    }
}

enum Kind
{
    Havok,
    Jit,
}

fn kind(bytes: &[u8]) -> Result<Kind, String>
{
    match bytes
    {
        [0x1b, b'L', b'u', b'a', ..] => Ok(Kind::Havok),
        [0x1b, b'L', b'J', ..] => Ok(Kind::Jit),
        [0x78, flags, ..] if (0x7800 | u16::from(*flags)) % 31 == 0 => Err("packed with zlib: the caller inflates it first".into()),
        _ => Err("not compiled lua: neither \\x1bLua nor \\x1bLJ at its start".into()),
    }
}

struct Cursor<'a>
{
    bytes: &'a [u8],
    at: usize,
    big: bool,
}

impl<'a> Cursor<'a>
{
    fn new(bytes: &'a [u8]) -> Self
    {
        Cursor { bytes, at: 0, big: false }
    }

    fn left(&self) -> usize
    {
        self.bytes.len().saturating_sub(self.at)
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], String>
    {
        match self.at.checked_add(n)
        {
            Some(end) if end <= self.bytes.len() =>
            {
                let out = &self.bytes[self.at..end];
                self.at = end;
                Ok(out)
            }
            _ => Err(format!("cut short at {:#x}, {} of {n} bytes there", self.at, self.left())),
        }
    }

    fn array(&mut self, count: u64, each: usize, what: &str) -> Result<&'a [u8], String>
    {
        let at = self.at;
        let len = usize::try_from(count)
            .ok()
            .and_then(|count| count.checked_mul(each))
            .filter(|len| *len <= self.left());
        match len
        {
            Some(len) => self.take(len),
            None => Err(format!("{count} {what} at {at:#x} run past the end")),
        }
    }

    fn sub(&mut self, n: usize) -> Result<Cursor<'a>, String>
    {
        let start = self.at;
        self.take(n)?;
        Ok(Cursor {
            bytes: &self.bytes[..self.at],
            at: start,
            big: self.big,
        })
    }

    fn byte(&mut self) -> Result<u8, String>
    {
        Ok(self.take(1)?[0])
    }

    fn peek(&self) -> Result<u8, String>
    {
        self.bytes
            .get(self.at)
            .copied()
            .ok_or_else(|| format!("cut short at {:#x}, 0 of 1 bytes there", self.at))
    }

    fn uint(&mut self, size: usize) -> Result<u64, String>
    {
        let raw = self.take(size)?;
        let fold = |n: u64, b: &u8| n << 8 | u64::from(*b);
        Ok(match self.big
        {
            true => raw.iter().fold(0, fold),
            false => raw.iter().rev().fold(0, fold),
        })
    }

    fn int(&mut self, size: usize) -> Result<i64, String>
    {
        let shift = 64 - 8 * size.clamp(1, 8) as u32;
        Ok(((self.uint(size)? << shift) as i64) >> shift)
    }

    fn text(&mut self) -> Result<&'a [u8], String>
    {
        let rest = &self.bytes[self.at.min(self.bytes.len())..];
        match rest.iter().position(|b| *b == 0)
        {
            Some(len) =>
            {
                let text = self.take(len)?;
                self.at += 1;
                Ok(text)
            }
            None => Err(format!("text at {:#x} runs past the end unended", self.at)),
        }
    }
}

fn words(raw: &[u8], big: bool) -> Vec<u32>
{
    let word = |w: &[u8]| -> u32 {
        let w = [w[0], w[1], w[2], w[3]];
        match big
        {
            true => u32::from_be_bytes(w),
            false => u32::from_le_bytes(w),
        }
    };
    raw.chunks_exact(4).map(word).collect()
}

fn real(v: f64, single: bool) -> String
{
    if v.is_nan()
    {
        return "nan".into();
    }
    if v.is_infinite()
    {
        return if v < 0.0 { "-inf" } else { "inf" }.into();
    }
    let sci = match single
    {
        true => format!("{:e}", v as f32),
        false => format!("{v:.13e}"),
    };
    let (mantissa, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let (sign, mantissa) = match mantissa.strip_prefix('-')
    {
        Some(m) => ("-", m),
        None => ("", mantissa),
    };
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let digits = match digits.trim_end_matches('0')
    {
        "" => "0",
        trimmed => trimmed,
    };
    if !(-4..14).contains(&exp)
    {
        let (first, rest) = digits.split_at(1);
        let dot = if rest.is_empty() { "" } else { "." };
        return format!(
            "{sign}{first}{dot}{rest}e{}{:02}",
            if exp < 0 { '-' } else { '+' },
            exp.unsigned_abs()
        );
    }
    if exp < 0
    {
        return format!("{sign}0.{}{digits}", "0".repeat((-exp - 1) as usize));
    }
    let point = exp as usize + 1;
    match digits.len() > point
    {
        true => format!("{sign}{}.{}", &digits[..point], &digits[point..]),
        false => format!("{sign}{digits}{}", "0".repeat(point - digits.len())),
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn luac_numbers_are_laid_out_as_lua_writes_them()
    {
        let cases = [
            (0.5, "0.5"),
            (3.0, "3"),
            (-0.0, "-0"),
            (1e100, "1e+100"),
            (1e14, "1e+14"),
            (1e15, "1e+15"),
            (2f64.powi(53), "9.007199254741e+15"),
            (123456789.0, "123456789"),
            (0.0001, "0.0001"),
            (0.00001, "1e-05"),
            (-2.5e-7, "-2.5e-07"),
            (f64::INFINITY, "inf"),
            (f64::NAN, "nan"),
        ];
        for (v, said) in cases
        {
            assert_eq!(real(v, false), said, "{v}");
        }
        assert_eq!(
            (real(0.1f32 as f64, true), real(0.1f32 as f64, false)),
            ("0.1".into(), "0.10000000149012".into())
        );
    }

    #[test]
    fn luac_reads_only_what_it_is_given()
    {
        assert!(listing(b"").unwrap_err().starts_with("not compiled lua"));
        assert!(listing(b"print('hi')").unwrap_err().starts_with("not compiled lua"));
        assert!(listing(&[0x78, 0x9c, 1, 2, 3]).unwrap_err().contains("zlib"));
        assert!(size(b"\x1bLua").is_err() && size(b"\x1bLJ").is_err());
        let mut at = Cursor::new(&[1, 2, 3]);
        assert!(at.array(u64::MAX, 4, "things").unwrap_err().contains("run past the end"));
        assert_eq!((at.uint(2), at.take(2).is_err(), at.at), (Ok(0x0201), true, 2));
    }
}
