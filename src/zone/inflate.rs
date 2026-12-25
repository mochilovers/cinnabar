const LONGEST: usize = 15;
const FAST: usize = 9;

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DISTANCE_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385,
    24577,
];
const DISTANCE_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
];
const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

fn short() -> String
{
    "deflate stream ends before it says it does".into()
}

struct Bits<'a>
{
    data: &'a [u8],
    at: usize,
    held: u64,
    count: u32,
}

impl<'a> Bits<'a>
{
    fn new(data: &'a [u8]) -> Self
    {
        Bits {
            data,
            at: 0,
            held: 0,
            count: 0,
        }
    }

    fn fill(&mut self)
    {
        while self.count <= 56 && self.at < self.data.len()
        {
            self.held |= u64::from(self.data[self.at]) << self.count;
            self.at += 1;
            self.count += 8;
        }
    }

    fn peek(&mut self, n: u32) -> u32
    {
        self.fill();
        (self.held & ((1u64 << n) - 1)) as u32
    }

    fn skip(&mut self, n: u32) -> Result<(), String>
    {
        if n > self.count
        {
            return Err(short());
        }
        self.held >>= n;
        self.count -= n;
        Ok(())
    }

    fn take(&mut self, n: u32) -> Result<u32, String>
    {
        let value = self.peek(n);
        self.skip(n)?;
        Ok(value)
    }

    fn align(&mut self)
    {
        let odd = self.count % 8;
        self.held >>= odd;
        self.count -= odd;
    }

    fn bytes(&mut self, mut n: usize, out: &mut Vec<u8>) -> Result<(), String>
    {
        while n > 0 && self.count >= 8
        {
            out.push(self.held as u8);
            self.held >>= 8;
            self.count -= 8;
            n -= 1;
        }
        let end = self.at.checked_add(n).filter(|end| *end <= self.data.len()).ok_or_else(short)?;
        out.extend_from_slice(&self.data[self.at..end]);
        self.at = end;
        Ok(())
    }

    fn used(&self) -> usize
    {
        self.at - (self.count / 8) as usize
    }
}

struct Code
{
    count: [u16; LONGEST + 1],
    symbol: Vec<u16>,
    fast: Vec<u16>,
}

#[derive(PartialEq)]
enum Fill
{
    Whole,
    Short,
}

impl Code
{
    fn new(lengths: &[u8]) -> Result<(Code, Fill), String>
    {
        let mut count = [0u16; LONGEST + 1];
        for length in lengths
        {
            count[*length as usize] += 1;
        }
        let mut left: i32 = 1;
        for codes in &count[1..]
        {
            left = (left << 1) - i32::from(*codes);
            if left < 0
            {
                return Err("deflate code with more codes than bits for them".into());
            }
        }
        let mut next = [0u16; LONGEST + 2];
        for length in 1..=LONGEST
        {
            next[length + 1] = next[length] + count[length];
        }
        let mut symbol = vec![0u16; lengths.len()];
        for (sym, length) in lengths.iter().enumerate()
        {
            if *length != 0
            {
                symbol[next[*length as usize] as usize] = sym as u16;
                next[*length as usize] += 1;
            }
        }
        let mut fast = vec![0u16; 1 << FAST];
        let (mut code, mut index) = (0usize, 0usize);
        for (length, codes) in count.iter().enumerate().take(FAST + 1).skip(1)
        {
            for _ in 0..*codes
            {
                let mut slot = reverse(code, length);
                while slot < fast.len()
                {
                    fast[slot] = (symbol[index] << 4) | length as u16;
                    slot += 1 << length;
                }
                code += 1;
                index += 1;
            }
            code <<= 1;
        }
        let fill = match left
        {
            0 => Fill::Whole,
            _ => Fill::Short,
        };
        Ok((Code { count, symbol, fast }, fill))
    }

    fn read(&self, bits: &mut Bits) -> Result<u16, String>
    {
        let ahead = bits.peek(LONGEST as u32);
        let hit = self.fast[ahead as usize & ((1 << FAST) - 1)];
        if hit != 0
        {
            bits.skip(u32::from(hit & 15))?;
            return Ok(hit >> 4);
        }
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for length in 1..=LONGEST
        {
            code |= ((ahead >> (length - 1)) & 1) as i32;
            let count = i32::from(self.count[length]);
            if code - count < first
            {
                bits.skip(length as u32)?;
                return Ok(self.symbol[(index + code - first) as usize]);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("deflate code no table holds".into())
    }
}

fn reverse(code: usize, length: usize) -> usize
{
    let mut out = 0;
    for bit in 0..length
    {
        out |= ((code >> bit) & 1) << (length - 1 - bit);
    }
    out
}

fn usable(lengths: &[u8]) -> Result<Code, String>
{
    let (code, fill) = Code::new(lengths)?;
    let used = lengths.iter().filter(|length| **length != 0).count();
    match fill == Fill::Short && !(used == usize::from(code.count[1]) && used <= 1)
    {
        true => Err("deflate code leaving bit patterns that name nothing".into()),
        false => Ok(code),
    }
}

fn fixed() -> (Code, Code)
{
    let mut lengths = [0u8; 288];
    lengths[..144].fill(8);
    lengths[144..256].fill(9);
    lengths[256..280].fill(7);
    lengths[280..].fill(8);
    let (literals, _) = Code::new(&lengths).expect("the fixed code is whole");
    let (distances, _) = Code::new(&[5u8; 30]).expect("the fixed distances fit");
    (literals, distances)
}

fn dynamic(bits: &mut Bits) -> Result<(Code, Code), String>
{
    let literals = bits.take(5)? as usize + 257;
    let distances = bits.take(5)? as usize + 1;
    let given = bits.take(4)? as usize + 4;
    if literals > 286 || distances > 30
    {
        return Err("dynamic deflate block with more codes than deflate has".into());
    }
    let mut lengths = [0u8; 19];
    for slot in &ORDER[..given]
    {
        lengths[*slot] = bits.take(3)? as u8;
    }
    let (lengths_code, fill) = Code::new(&lengths)?;
    if fill != Fill::Whole
    {
        return Err("dynamic deflate block whose code for lengths is not whole".into());
    }
    let mut lengths = vec![0u8; literals + distances];
    let mut index = 0;
    while index < lengths.len()
    {
        let sym = lengths_code.read(bits)?;
        let (value, times) = match sym
        {
            0..=15 => (sym as u8, 1),
            16 if index == 0 => return Err("dynamic deflate block repeating a length before any".into()),
            16 => (lengths[index - 1], 3 + bits.take(2)? as usize),
            17 => (0, 3 + bits.take(3)? as usize),
            _ => (0, 11 + bits.take(7)? as usize),
        };
        if index + times > lengths.len()
        {
            return Err("dynamic deflate block giving more lengths than codes".into());
        }
        lengths[index..index + times].fill(value);
        index += times;
    }
    if lengths[256] == 0
    {
        return Err("dynamic deflate block with no end to it".into());
    }
    Ok((usable(&lengths[..literals])?, usable(&lengths[literals..])?))
}

fn codes(bits: &mut Bits, literals: &Code, distances: &Code, out: &mut Vec<u8>, most: usize) -> Result<(), String>
{
    loop
    {
        let sym = literals.read(bits)? as usize;
        match sym
        {
            0..=255 =>
            {
                if out.len() >= most
                {
                    return Err(too_much(most));
                }
                out.push(sym as u8);
            }
            256 => return Ok(()),
            _ =>
            {
                let sym = sym - 257;
                if sym >= LENGTH_BASE.len()
                {
                    return Err("deflate length symbol past the last".into());
                }
                let length = usize::from(LENGTH_BASE[sym]) + bits.take(u32::from(LENGTH_EXTRA[sym]))? as usize;
                let sym = distances.read(bits)? as usize;
                if sym >= DISTANCE_BASE.len()
                {
                    return Err("deflate distance symbol past the last".into());
                }
                let distance = usize::from(DISTANCE_BASE[sym]) + bits.take(u32::from(DISTANCE_EXTRA[sym]))? as usize;
                if distance > out.len()
                {
                    return Err("deflate match reaching back before the stream began".into());
                }
                if out.len() + length > most
                {
                    return Err(too_much(most));
                }
                let from = out.len() - distance;
                for n in 0..length
                {
                    out.push(out[from + n]);
                }
            }
        }
    }
}

fn too_much(most: usize) -> String
{
    format!("deflate stream making more than the {most} bytes it may")
}

pub(crate) fn deflate(data: &[u8], most: usize) -> Result<(Vec<u8>, usize), String>
{
    let mut bits = Bits::new(data);
    let mut out = Vec::with_capacity(most.min(data.len().saturating_mul(4)));
    loop
    {
        let last = bits.take(1)? == 1;
        match bits.take(2)?
        {
            0 =>
            {
                bits.align();
                let (length, check) = (bits.take(16)?, bits.take(16)?);
                if length != !check & 0xffff
                {
                    return Err("stored deflate block whose length and check differ".into());
                }
                if out.len() + length as usize > most
                {
                    return Err(too_much(most));
                }
                bits.bytes(length as usize, &mut out)?;
            }
            1 =>
            {
                let (literals, distances) = fixed();
                codes(&mut bits, &literals, &distances, &mut out, most)?;
            }
            2 =>
            {
                let (literals, distances) = dynamic(&mut bits)?;
                codes(&mut bits, &literals, &distances, &mut out, most)?;
            }
            _ => return Err("deflate block of the kind kept back".into()),
        }
        if last
        {
            bits.align();
            return Ok((out, bits.used()));
        }
    }
}

pub(crate) fn zlib(data: &[u8], most: usize) -> Result<Vec<u8>, String>
{
    let (method, flags) = match data
    {
        [method, flags, ..] => (*method, *flags),
        _ => return Err("too short for a zlib stream".into()),
    };
    if method & 0x0f != 8 || method >> 4 > 7 || (u16::from(method) << 8 | u16::from(flags)) % 31 != 0
    {
        return Err("not a zlib stream".into());
    }
    if flags & 0x20 != 0
    {
        return Err("zlib stream wanting a dictionary of its own".into());
    }
    let (out, used) = deflate(&data[2..], most)?;
    let at = 2 + used;
    let said = data
        .get(at..at + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or("zlib stream with no check after it")?;
    match said == adler(&out)
    {
        true => Ok(out),
        false => Err("zlib stream whose check does not match what it makes".into()),
    }
}

fn adler(data: &[u8]) -> u32
{
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552)
    {
        for byte in chunk
        {
            a += u32::from(*byte);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

#[cfg(test)]
mod tests
{
    use super::*;

    const ZLIB_DYNAMIC: &str = "78da6dd44d4a04311040e1bda7981348ea3f413ccb6c9c5da3a0e8f94d7023c5db3e1a52f591cef5f8795ccf9f1fdfef6f5ff7717bbd8d97a7eb7f93ddaa35dd4d5ab3dd666bbe9bb616bbadd672376badce197d98b9a3b7b6ce877d1a39ab448f6717e903c9d9267b34a270b090000c49d090020e99e0210b407490880a90a892891a98a89389069868828916dd8f0926bac0c406989880892998989189399858908925985891894d30b105263ec0c4054c5ce9af31307107130f30f124132f30f14926bec024069984804928988481493898448049243d25052631c1241699e40093143249059334324907930c30c904932c30c90926b9c0a4069894d003ab64520626e564520126956452052635c1a4d69fc92ffe8612f8";
    const DEFLATE_FIXED: &str = "cb492d4bcdd12bca2fcd4b298e3750b05530b0e6ca411633048a99a3891901c50cd1c48c816216686226403123343153a098259a981950cc184dcc1c6407ba632c8082266862962085e8ae310479c5145d10e41743740719827c63862e688c2d284cb08485a12996c03034c3121a86e65882c3d0024b78185a62091023036c2162648825488c8cb08589913196303132c1162646a658c2c4c80c4b981899634b1f1658c2c4c8124b98181b60091363432c61626c84254c8c8db18589b10996303136c51626c66658c2c4d81c5b98185b600913634b2c61626280254c4c0cb184898911b65c638c254c4c4cb08489892996303131c3162626e658c2c4c4025b98985862091353036c61626a88254c4c8db08489a93196303135c11226a6a658c2c4d40c5b51628e254c4c2db08489a925b6303133c012266686d8c2c4cc084b989819630b1333132c6162668a254cccccb084899939963031b3c01226669658c2c4dc004b98981b622b608db08589b93196303137c11626e6a658c2c4dc0c5b98989b630913730b2c61626e09091300";

    fn hex(text: &str) -> Vec<u8>
    {
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
            .collect()
    }

    pub(crate) fn text() -> Vec<u8>
    {
        (0..80)
            .map(|i| format!("level.rounds_{i} = {};\n", i * 7 % 13))
            .collect::<String>()
            .into_bytes()
    }

    #[test]
    fn real_streams_come_out_whole_and_exactly()
    {
        let want = text();
        let zlib_stream = hex(ZLIB_DYNAMIC);
        assert_eq!(zlib(&zlib_stream, want.len()).unwrap(), want);
        let raw = &zlib_stream[2..zlib_stream.len() - 4];
        assert_eq!(deflate(raw, want.len()).unwrap(), (want.clone(), raw.len()));
        let fixed = hex(DEFLATE_FIXED);
        assert_eq!(deflate(&fixed, want.len()).unwrap(), (want.clone(), fixed.len()));
        assert!(zlib(&zlib_stream, want.len() - 1).unwrap_err().contains("more than"));
        let mut bad = zlib_stream.clone();
        let last = bad.len() - 1;
        bad[last] ^= 1;
        assert!(zlib(&bad, want.len()).unwrap_err().contains("check"));
    }

    #[test]
    fn stored_streams_and_their_wrapper_read_back()
    {
        let data: Vec<u8> = (0..70_000u32).map(|n| (n * 31 % 251) as u8).collect();
        assert_eq!(zlib(&crate::zlib_stored(&data), data.len()).unwrap(), data);
        assert_eq!(zlib(&crate::zlib_stored(b""), 0).unwrap(), b"");
        assert!(zlib(b"\x78\x9c", 10).is_err() && zlib(b"\x79\x9c\x03\x00", 10).is_err() && zlib(b"\x78\xbb", 10).is_err());
    }

    #[test]
    fn broken_streams_are_refused_and_never_panic()
    {
        let streams = [hex(ZLIB_DYNAMIC), hex(DEFLATE_FIXED), crate::zlib_stored(&text())];
        for stream in &streams
        {
            for cut in 0..stream.len()
            {
                let _ = zlib(&stream[..cut], 4096);
                let _ = deflate(&stream[..cut], 4096);
            }
            for at in 0..stream.len()
            {
                let mut flipped = stream.clone();
                flipped[at] ^= 0x5a;
                let _ = zlib(&flipped, 4096);
                let _ = deflate(&flipped, 4096);
            }
        }
        assert!(deflate(&[0x03, 0x00], 10).is_ok());
        assert!(deflate(&[0x07], 10).unwrap_err().contains("kept back"));
        let noise: Vec<u8> = (0..4096u32).map(|n| (n.wrapping_mul(2654435761) >> 11) as u8).collect();
        let _ = deflate(&noise, 1 << 20);
    }
}
