const KRAKEN: u8 = 6;
const MERMAID: u8 = 10;
const LEVIATHAN: u8 = 12;
const LZB16: u8 = 2;
const SMALL_QUANTUM: usize = 0x4000;
const QUANTUM: usize = 0x40000;
const CHUNK: usize = 0x20000;

type Out<T> = Result<T, String>;

fn broken<T>(what: &str) -> Out<T>
{
    Err(format!("kraken: {what}"))
}

pub fn can_read(packed: &[u8]) -> bool
{
    packed.len() >= 2 && packed[0] & 0x0f == 0x0c && matches!(packed[1] & 0x7f, KRAKEN | MERMAID | LEVIATHAN | LZB16)
}

pub fn expand(packed: &[u8], size: usize) -> Out<Vec<u8>>
{
    let mut out = vec![0u8; size];
    let (mut src, mut pos) = (0usize, 0usize);
    while pos < size
    {
        let Some(head) = packed.get(src..src + 2)
        else
        {
            return broken("the stream ends before a quantum's header");
        };
        if head[0] & 0x0f != 0x0c
        {
            return broken("a quantum header that is not oodle's");
        }
        let codec = head[1] & 0x7f;
        if !matches!(codec, KRAKEN | MERMAID | LEVIATHAN | LZB16)
        {
            return Err(format!(
                "oodle codec {codec} is not kraken, mermaid, leviathan or lzb16, the four read without the game's library"
            ));
        }
        let stored = head[0] & 0x40 != 0;
        let summed = head[1] & 0x80 != 0;
        src += 2;
        let left = (size - pos).min(QUANTUM);
        if stored
        {
            let Some(body) = packed.get(src..src + left)
            else
            {
                return broken("a stored quantum runs past the end");
            };
            out[pos..pos + left].copy_from_slice(body);
            src += left;
            pos += left;
            continue;
        }
        if codec == LZB16
        {
            src = small_quanta(packed, src, &mut out, pos, pos + left, summed)?;
            pos += left;
            continue;
        }
        let top = be24(packed, src)?;
        let length = top & 0x3ffff;
        if length == 0x3ffff
        {
            if top >> 18 != 1
            {
                return broken("a quantum header of a kind not known");
            }
            let Some(&byte) = packed.get(src + 3)
            else
            {
                return broken("a filled quantum with no byte to fill it");
            };
            out[pos..pos + left].fill(byte);
            src += 4;
            pos += left;
            continue;
        }
        let length = length as usize + 1;
        src += match summed
        {
            true => 6,
            false => 3,
        };
        let Some(body) = packed.get(src..src + length)
        else
        {
            return broken("a quantum runs past the end of the stream");
        };
        match length == left
        {
            true => out[pos..pos + left].copy_from_slice(body),
            false => quantum(codec, &mut out, pos, pos + left, body)?,
        }
        src += length;
        pos += left;
    }
    Ok(out)
}

fn be24(bytes: &[u8], at: usize) -> Out<u32>
{
    match bytes.get(at..at + 3)
    {
        Some(b) => Ok(u32::from(b[0]) << 16 | u32::from(b[1]) << 8 | u32::from(b[2])),
        None => broken("a header runs past the end"),
    }
}

fn be16(bytes: &[u8], at: usize) -> Out<usize>
{
    match bytes.get(at..at + 2)
    {
        Some(b) => Ok(usize::from(b[0]) << 8 | usize::from(b[1])),
        None => broken("a quantum header runs past the end"),
    }
}

fn le16(bytes: &[u8], at: usize) -> Out<usize>
{
    match bytes.get(at..at + 2)
    {
        Some(b) => Ok(usize::from(b[0]) | usize::from(b[1]) << 8),
        None => broken("a split runs past the end"),
    }
}

fn small_quanta(packed: &[u8], mut src: usize, out: &mut [u8], start: usize, end: usize, summed: bool) -> Out<usize>
{
    let mut pos = start;
    while pos < end
    {
        let left = (end - pos).min(SMALL_QUANTUM);
        let top = be16(packed, src)?;
        let length = top & 0x3fff;
        if length == 0x3fff
        {
            if top >> 14 != 1
            {
                return broken("an lzb16 quantum header of a kind not known");
            }
            let Some(&byte) = packed.get(src + 2)
            else
            {
                return broken("a filled lzb16 quantum with no byte to fill it");
            };
            out[pos..pos + left].fill(byte);
            src += 3;
            pos += left;
            continue;
        }
        let length = length + 1;
        src += match summed
        {
            true => 5,
            false => 2,
        };
        let Some(body) = packed.get(src..src + length)
        else
        {
            return broken("an lzb16 quantum runs past the end of the stream");
        };
        match length.cmp(&left)
        {
            std::cmp::Ordering::Equal => out[pos..pos + left].copy_from_slice(body),
            std::cmp::Ordering::Less => lzb16(body, out, pos, pos + left)?,
            std::cmp::Ordering::Greater => return broken("an lzb16 quantum longer than what it makes"),
        }
        src += length;
        pos += left;
    }
    Ok(src)
}

fn lzb16(body: &[u8], out: &mut [u8], start: usize, end: usize) -> Out<()>
{
    let mut read = Bytes { data: body, at: 0 };
    let mut at = start;
    while at < end
    {
        let control = read.byte()?;
        let mut literals = usize::from(control & 0x0f);
        if literals == 15
        {
            literals += read.count()?;
        }
        let literals = literals.min(end - at);
        let Some(run) = body.get(read.at..read.at + literals)
        else
        {
            return broken("lzb16 literals past the quantum");
        };
        out[at..at + literals].copy_from_slice(run);
        read.at += literals;
        at += literals;
        if at == end
        {
            break;
        }
        let (length, back) = match control >> 4
        {
            15 =>
            {
                let escape = read.byte()?;
                match escape & 0x80
                {
                    0 =>
                    {
                        let back = read.word()?;
                        let more = match escape
                        {
                            127 => read.count()?,
                            _ => 0,
                        };
                        (19 + usize::from(escape) + more, back)
                    }
                    _ =>
                    {
                        let short = usize::from(escape >> 3 & 0x0f);
                        let more = match short
                        {
                            15 => read.count()?,
                            _ => 0,
                        };
                        (short + 4 + more, usize::from(escape & 0x07))
                    }
                }
            }
            code => (usize::from(code) + 4, read.word()?),
        };
        if back == 0 || back > at || at + length > end
        {
            return broken("an lzb16 match outside what has been written");
        }
        for i in at..at + length
        {
            out[i] = out[i - back];
        }
        at += length;
    }
    match read.at == body.len()
    {
        true => Ok(()),
        false => broken("an lzb16 quantum with bytes left over"),
    }
}

struct Bytes<'a>
{
    data: &'a [u8],
    at: usize,
}

impl Bytes<'_>
{
    fn byte(&mut self) -> Out<u8>
    {
        let Some(&byte) = self.data.get(self.at)
        else
        {
            return broken("an lzb16 quantum ends inside a command");
        };
        self.at += 1;
        Ok(byte)
    }

    fn word(&mut self) -> Out<usize>
    {
        Ok(usize::from(self.byte()?) | usize::from(self.byte()?) << 8)
    }

    fn count(&mut self) -> Out<usize>
    {
        let first = self.byte()?;
        match first < 0xc0
        {
            true => Ok(usize::from(first)),
            false => Ok(usize::from(first & 0x3f) << 8 | usize::from(self.byte()?)),
        }
    }
}

fn quantum(codec: u8, out: &mut [u8], start: usize, end: usize, body: &[u8]) -> Out<()>
{
    let (mut s, mut pos) = (0usize, start);
    while pos < end
    {
        let count = (end - pos).min(CHUNK);
        let src = &body[s.min(body.len())..];
        if src.len() < 4
        {
            return broken("a chunk with no room for its header");
        }
        let top = be24(src, 0)?;
        if top & 0x80_0000 == 0
        {
            let (used, bytes) = entropy(src, count)?;
            if bytes.len() != count
            {
                return broken("a chunk that came out the wrong length");
            }
            out[pos..pos + count].copy_from_slice(&bytes);
            s += used;
        }
        else
        {
            let used = (top & 0x7ffff) as usize;
            let mode = (top >> 19) & 0x0f;
            let Some(run) = src.get(3..3 + used)
            else
            {
                return broken("an lz chunk runs past its quantum");
            };
            match used.cmp(&count)
            {
                std::cmp::Ordering::Less => match codec
                {
                    KRAKEN => lz(mode, run, out, pos, count)?,
                    MERMAID => mermaid(mode, run, out, pos, count)?,
                    _ => leviathan(mode, run, out, pos, count)?,
                },
                std::cmp::Ordering::Equal if mode == 0 => out[pos..pos + count].copy_from_slice(run),
                _ => return broken("an lz chunk longer than what it makes"),
            }
            s += 3 + used;
        }
        pos += count;
    }
    Ok(())
}

struct High<'a>
{
    data: &'a [u8],
    at: usize,
}

impl<'a> High<'a>
{
    fn new(data: &'a [u8]) -> High<'a>
    {
        High { data, at: 0 }
    }

    fn peek(&self) -> u32
    {
        let (byte, shift) = (self.at / 8, self.at % 8);
        let mut v = 0u64;
        for i in 0..5
        {
            v = v << 8 | u64::from(*self.data.get(byte + i).unwrap_or(&0));
        }
        ((v >> (8 - shift)) & 0xffff_ffff) as u32
    }

    fn read(&mut self, n: u32) -> u32
    {
        if n == 0
        {
            return 0;
        }
        let v = self.peek() >> (32 - n);
        self.at += n as usize;
        v
    }

    fn bit(&mut self) -> u32
    {
        self.read(1)
    }

    fn skip(&mut self, n: u32)
    {
        self.at += n as usize;
    }

    fn used(&self) -> usize
    {
        self.at.div_ceil(8)
    }

    fn left(&self) -> usize
    {
        (self.data.len() * 8).saturating_sub(self.at)
    }
}

struct Low<'a>
{
    data: &'a [u8],
    back: bool,
    next: usize,
    buf: u64,
    have: u32,
    taken: usize,
}

impl<'a> Low<'a>
{
    fn forward(data: &'a [u8]) -> Low<'a>
    {
        Low {
            data,
            back: false,
            next: 0,
            buf: 0,
            have: 0,
            taken: 0,
        }
    }

    fn backward(data: &'a [u8]) -> Low<'a>
    {
        Low {
            data,
            back: true,
            next: 0,
            buf: 0,
            have: 0,
            taken: 0,
        }
    }

    fn fill(&mut self)
    {
        while self.have <= 56
        {
            let byte = match (self.back, self.next < self.data.len())
            {
                (_, false) => 0,
                (false, true) => self.data[self.next],
                (true, true) => self.data[self.data.len() - 1 - self.next],
            };
            self.buf |= u64::from(byte) << self.have;
            self.have += 8;
            self.next += 1;
        }
    }

    fn peek(&mut self, n: u32) -> u32
    {
        if self.have < n
        {
            self.fill();
        }
        (self.buf & ((1u64 << n) - 1)) as u32
    }

    fn skip(&mut self, n: u32)
    {
        self.buf >>= n;
        self.have -= n;
        self.taken += n as usize;
    }

    fn take(&mut self, n: u32) -> u32
    {
        let v = self.peek(n);
        self.skip(n);
        v
    }

    fn used(&self) -> usize
    {
        self.taken.div_ceil(8)
    }
}

fn entropy(src: &[u8], most: usize) -> Out<(usize, Vec<u8>)>
{
    if src.len() < 2
    {
        return broken("an entropy block with no header");
    }
    let kind = (src[0] >> 4) & 7;
    if kind == 0
    {
        let (length, head) = match src[0] >= 0x80
        {
            true => ((usize::from(src[0]) << 8 | usize::from(src[1])) & 0xfff, 2),
            false =>
            {
                let v = be24(src, 0)? as usize;
                if v & !0x3ffff != 0
                {
                    return broken("a stored block with its reserved bits set");
                }
                (v, 3)
            }
        };
        let Some(body) = src.get(head..head + length)
        else
        {
            return broken("a stored block runs past the end");
        };
        if length > most
        {
            return broken("a stored block bigger than its room");
        }
        return Ok((head + length, body.to_vec()));
    }
    let (packed, size, head) = match src[0] >= 0x80
    {
        true =>
        {
            let v = be24(src, 0)? as usize;
            let packed = v & 0x3ff;
            (packed, packed + ((v >> 10) & 0x3ff) + 1, 3)
        }
        false =>
        {
            let Some(b) = src.get(1..5)
            else
            {
                return broken("a long entropy header runs past the end");
            };
            let v = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize;
            let packed = v & 0x3ffff;
            let size = ((v >> 18 | usize::from(src[0]) << 14) & 0x3ffff) + 1;
            if packed >= size
            {
                return broken("an entropy block no smaller than what it makes");
            }
            (packed, size, 5)
        }
    };
    let Some(body) = src.get(head..head + packed)
    else
    {
        return broken("an entropy block runs past the end");
    };
    if size > most
    {
        return broken("an entropy block bigger than its room");
    }
    let made = match kind
    {
        1 => tans(body, size)?,
        2 => huffman(body, size, false)?,
        3 => runs(body, size)?,
        4 => huffman(body, size, true)?,
        5 => several(body, size)?,
        _ => return broken("an entropy block of a kind not known"),
    };
    Ok((head + packed, made))
}

fn several(src: &[u8], size: usize) -> Out<Vec<u8>>
{
    if src.len() < 6
    {
        return broken("a recursive block too short");
    }
    let mut count = src[0] & 0x7f;
    if count < 2
    {
        return broken("a recursive block of fewer than two");
    }
    if src[0] & 0x80 != 0
    {
        return multi_array(src, size);
    }
    let mut out = Vec::with_capacity(size);
    let mut s = 1;
    while count > 0
    {
        let (used, made) = entropy(&src[s..], size - out.len())?;
        out.extend_from_slice(&made);
        s += used;
        count -= 1;
    }
    if out.len() != size || s != src.len()
    {
        return broken("a recursive block that does not add up");
    }
    Ok(out)
}

fn multi_array(src: &[u8], size: usize) -> Out<Vec<u8>>
{
    let (used, mut made) = arrays(src, size, 1)?;
    match (used == src.len(), made.pop())
    {
        (true, Some(one)) if one.len() == size => Ok(one),
        _ => broken("a multi-array block that does not add up"),
    }
}

fn arrays(src: &[u8], most: usize, outputs: usize) -> Out<(usize, Vec<Vec<u8>>)>
{
    let Some(&first) = src.first()
    else
    {
        return broken("a multi-array block with no header");
    };
    if first & 0x80 == 0
    {
        return broken("a multi-array block without its flag");
    }
    let count = usize::from(first & 0x3f);
    let mut s = 1;
    let mut total = 0usize;
    if count == 0
    {
        let mut made = Vec::with_capacity(outputs);
        for _ in 0..outputs
        {
            let (used, bytes) = entropy(&src[s.min(src.len())..], most - total)?;
            total += bytes.len();
            s += used;
            made.push(bytes);
        }
        return Ok((s, made));
    }
    let mut arrays = Vec::with_capacity(count);
    for _ in 0..count
    {
        let (used, made) = entropy(&src[s.min(src.len())..], most - total)?;
        total += made.len();
        s += used;
        arrays.push(made);
    }
    let q = le16(src, s)?;
    s += 2;
    let (used, mut indexes) = entropy(&src[s.min(src.len())..], usize::MAX)?;
    s += used;
    let every = q & 0x8000 != 0;
    let widths: Vec<u8> = match q & 0x8000
    {
        0 =>
        {
            let many = match indexes.len().checked_sub(outputs)
            {
                Some(many) if many > 0 => many,
                _ => return broken("a multi-array block with no runs"),
            };
            let (used, widths) = entropy(&src[s..], many)?;
            s += used;
            if widths.len() != many || widths.iter().any(|&w| w > 16)
            {
                return broken("multi-array run widths that do not fit");
            }
            widths
        }
        _ =>
        {
            let widths = indexes
                .iter()
                .map(|&t| match t & 0x0f
                {
                    0 => 0,
                    _ => t >> 4,
                })
                .collect();
            for index in indexes.iter_mut()
            {
                *index &= 0x0f;
            }
            widths
        }
    };
    let bits = q & 0x3fff;
    let Some(packed) = src.get(s..s + bits)
    else
    {
        return broken("multi-array run lengths past the end");
    };
    s += bits;
    let turned: Vec<u8> = packed.iter().rev().copied().collect();
    let mut forward = High::new(packed);
    let mut backward = High::new(&turned);
    let lengths: Vec<usize> = widths
        .iter()
        .enumerate()
        .map(|(i, &width)| {
            let r = match i % 2
            {
                0 => &mut forward,
                _ => &mut backward,
            };
            1usize << width | r.read(u32::from(width)) as usize
        })
        .collect();
    if forward.used() + backward.used() > packed.len()
    {
        return broken("multi-array run lengths that do not meet");
    }
    let mut taken = vec![0usize; count];
    let mut next = lengths.into_iter();
    let mut indexes = indexes.into_iter();
    let mut made = Vec::with_capacity(outputs);
    for _ in 0..outputs
    {
        let mut out = Vec::new();
        loop
        {
            let Some(source) = indexes.next()
            else
            {
                return broken("a multi-array block that never ends");
            };
            if source == 0
            {
                if every && next.next().is_none()
                {
                    return broken("a multi-array nought with no length");
                }
                break;
            }
            let Some(array) = arrays.get(usize::from(source) - 1)
            else
            {
                return broken("a multi-array run from an array that is not there");
            };
            let at = &mut taken[usize::from(source) - 1];
            let Some(length) = next.next()
            else
            {
                return broken("a multi-array run with no length");
            };
            let Some(run) = array.get(*at..*at + length)
            else
            {
                return broken("a multi-array run past the end of its array");
            };
            out.extend_from_slice(run);
            *at += length;
        }
        made.push(out);
    }
    if indexes.next().is_some() || next.next().is_some()
    {
        return broken("a multi-array block with runs left over");
    }
    if taken.iter().zip(&arrays).any(|(&at, array)| at != array.len())
    {
        return broken("a multi-array block that does not add up");
    }
    Ok((s, made))
}

fn runs(src: &[u8], size: usize) -> Out<Vec<u8>>
{
    if src.len() <= 1
    {
        return match src.first()
        {
            Some(&byte) => Ok(vec![byte; size]),
            None => broken("an empty run length block"),
        };
    }
    let commands = match src[0]
    {
        0 => src[1..].to_vec(),
        _ =>
        {
            let (used, mut made) = entropy(src, usize::MAX)?;
            made.extend_from_slice(&src[used..]);
            made
        }
    };
    let (mut front, mut back) = (0usize, commands.len());
    let mut out = Vec::with_capacity(size);
    let mut fill = 0u8;
    let word = |at: usize| usize::from(commands[at - 2]) | usize::from(commands[at - 1]) << 8;
    while front < back
    {
        let cmd = u32::from(commands[back - 1]);
        let (copy, run) = if cmd.wrapping_sub(1) >= 0x2f
        {
            back -= 1;
            ((!cmd & 0x0f) as usize, (cmd >> 4) as usize)
        }
        else if cmd >= 0x10
        {
            if back < 2
            {
                return broken("a run command cut short");
            }
            let data = word(back) - 4096;
            back -= 2;
            (data & 0x3f, data >> 6)
        }
        else if cmd == 1
        {
            fill = commands[front];
            front += 1;
            back -= 1;
            (0, 0)
        }
        else if cmd >= 9
        {
            if back < 2
            {
                return broken("a run command cut short");
            }
            let run = (word(back) - 0x8ff) * 128;
            back -= 2;
            (0, run)
        }
        else
        {
            if back < 2
            {
                return broken("a run command cut short");
            }
            let copy = (word(back) - 511) * 64;
            back -= 2;
            (copy, 0)
        };
        if front + copy > back || out.len() + copy + run > size
        {
            return broken("a run that goes past its room");
        }
        out.extend_from_slice(&commands[front..front + copy]);
        front += copy;
        out.resize(out.len() + run, fill);
    }
    if front != back || out.len() != size
    {
        return broken("a run length block that does not add up");
    }
    Ok(out)
}

const PREFIX: [usize; 12] = [0, 0, 2, 6, 14, 30, 62, 126, 254, 510, 766, 1022];

fn huffman(src: &[u8], size: usize, halves: bool) -> Out<Vec<u8>>
{
    let mut r = High::new(src);
    let mut prefix = PREFIX;
    let mut syms = [0u8; 1280];
    let count = match (r.bit(), r.bit())
    {
        (0, _) =>
        {
            r.at -= 1;
            old_lengths(&mut r, &mut syms, &mut prefix)?
        }
        (1, 0) => new_lengths(&mut r, &mut syms, &mut prefix)?,
        _ => return broken("a huffman table of a kind not known"),
    };
    let mut s = r.used();
    if count == 1
    {
        return Ok(vec![syms[0]; size]);
    }
    let table = lookup(&prefix, &syms)?;
    match halves
    {
        false =>
        {
            if s + 3 > src.len()
            {
                return broken("a huffman block too short for its split");
            }
            let split = le16(src, s)?;
            s += 2;
            three(&src[s..], split, &table, size)
        }
        true =>
        {
            if s + 6 > src.len()
            {
                return broken("a huffman block too short for its splits");
            }
            let half = size.div_ceil(2);
            let split = usize::from(src[s]) | usize::from(src[s + 1]) << 8 | usize::from(src[s + 2]) << 16;
            s += 3;
            if split > src.len() - s
            {
                return broken("a huffman split past the end");
            }
            let mid = s + split;
            let left = le16(src, s)?;
            s += 2;
            if mid - s < left + 2 || src.len() - mid < 3
            {
                return broken("a huffman split that does not fit");
            }
            let right = le16(src, mid)?;
            if src.len() - (mid + 2) < right + 2
            {
                return broken("a huffman split that does not fit");
            }
            let mut out = three(&src[s..mid], left, &table, half)?;
            out.extend(three(&src[mid + 2..], right, &table, size - half)?);
            Ok(out)
        }
    }
}

fn three(src: &[u8], split: usize, table: &[(u8, u8)], size: usize) -> Out<Vec<u8>>
{
    if split > src.len()
    {
        return broken("a huffman split past its streams");
    }
    let mut first = Low::forward(&src[..split]);
    let mut last = Low::backward(&src[split..]);
    let mut middle = Low::forward(&src[split..]);
    let mut out = Vec::with_capacity(size);
    for i in 0..size
    {
        let stream = match i % 3
        {
            0 => &mut first,
            1 => &mut last,
            _ => &mut middle,
        };
        let (length, symbol) = table[stream.peek(11) as usize];
        stream.skip(u32::from(length));
        out.push(symbol);
    }
    if first.used() != split || last.used() + middle.used() != src.len() - split
    {
        return broken("huffman streams that do not meet");
    }
    Ok(out)
}

fn lookup(prefix: &[usize; 12], syms: &[u8]) -> Out<Vec<(u8, u8)>>
{
    let mut lengths = [0u8; 2048];
    let mut symbols = [0u8; 2048];
    let mut slot = 0usize;
    for length in 1..=11usize
    {
        let (start, count) = (PREFIX[length], prefix[length] - PREFIX[length]);
        let step = 1usize << (11 - length);
        if slot + count * step > 2048
        {
            return broken("huffman code lengths that overflow");
        }
        for j in 0..count
        {
            lengths[slot..slot + step].fill(length as u8);
            symbols[slot..slot + step].fill(syms[start + j]);
            slot += step;
        }
    }
    if slot != 2048
    {
        return broken("huffman code lengths that do not fill the table");
    }
    Ok((0..2048u16)
        .map(|i| {
            let turned = usize::from(i.reverse_bits() >> 5);
            (lengths[turned], symbols[turned])
        })
        .collect())
}

fn gamma(r: &mut High) -> Out<usize>
{
    let top = r.peek();
    if top & 0xff00_0000 == 0
    {
        return broken("a gamma number too long");
    }
    Ok(r.read(2 * (top.leading_zeros() + 1)) as usize - 1)
}

fn old_lengths(r: &mut High, syms: &mut [u8], prefix: &mut [usize; 12]) -> Out<usize>
{
    if r.bit() == 0
    {
        let count = r.read(8) as usize;
        match count
        {
            0 => return broken("a huffman table of no symbols"),
            1 => syms[0] = r.read(8) as u8,
            _ =>
            {
                let width = r.read(3);
                if width > 4
                {
                    return broken("a sparse huffman table too wide");
                }
                for _ in 0..count
                {
                    let symbol = r.read(8) as u8;
                    let length = r.read(width) as usize + 1;
                    if length > 11
                    {
                        return broken("a huffman code longer than eleven");
                    }
                    syms[prefix[length]] = symbol;
                    prefix[length] += 1;
                }
            }
        }
        return Ok(count);
    }
    let forced = r.read(2);
    let limit = 1u32 << (31 - (20 >> forced));
    let mut skip = r.bit() == 1;
    let (mut symbol, mut total, mut average) = (0usize, 0usize, 32i32);
    loop
    {
        if !skip
        {
            symbol += gamma(r)?;
            if symbol >= 256
            {
                break;
            }
        }
        skip = false;
        let mut run = gamma(r)?;
        if symbol + run > 256
        {
            return broken("a huffman run past the last symbol");
        }
        total += run;
        while run > 0
        {
            let top = r.peek();
            if top < limit
            {
                return broken("a huffman length step too long");
            }
            let zeros = top.leading_zeros();
            let v = r.read(zeros + forced + 1) as i32 + ((zeros as i32 - 1) << forced);
            let length = (-(v & 1) ^ (v >> 1)) + ((average + 2) >> 2);
            if !(1..=11).contains(&length)
            {
                return broken("a huffman code of no length or longer than eleven");
            }
            average = length + ((3 * average + 2) >> 2);
            syms[prefix[length as usize]] = symbol as u8;
            prefix[length as usize] += 1;
            symbol += 1;
            run -= 1;
        }
        if symbol == 256
        {
            break;
        }
    }
    match symbol == 256 && total >= 2
    {
        true => Ok(total),
        false => broken("a huffman table that does not cover the bytes"),
    }
}

fn new_lengths(r: &mut High, syms: &mut [u8], prefix: &mut [usize; 12]) -> Out<usize>
{
    let forced = r.read(2);
    let count = r.read(8) as usize + 1;
    let fluff = fluff(r, count);
    let mut values = vec![0u32; count + fluff + 16];
    rice_lengths(r, &mut values[..count + fluff])?;
    rice_bits(r, &mut values[..count], forced)?;
    let mut sum = 0x1ei32;
    let mut lengths = Vec::with_capacity(count);
    for &value in &values[..count]
    {
        let v = value as i32;
        let v = -(v & 1) ^ (v >> 1);
        let length = v + (sum >> 2) + 1;
        if !(1..=11).contains(&length)
        {
            return broken("a huffman code of no length or longer than eleven");
        }
        lengths.push(length as usize);
        sum += v;
    }
    let mut next = lengths.into_iter();
    for (start, many) in ranges(r, count, fluff, &values[count..])?
    {
        for symbol in start..start + many
        {
            let Some(length) = next.next()
            else
            {
                return broken("huffman ranges longer than the lengths");
            };
            syms[prefix[length]] = symbol as u8;
            prefix[length] += 1;
        }
    }
    Ok(count)
}

fn fluff(r: &mut High, count: usize) -> usize
{
    if count == 256
    {
        return 0;
    }
    let x = (257 - count).min(count) * 2;
    let y = usize::BITS - (x - 1).leading_zeros();
    let v = (r.peek() >> (32 - y)) as usize;
    let z = (1usize << y) - x;
    match (v >> 1) >= z
    {
        true =>
        {
            r.skip(y);
            v - z
        }
        false =>
        {
            r.skip(y - 1);
            v >> 1
        }
    }
}

fn rice_lengths(r: &mut High, out: &mut [u32]) -> Out<()>
{
    for value in out.iter_mut()
    {
        let mut zeros = 0u32;
        loop
        {
            if r.left() == 0
            {
                return broken("rice lengths run past the end");
            }
            match r.bit()
            {
                1 => break,
                _ => zeros += 1,
            }
        }
        *value = zeros;
    }
    Ok(())
}

fn rice_bits(r: &mut High, out: &mut [u32], width: u32) -> Out<()>
{
    if width == 0
    {
        return Ok(());
    }
    if r.left() < out.len() * width as usize
    {
        return broken("rice bits run past the end");
    }
    for value in out.iter_mut()
    {
        *value = *value << width | r.read(width);
    }
    Ok(())
}

fn ranges(r: &mut High, count: usize, fluff: usize, gaps: &[u32]) -> Out<Vec<(usize, usize)>>
{
    let mut k = 0;
    let mut symbol = 0usize;
    if fluff & 1 == 1
    {
        let v = gaps[0];
        k = 1;
        if v >= 8
        {
            return broken("a symbol range starting too far out");
        }
        symbol = (r.read(v + 1) + (1 << (v + 1)) - 1) as usize;
    }
    let (mut used, mut out) = (0usize, Vec::new());
    for _ in 0..fluff >> 1
    {
        let (v, w) = (gaps[k], gaps[k + 1]);
        if v >= 9 || w >= 8
        {
            return broken("a symbol range too wide");
        }
        let many = (r.read(v) + (1 << v)) as usize;
        let space = (r.read(w + 1) + (1 << (w + 1)) - 1) as usize;
        out.push((symbol, many));
        used += many;
        symbol += many + space;
        k += 2;
    }
    if symbol >= 256 || used >= count || symbol + count - used > 256
    {
        return broken("symbol ranges past the last byte");
    }
    out.push((symbol, count - used));
    Ok(out)
}

#[derive(Clone, Copy, Default)]
struct Entry
{
    symbol: u8,
    bits: u32,
    w: u32,
}

fn tans(src: &[u8], size: usize) -> Out<Vec<u8>>
{
    if src.len() < 8 || size < 5
    {
        return broken("a tans block too short");
    }
    let mut r = High::new(src);
    if r.bit() != 0
    {
        return broken("a tans block with its reserved bit set");
    }
    let width = r.read(2) + 8;
    let (singles, weighted) = tans_table(&mut r, width)?;
    let s = r.used();
    if s >= src.len()
    {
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
    if body_size > 0
    {
        'all: loop
        {
            for stream in [&mut forward, &mut backward]
            {
                for held in state.iter_mut()
                {
                    let Some(entry) = table.get(*held as usize)
                    else
                    {
                        return broken("a tans state outside its table");
                    };
                    out.push(entry.symbol);
                    *held = stream.take(entry.bits) + entry.w;
                    if out.len() >= body_size
                    {
                        break 'all;
                    }
                }
            }
        }
    }
    for held in state
    {
        if held > 0xff
        {
            return broken("a tans state that is not a byte at the end");
        }
        out.push(held as u8);
    }
    Ok(out)
}

fn tans_table(r: &mut High, width: u32) -> Out<(Vec<u8>, Vec<u32>)>
{
    let whole = 1u32 << width;
    let (mut singles, mut weighted) = (Vec::new(), Vec::new());
    if r.bit() == 1
    {
        let q = r.read(3);
        let count = r.read(8) as usize + 1;
        if count < 2
        {
            return broken("a tans table of one symbol");
        }
        let fluff = fluff(r, count);
        let mut rice = vec![0u32; count + fluff + 16];
        rice_lengths(r, &mut rice[..count + fluff])?;
        let found = ranges(r, count, fluff, &rice[count..])?;
        let (mut k, mut average, mut sum) = (0usize, 6i32, 0i32);
        for (start, many) in found
        {
            for symbol in start..start + many
            {
                let extra = q + rice[k];
                k += 1;
                if extra > 15
                {
                    return broken("a tans weight too wide");
                }
                let mut v = r.read(extra) as i32 + (1 << extra) - (1 << q);
                let quarter = average >> 2;
                let mut limit = 2 * quarter;
                if v <= limit
                {
                    v = quarter + (-(v & 1) ^ ((v as u32) >> 1) as i32);
                }
                if limit > v
                {
                    limit = v;
                }
                v += 1;
                average += limit - quarter;
                match v
                {
                    1 => singles.push(symbol as u8),
                    v if v >= 2 => weighted.push((symbol as u32) << 16 | v as u32),
                    _ => {}
                }
                sum += v;
            }
        }
        if sum != whole as i32
        {
            return broken("tans weights that do not add up");
        }
        return Ok((singles, weighted));
    }
    let count = r.read(3) + 1;
    let wide = 32 - width.leading_zeros();
    let most = r.read(wide);
    if most == 0 || most > width
    {
        return broken("a tans table with no room for its steps");
    }
    let mut seen = [false; 256];
    let (mut weight, mut total) = (0u32, 0u32);
    for _ in 0..count
    {
        let symbol = r.read(8);
        if seen[symbol as usize]
        {
            return broken("a tans symbol named twice");
        }
        weight += r.read(most);
        if weight == 0
        {
            return broken("a tans symbol of no weight");
        }
        seen[symbol as usize] = true;
        match weight
        {
            1 => singles.push(symbol as u8),
            _ => weighted.push(symbol << 16 | weight),
        }
        total += weight;
    }
    let symbol = r.read(8);
    if seen[symbol as usize] || total >= whole || whole - total < weight || whole - total <= 1
    {
        return broken("a tans table whose last weight does not fit");
    }
    weighted.push(symbol << 16 | (whole - total));
    singles.sort_unstable();
    weighted.sort_unstable();
    Ok((singles, weighted))
}

fn tans_lookup(singles: &[u8], weighted: &[u32], width: u32) -> Vec<Entry>
{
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
    for (i, &symbol) in singles.iter().enumerate()
    {
        if let Some(slot) = table.get_mut(left + i)
        {
            *slot = Entry { symbol, bits: width, w: 0 };
        }
    }
    let put = |table: &mut Vec<Entry>, at: usize, entry: Entry| {
        if let Some(slot) = table.get_mut(at)
        {
            *slot = entry;
        }
    };
    let mut sum = 0usize;
    for &packed in weighted
    {
        let weight = (packed & 0xffff) as usize;
        let symbol = (packed >> 16) as u8;
        if weight > 4
        {
            let top = usize::BITS - 1 - weight.leading_zeros();
            let mut z = width - top;
            let mut entry = Entry {
                symbol,
                bits: z,
                w: ((whole - 1) & (weight << z)) as u32,
            };
            let mut add = 1u32 << z;
            let mut x = (1usize << (top + 1)) - weight;
            for (j, dest) in lanes.iter_mut().enumerate()
            {
                let y = (weight + (sum.wrapping_sub(j + 1) & 3)) >> 2;
                if x >= y
                {
                    for _ in 0..y
                    {
                        put(&mut table, *dest, entry);
                        *dest += 1;
                        entry.w += add;
                    }
                    x -= y;
                }
                else
                {
                    for _ in 0..x
                    {
                        put(&mut table, *dest, entry);
                        *dest += 1;
                        entry.w += add;
                    }
                    z -= 1;
                    add >>= 1;
                    entry.bits = z;
                    entry.w = 0;
                    for _ in 0..y - x
                    {
                        put(&mut table, *dest, entry);
                        *dest += 1;
                        entry.w += add;
                    }
                    x = weight;
                }
            }
        }
        else
        {
            let mut bits = ((1u32 << weight) - 1) << (sum & 3);
            bits |= bits >> 4;
            let mut w = weight;
            for _ in 0..weight
            {
                let lane = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let dest = lanes[lane];
                lanes[lane] += 1;
                let top = usize::BITS - 1 - w.leading_zeros();
                let bits_here = width - top;
                put(
                    &mut table,
                    dest,
                    Entry {
                        symbol,
                        bits: bits_here,
                        w: ((whole - 1) & (w << bits_here)) as u32,
                    },
                );
                w += 1;
            }
        }
        sum += weight;
    }
    table
}

fn lz(mode: u32, src: &[u8], out: &mut [u8], pos: usize, count: usize) -> Out<()>
{
    if mode > 1
    {
        return broken("an lz chunk of a mode not known");
    }
    if src.len() < 13
    {
        return broken("an lz chunk too short");
    }
    let (mut s, start) = match pos
    {
        0 if count >= 8 =>
        {
            out[..8].copy_from_slice(&src[..8]);
            (8, 8)
        }
        _ => (0, pos),
    };
    if src[s] & 0x80 != 0
    {
        return broken("an lz chunk with excess bytes, which hellea does not read");
    }
    let (used, literals) = entropy(&src[s..], count)?;
    s += used;
    let (used, commands) = entropy(&src[s..], count)?;
    s += used;
    if src.len() < s + 3
    {
        return broken("an lz chunk cut short before its offsets");
    }
    let (scale, packed_offsets, low) = match src[s] & 0x80
    {
        0 =>
        {
            let (used, offsets) = entropy(&src[s..], commands.len())?;
            s += used;
            (0, offsets, None)
        }
        _ =>
        {
            let scale = i32::from(src[s]) - 127;
            s += 1;
            let (used, offsets) = entropy(&src[s..], commands.len())?;
            s += used;
            let low = match scale
            {
                1 => None,
                _ =>
                {
                    let (used, low) = entropy(&src[s..], offsets.len())?;
                    if low.len() != offsets.len()
                    {
                        return broken("scaled offsets without their low bits");
                    }
                    s += used;
                    Some(low)
                }
            };
            (scale, offsets, low)
        }
    };
    let (used, packed_lengths) = entropy(&src[s..], count >> 2)?;
    s += used;
    let (offsets, lengths) = unpack(&src[s..], &packed_offsets, low.as_deref(), scale, &packed_lengths)?;
    play(mode, out, start, pos + count, &literals, &commands, &offsets, &lengths)
}

fn unpack(src: &[u8], packed_offsets: &[u8], low: Option<&[u8]>, scale: i32, packed_lengths: &[u8]) -> Out<(Vec<i32>, Vec<u32>)>
{
    let turned: Vec<u8> = src.iter().rev().copied().collect();
    let mut a = High::new(src);
    let mut b = High::new(&turned);
    let top = b.peek();
    if top < 0x2000
    {
        return broken("an lz chunk whose long lengths cannot be counted");
    }
    let zeros = top.leading_zeros();
    b.skip(zeros);
    let long_count = b.read(zeros + 1) as usize - 1;
    if long_count > 512
    {
        return broken("more long lengths than a chunk can hold");
    }
    let mut offsets = Vec::with_capacity(packed_offsets.len());
    for (i, &v) in packed_offsets.iter().enumerate()
    {
        let r = match i % 2
        {
            0 => &mut a,
            _ => &mut b,
        };
        let offset = match scale
        {
            0 => -(distance(r, u32::from(v)) as i32),
            _ =>
            {
                let n = u32::from(v >> 3);
                if n > 26
                {
                    return broken("an offset too wide");
                }
                let far = (8 + u32::from(v & 7)) << n | r.read(n);
                8 - far as i32
            }
        };
        offsets.push(offset);
    }
    if let Some(low) = low
    {
        for (offset, &bits) in offsets.iter_mut().zip(low)
        {
            *offset = scale * *offset - i32::from(bits);
        }
    }
    let mut long = Vec::with_capacity(long_count);
    for i in 0..long_count
    {
        let r = match i % 2
        {
            0 => &mut a,
            _ => &mut b,
        };
        long.push(length(r)?);
    }
    if a.used() + b.used() != src.len()
    {
        return broken("offset streams that do not meet");
    }
    let mut long = long.into_iter();
    let mut lengths = Vec::with_capacity(packed_lengths.len());
    for &v in packed_lengths
    {
        let v = match v
        {
            255 => match long.next()
            {
                Some(more) => more + 255,
                None => return broken("a long length that is not there"),
            },
            v => u32::from(v),
        };
        lengths.push(v + 3);
    }
    if long.next().is_some()
    {
        return broken("long lengths left over");
    }
    Ok((offsets, lengths))
}

fn distance(r: &mut High, v: u32) -> u32
{
    match v < 0xf0
    {
        true =>
        {
            let n = (v >> 4) + 4;
            let x = 1 << n | r.read(n);
            (x << 4) + (v & 0x0f) - 248
        }
        false =>
        {
            let n = v - 0xf0 + 4;
            let x = 1 << n | r.read(n);
            8_322_816 + (x << 12) + r.read(12)
        }
    }
}

fn length(r: &mut High) -> Out<u32>
{
    let top = r.peek();
    let zeros = top.leading_zeros();
    if top == 0 || zeros >= 12
    {
        return broken("a long length too long");
    }
    r.skip(zeros);
    Ok(r.read(zeros + 7) - 64)
}

#[allow(clippy::too_many_arguments)]
fn play(
    mode: u32,
    out: &mut [u8],
    start: usize,
    end: usize,
    literals: &[u8],
    commands: &[u8],
    offsets: &[i32],
    lengths: &[u32],
) -> Out<()>
{
    let mut recent = [-8i32; 3];
    let mut last = -8i32;
    let (mut d, mut lit, mut off, mut len) = (start, 0usize, 0usize, 0usize);
    let next_length = |len: &mut usize| -> Out<usize> {
        let Some(&v) = lengths.get(*len)
        else
        {
            return broken("a command wants a length that is not there");
        };
        *len += 1;
        Ok(v as usize)
    };
    for &f in commands
    {
        let litlen = match f & 3
        {
            3 => next_length(&mut len)?,
            n => usize::from(n),
        };
        let index = usize::from(f >> 6);
        let short = usize::from((f >> 2) & 0x0f);
        if d + litlen > end || lit + litlen > literals.len()
        {
            return broken("literals past the end");
        }
        copy_literals(mode, out, d, &literals[lit..lit + litlen], last)?;
        d += litlen;
        lit += litlen;
        let offset = match index
        {
            3 =>
            {
                let Some(&o) = offsets.get(off)
                else
                {
                    return broken("a command wants an offset that is not there");
                };
                off += 1;
                recent[2] = recent[1];
                recent[1] = recent[0];
                o
            }
            i =>
            {
                let o = recent[i];
                for k in (1..=i).rev()
                {
                    recent[k] = recent[k - 1];
                }
                o
            }
        };
        recent[0] = offset;
        last = offset;
        let length = match short
        {
            15 => 14 + next_length(&mut len)?,
            n => n + 2,
        };
        if offset >= 0 || (-offset) as usize > d || d + length > end
        {
            return broken("a match outside what has been written");
        }
        let from = d - (-offset) as usize;
        for i in 0..length
        {
            out[d + i] = out[from + i];
        }
        d += length;
    }
    if off != offsets.len() || len != lengths.len()
    {
        return broken("offsets or lengths left over");
    }
    if end - d != literals.len() - lit
    {
        return broken("literals that do not fill the end");
    }
    copy_literals(mode, out, d, &literals[lit..], last)
}

fn copy_literals(mode: u32, out: &mut [u8], at: usize, literals: &[u8], last: i32) -> Out<()>
{
    match mode
    {
        1 => out[at..at + literals.len()].copy_from_slice(literals),
        _ =>
        {
            let back = (-last) as usize;
            if back > at
            {
                return broken("delta literals before the start");
            }
            for (i, &byte) in literals.iter().enumerate()
            {
                out[at + i] = byte.wrapping_add(out[at + i - back]);
            }
        }
    }
    Ok(())
}

fn mermaid(mode: u32, src: &[u8], out: &mut [u8], pos: usize, count: usize) -> Out<()>
{
    if mode > 1
    {
        return broken("a mermaid chunk of a mode not known");
    }
    if src.len() < 10
    {
        return broken("a mermaid chunk too short");
    }
    let (mut s, skip) = match pos
    {
        0 if count >= 8 =>
        {
            out[..8].copy_from_slice(&src[..8]);
            (8, 8)
        }
        _ => (0, 0),
    };
    let (used, literals) = entropy(&src[s..], count)?;
    s += used;
    let (used, commands) = entropy(&src[s..], count)?;
    s += used;
    let split = match count <= 0x10000
    {
        true => commands.len(),
        false =>
        {
            let split = le16(src, s)?;
            s += 2;
            if split > commands.len()
            {
                return broken("a mermaid command split past its commands");
            }
            split
        }
    };
    let near = match le16(src, s)?
    {
        0xffff =>
        {
            s += 2;
            let (used, high) = entropy(&src[s..], count >> 1)?;
            s += used;
            let (used, low) = entropy(&src[s..], count >> 1)?;
            s += used;
            if low.len() != high.len()
            {
                return broken("near offsets whose halves differ in length");
            }
            low.iter()
                .zip(&high)
                .map(|(&low, &high)| u16::from(low) | u16::from(high) << 8)
                .collect()
        }
        many =>
        {
            let Some(words) = src.get(s + 2..s + 2 + 2 * many)
            else
            {
                return broken("near offsets past the end");
            };
            s += 2 + 2 * many;
            words
                .chunks_exact(2)
                .map(|w| u16::from_le_bytes([w[0], w[1]]))
                .collect::<Vec<u16>>()
        }
    };
    let Some(b) = src.get(s..s + 3)
    else
    {
        return broken("a mermaid chunk cut short before its far offsets");
    };
    let sizes = usize::from(b[0]) | usize::from(b[1]) << 8 | usize::from(b[2]) << 16;
    s += 3;
    let (mut first, mut second) = (sizes >> 12, sizes & 0xfff);
    if sizes != 0 && first == 4095
    {
        first = le16(src, s)?;
        s += 2;
    }
    if sizes != 0 && second == 4095
    {
        second = le16(src, s)?;
        s += 2;
    }
    let far = [
        far_offsets(src, &mut s, first, pos)?,
        far_offsets(src, &mut s, second, pos + 0x10000)?,
    ];
    let mut tape = Tape {
        literals: &literals,
        lit: 0,
        near: &near,
        next_near: 0,
        lengths: &src[s..],
        len: 0,
        recent: -8,
    };
    let end = pos + count;
    for (half, commands) in [&commands[..split], &commands[split..]].into_iter().enumerate()
    {
        let begin = pos + half * 0x10000;
        if begin >= end
        {
            break;
        }
        let start = match half
        {
            0 => begin + skip,
            _ => begin,
        };
        tape.half(mode, out, begin, start, (begin + 0x10000).min(end), commands, &far[half])?;
    }
    if tape.lit != literals.len() || tape.next_near != near.len() || tape.len != tape.lengths.len()
    {
        return broken("a mermaid chunk with literals, offsets or lengths left over");
    }
    Ok(())
}

fn far_offsets(src: &[u8], s: &mut usize, many: usize, reach: usize) -> Out<Vec<usize>>
{
    let mut out = Vec::with_capacity(many);
    for _ in 0..many
    {
        let Some(b) = src.get(*s..*s + 3)
        else
        {
            return broken("far offsets past the end");
        };
        let mut offset = usize::from(b[0]) | usize::from(b[1]) << 8 | usize::from(b[2]) << 16;
        *s += 3;
        if reach >= 0xc0_0000 - 1 && offset >= 0xc0_0000
        {
            let Some(&top) = src.get(*s)
            else
            {
                return broken("a far offset missing its top byte");
            };
            offset += usize::from(top) << 22;
            *s += 1;
        }
        if offset > reach
        {
            return broken("a far offset before the start");
        }
        out.push(offset);
    }
    Ok(out)
}

struct Tape<'a>
{
    literals: &'a [u8],
    lit: usize,
    near: &'a [u16],
    next_near: usize,
    lengths: &'a [u8],
    len: usize,
    recent: isize,
}

impl Tape<'_>
{
    #[allow(clippy::too_many_arguments)]
    fn half(&mut self, mode: u32, out: &mut [u8], begin: usize, start: usize, end: usize, commands: &[u8], far: &[usize]) -> Out<()>
    {
        let (mut d, mut next_far) = (start, 0usize);
        for &flag in commands
        {
            match flag
            {
                24.. =>
                {
                    let many = usize::from(flag & 7);
                    self.literals(mode, out, d, many, end)?;
                    d += many;
                    if flag < 0x80
                    {
                        self.recent = -(self.near_offset()? as isize);
                    }
                    d = copy_match(out, d, self.recent, usize::from((flag >> 3) & 0x0f), end)?;
                }
                0 =>
                {
                    let many = self.long()? + 64;
                    self.literals(mode, out, d, many, end)?;
                    d += many;
                }
                1 =>
                {
                    let length = self.long()? + 91;
                    self.recent = -(self.near_offset()? as isize);
                    d = copy_match(out, d, self.recent, length, end)?;
                }
                _ =>
                {
                    let length = match flag
                    {
                        2 => self.long()? + 29,
                        _ => usize::from(flag) + 5,
                    };
                    let Some(&offset) = far.get(next_far)
                    else
                    {
                        return broken("a command wants a far offset that is not there");
                    };
                    next_far += 1;
                    self.recent = (begin - offset) as isize - d as isize;
                    d = copy_match(out, d, self.recent, length, end)?;
                }
            }
        }
        if next_far != far.len()
        {
            return broken("far offsets left over");
        }
        self.literals(mode, out, d, end - d, end)
    }

    fn near_offset(&mut self) -> Out<u16>
    {
        let Some(&offset) = self.near.get(self.next_near)
        else
        {
            return broken("a command wants a near offset that is not there");
        };
        self.next_near += 1;
        Ok(offset)
    }

    fn long(&mut self) -> Out<usize>
    {
        let Some(&byte) = self.lengths.get(self.len)
        else
        {
            return broken("a command wants a length that is not there");
        };
        let mut length = usize::from(byte);
        if length > 251
        {
            length += 4 * le16(self.lengths, self.len + 1)?;
            self.len += 2;
        }
        self.len += 1;
        Ok(length)
    }

    fn literals(&mut self, mode: u32, out: &mut [u8], at: usize, many: usize, end: usize) -> Out<()>
    {
        if at + many > end || self.lit + many > self.literals.len()
        {
            return broken("literals past the end");
        }
        copy_literals(mode, out, at, &self.literals[self.lit..self.lit + many], self.recent as i32)?;
        self.lit += many;
        Ok(())
    }
}

fn leviathan(mode: u32, src: &[u8], out: &mut [u8], pos: usize, count: usize) -> Out<()>
{
    if mode > 5
    {
        return broken("a leviathan chunk of a mode not known");
    }
    if src.len() < 13
    {
        return broken("a leviathan chunk too short");
    }
    let (mut s, start) = match pos
    {
        0 if count >= 8 =>
        {
            out[..8].copy_from_slice(&src[..8]);
            (8, 8)
        }
        _ => (0, pos),
    };
    let (scale, packed_offsets, low) = match src[s] & 0x80
    {
        0 =>
        {
            let (used, offsets) = entropy(&src[s..], count / 3)?;
            s += used;
            (0, offsets, None)
        }
        _ =>
        {
            let scale = i32::from(src[s]) - 127;
            s += 1;
            let (used, offsets) = entropy(&src[s..], count / 3)?;
            s += used;
            let low = match scale
            {
                1 => None,
                _ =>
                {
                    let (used, low) = entropy(&src[s..], count / 3)?;
                    if low.len() != offsets.len()
                    {
                        return broken("scaled offsets without their low bits");
                    }
                    s += used;
                    Some(low)
                }
            };
            (scale, offsets, low)
        }
    };
    let (used, packed_lengths) = entropy(&src[s..], count / 5)?;
    s += used;
    let literals = match mode
    {
        0 | 1 =>
        {
            let (used, literals) = entropy(&src[s..], count)?;
            s += used;
            vec![literals]
        }
        _ =>
        {
            let streams = match mode
            {
                2 => 2,
                3 => 4,
                _ => 16,
            };
            let (used, literals) = arrays(&src[s..], count, streams)?;
            s += used;
            literals
        }
    };
    let commands = match src.get(s)
    {
        None => return broken("a leviathan chunk cut short before its commands"),
        Some(&b) if b & 0x80 == 0 =>
        {
            let (used, commands) = entropy(&src[s..], count)?;
            s += used;
            vec![commands]
        }
        Some(0x83) =>
        {
            let (used, commands) = arrays(&src[s + 1..], count, 8)?;
            s += 1 + used;
            commands
        }
        Some(_) => return broken("leviathan commands of a kind not known"),
    };
    let (offsets, lengths) = unpack(&src[s..], &packed_offsets, low.as_deref(), scale, &packed_lengths)?;
    Walk {
        out,
        chunk: pos,
        d: start,
        end: pos + count,
        last: -8,
    }
    .play(mode, &literals, &commands, &offsets, &lengths)
}

struct Walk<'a>
{
    out: &'a mut [u8],
    chunk: usize,
    d: usize,
    end: usize,
    last: i32,
}

impl Walk<'_>
{
    fn play(&mut self, mode: u32, literals: &[Vec<u8>], commands: &[Vec<u8>], offsets: &[i32], lengths: &[u32]) -> Out<()>
    {
        let mut recent = [-8i32; 8];
        let (mut off, mut front, mut back) = (0usize, 0usize, lengths.len());
        let mut taken = vec![0usize; literals.len()];
        let mut read = vec![0usize; commands.len()];
        let total: usize = commands.iter().map(Vec::len).sum();
        for _ in 0..total
        {
            let stream = match commands.len()
            {
                1 => 0,
                _ => (self.d - self.chunk) & 7,
            };
            let Some(&cmd) = commands[stream].get(read[stream])
            else
            {
                return broken("a leviathan command stream that runs dry");
            };
            read[stream] += 1;
            let litlen = match (cmd >> 3) & 3
            {
                3 =>
                {
                    if front >= back
                    {
                        return broken("a leviathan literal count that is not there");
                    }
                    front += 1;
                    lengths[front - 1] as usize
                }
                n => usize::from(n),
            };
            self.literals(mode, literals, &mut taken, litlen)?;
            let index = usize::from(cmd >> 5);
            if index == 7
            {
                let Some(&o) = offsets.get(off)
                else
                {
                    return broken("a leviathan command wants an offset that is not there");
                };
                off += 1;
                recent[7] = o;
            }
            let offset = recent[index];
            recent.copy_within(0..index, 1);
            recent[0] = offset;
            self.last = offset;
            let length = match cmd & 7
            {
                7 =>
                {
                    if front >= back
                    {
                        return broken("a leviathan match length that is not there");
                    }
                    back -= 1;
                    lengths[back] as usize + 6
                }
                n => usize::from(n) + 2,
            };
            if offset >= 0 || (-offset) as usize > self.d || self.d + length > self.end
            {
                return broken("a leviathan match outside what has been written");
            }
            let from = self.d - (-offset) as usize;
            for i in 0..length
            {
                self.out[self.d + i] = self.out[from + i];
            }
            self.d += length;
        }
        if read.iter().zip(commands).any(|(&at, stream)| at != stream.len())
        {
            return broken("leviathan commands left over");
        }
        if off != offsets.len() || front != back
        {
            return broken("leviathan offsets or lengths left over");
        }
        let rest = self.end - self.d;
        if rest > 0
        {
            self.literals(mode, literals, &mut taken, rest)?;
        }
        if taken.iter().zip(literals).any(|(&at, stream)| at != stream.len())
        {
            return broken("leviathan literals left over");
        }
        Ok(())
    }

    fn literals(&mut self, mode: u32, literals: &[Vec<u8>], taken: &mut [usize], many: usize) -> Out<()>
    {
        if self.d + many > self.end
        {
            return broken("leviathan literals past the end");
        }
        let back = (-self.last) as usize;
        if mode != 1 && mode != 4 && (self.last >= 0 || back > self.d)
        {
            return broken("leviathan delta literals before the start");
        }
        for i in 0..many
        {
            let at = self.d + i;
            let stream = match mode
            {
                0 | 1 => 0,
                2 => match i
                {
                    0 => 1,
                    _ => 0,
                },
                3 => (at - self.chunk) & 3,
                5 => (at - self.chunk) & 15,
                _ => usize::from(self.out[at - 1] >> 4),
            };
            let Some(&byte) = literals[stream].get(taken[stream])
            else
            {
                return broken("a leviathan literal stream that runs dry");
            };
            taken[stream] += 1;
            self.out[at] = match mode
            {
                1 | 4 => byte,
                _ => byte.wrapping_add(self.out[at - back]),
            };
        }
        self.d += many;
        Ok(())
    }
}

fn copy_match(out: &mut [u8], at: usize, offset: isize, length: usize, end: usize) -> Out<usize>
{
    let back = offset.unsigned_abs();
    if offset >= 0 || back > at || at + length > end
    {
        return broken("a match outside what has been written");
    }
    for i in at..at + length
    {
        out[i] = out[i - back];
    }
    Ok(at + length)
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn small_streams_come_out_whole()
    {
        assert_eq!(expand(&[0x8c, 0x06, 0x07, 0xff, 0xff, 0x41], 5).unwrap(), b"AAAAA");
        assert_eq!(expand(&[0xcc, 0x06, 1, 2, 3], 3).unwrap(), [1, 2, 3]);

        let runs = [0x00, b'z', b'a', b'b', 0xad, 0x01];
        let mut stream = vec![0x8c, 0x06, 0x00, 0x00, 0x0a, 0x30, 0x00, 0x2c, 0x00, 0x06];
        stream.extend(runs);
        assert_eq!(expand(&stream, 12).unwrap(), b"abzzzzzzzzzz");
        assert!(expand(&stream, 13).is_err());

        let refused = expand(&[0x8c, 0x0b, 0x00, 0x00, 0x00], 4).unwrap_err();
        assert!(refused.contains("not kraken, mermaid, leviathan or lzb16"));
        assert!(
            can_read(&stream) && can_read(&[0x8c, 0x0a]) && can_read(&[0x8c, 0x0c]) && can_read(&[0x8c, 0x02]) && !can_read(&[0x8c, 0x0b])
        );
    }

    #[test]
    fn an_lzb16_quantum_comes_out_whole()
    {
        let mut body = vec![0xfa];
        body.extend(b"abcdefghij");
        body.push(0x99);
        body.push(0x3f);
        body.push(17);
        body.extend(b"0123456789ABCDEFGHIJKLMNOPQRSTUV");
        body.extend([16, 0]);
        body.extend([0xf0, 0x05, 32, 0]);
        body.extend([0x02, b'y', b'z']);
        let mut want = b"abcdefghij".to_vec();
        for _ in 0..7
        {
            want.push(want[want.len() - 1]);
        }
        want.extend(b"0123456789ABCDEFGHIJKLMNOPQRSTUV");
        for back in [16; 7].into_iter().chain([32; 24]) {
            want.push(want[want.len() - back]);
        }
        want.extend(b"yz");
        let size = (body.len() - 1) as u16;
        let mut stream = vec![0x8c, 0x02];
        stream.extend(size.to_be_bytes());
        stream.extend(&body);
        assert_eq!(expand(&stream, want.len()).unwrap(), want);
        assert!(expand(&stream, want.len() + 1).is_err());
        let mut far = stream.clone();
        far[2 + 2 + 1 + 10] = 0x9f;
        assert!(expand(&far, want.len()).is_ok());
        far[2 + 2 + 1 + 10] = 0xc8;
        assert!(expand(&far, want.len()).is_err());
        assert!(expand(&[0x8c, 0x02, 0x00, 0x02, 0x80, 0x01, 0x00], 5).is_err());
        let mut long = stream.clone();
        long.push(0);
        long[3] += 1;
        assert!(expand(&long, want.len()).is_err());
    }

    #[test]
    #[ignore]
    fn dumped_lzb16_blocks()
    {
        let Ok(dir) = std::env::var("HELLEA_LZB16") else { return };
        let (mut ok, mut why) = (0, std::collections::BTreeMap::<String, usize>::new());
        for entry in std::fs::read_dir(&dir).unwrap().flatten()
        {
            let name = entry.file_name().to_string_lossy().to_string();
            let Some(size) = name.split('.').nth(1).and_then(|size| size.parse::<usize>().ok())
            else
            {
                continue;
            };
            match expand(&std::fs::read(entry.path()).unwrap(), size)
            {
                Ok(_) => ok += 1,
                Err(refused) =>
                {
                    if why.values().sum::<usize>() < 4
                    {
                        eprintln!("{name}: {refused}");
                    }
                    *why.entry(refused).or_default() += 1
                }
            }
        }
        eprintln!("{ok} expand, refused: {why:?}");
        assert!(ok > 0 && why.is_empty());
    }

    #[test]
    fn a_leviathan_chunk_comes_out_whole()
    {
        let mut chunk = b"abcdefgh".to_vec();
        chunk.extend([0x00, 0x00, 0x01, 0x00]);
        chunk.extend([0x00, 0x00, 0x01, 20]);
        chunk.extend([0x00, 0x00, 0x03, b'x', b'y', b'z']);
        chunk.extend([0x00, 0x00, 0x02, 0xf3, 0x07]);
        chunk.extend([0x00, 0x80]);
        let mut stream = vec![0x8c, 0x0c, 0x00, 0x00, (chunk.len() + 2) as u8];
        stream.extend([0x80 | 0x08, 0x00, chunk.len() as u8]);
        stream.extend(&chunk);
        let mut want = b"abcdefghxy".to_vec();
        for _ in 0..5 + 29
        {
            want.push(want[want.len() - 8]);
        }
        want.push(b'z');
        assert_eq!(expand(&stream, want.len()).unwrap(), want);
        assert!(expand(&stream, want.len() + 1).is_err());
        let at = 5 + 1;
        stream[at - 1] = 0x80;
        let made = expand(&stream, want.len()).unwrap();
        assert_eq!(&made[8..10], &[b'x'.wrapping_add(b'a'), b'y'.wrapping_add(b'b')]);
    }

    #[test]
    fn a_mermaid_chunk_comes_out_whole()
    {
        let mut chunk = b"abcdefgh".to_vec();
        chunk.extend([0x00, 0x00, 0x03, b'x', b'y', b'z']);
        chunk.extend([0x00, 0x00, 0x02, 0x2a, 0x02]);
        chunk.extend([0x01, 0x00, 0x08, 0x00]);
        chunk.extend([0x00, 0x10, 0x00]);
        chunk.extend([0x00, 0x00, 0x00]);
        chunk.push(0x00);
        let mut stream = vec![0x8c, 0x0a, 0x00, 0x00, (chunk.len() + 2) as u8];
        stream.extend([0x80 | 0x08, 0x00, chunk.len() as u8]);
        stream.extend(&chunk);
        let size = 8 + 2 + 5 + 29 + 1;
        let mut want = b"abcdefghxy".to_vec();
        for i in 0..5
        {
            want.push(want[10 + i - 8]);
        }
        for i in 0..29
        {
            want.push(want[i]);
        }
        want.push(b'z');
        assert_eq!(expand(&stream, size).unwrap(), want);
        assert!(expand(&stream, size + 1).is_err());
    }

    #[test]
    #[ignore]
    fn dumped_blocks()
    {
        let Ok(dir) = std::env::var("HELLEA_KRAKEN_DUMP") else { return };
        let (mut ok, mut bad) = (0, 0);
        for i in 0..40
        {
            let Ok(packed) = std::fs::read(format!("{dir}/{i}.in"))
            else
            {
                break;
            };
            let theirs = std::fs::read(format!("{dir}/{i}.out")).unwrap();
            match expand(&packed, theirs.len())
            {
                Ok(ours) if ours == theirs => ok += 1,
                Ok(_) =>
                {
                    bad += 1;
                    eprintln!("{i}: different")
                }
                Err(why) =>
                {
                    bad += 1;
                    eprintln!("{i}: {why}")
                }
            }
        }
        eprintln!("{ok} ok, {bad} bad");
    }
}
