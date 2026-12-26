pub fn slice(bytes: &[u8], at: usize, len: usize) -> Option<&[u8]> {
    bytes.get(at..at.checked_add(len)?)
}

fn array<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
    bytes.get(at..)?.first_chunk().copied()
}

pub fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    array(bytes, at).map(u16::from_le_bytes)
}

pub fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    array(bytes, at).map(u32::from_le_bytes)
}

pub fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    array(bytes, at).map(u64::from_le_bytes)
}

pub fn size_at(bytes: &[u8], at: usize) -> Option<usize> {
    u32_at(bytes, at).map(|size| size as usize)
}

#[derive(Clone, Copy)]
pub struct Reader<'a> {
    pub bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn array<const N: usize>(self, at: usize) -> Result<[u8; N], String> {
        array(self.bytes, at).ok_or_else(|| past(at))
    }

    pub fn u8(self, at: usize) -> Result<u8, String> {
        self.array(at).map(u8::from_le_bytes)
    }

    pub fn u16(self, at: usize) -> Result<u16, String> {
        self.array(at).map(u16::from_le_bytes)
    }

    pub fn u32(self, at: usize) -> Result<u32, String> {
        self.array(at).map(u32::from_le_bytes)
    }

    pub fn u64(self, at: usize) -> Result<u64, String> {
        self.array(at).map(u64::from_le_bytes)
    }

    pub fn count(self, at: usize) -> Result<usize, String> {
        self.u16(at).map(usize::from)
    }

    pub fn off(self, at: usize) -> Result<usize, String> {
        self.u32(at).map(|v| v as usize)
    }

    pub fn take(self, at: usize, len: usize) -> Result<&'a [u8], String> {
        slice(self.bytes, at, len).ok_or_else(|| past(at))
    }

    pub fn u32s(self, at: usize, count: usize) -> Result<impl Iterator<Item = u32>, String> {
        let bytes = self.take(at, count.saturating_mul(4))?;

        Ok(bytes.as_chunks().0.iter().map(|b| u32::from_le_bytes(*b)))
    }

    pub fn cstr(self, at: usize) -> Result<&'a [u8], String> {
        let rest = self.bytes.get(at..).ok_or_else(|| format!("string past the end at {at:#x}"))?;
        let (text, _) = rest
            .split_once(|&c| c == 0)
            .ok_or_else(|| format!("unterminated string at {at:#x}"))?;

        Ok(text)
    }
}

fn past(at: usize) -> String {
    format!("read past the end at {at:#x}")
}
