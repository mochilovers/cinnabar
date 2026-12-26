pub struct High<'a> {
    data: &'a [u8],
    pub at: usize,
}

impl<'a> High<'a> {
    pub fn new(data: &'a [u8]) -> High<'a> {
        High { data, at: 0 }
    }

    pub fn peek(&self) -> u32 {
        let (byte, shift) = (self.at / 8, self.at % 8);
        let mut v = 0u64;
        for i in 0..5 {
            v = v << 8 | u64::from(*self.data.get(byte + i).unwrap_or(&0));
        }

        ((v >> (8 - shift)) & 0xffff_ffff) as u32
    }

    pub fn read(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }

        let v = self.peek() >> (32 - n);
        self.at += n as usize;

        v
    }

    pub fn bit(&mut self) -> u32 {
        self.read(1)
    }

    pub fn skip(&mut self, n: u32) {
        self.at += n as usize;
    }

    pub fn used(&self) -> usize {
        self.at.div_ceil(8)
    }

    pub fn left(&self) -> usize {
        (self.data.len() * 8).saturating_sub(self.at)
    }
}

pub struct Low<'a> {
    data: &'a [u8],
    back: bool,
    next: usize,
    buf: u64,
    have: u32,
    taken: usize,
}

impl<'a> Low<'a> {
    pub fn forward(data: &'a [u8]) -> Low<'a> {
        Low {
            data,
            back: false,
            next: 0,
            buf: 0,
            have: 0,
            taken: 0,
        }
    }

    pub fn backward(data: &'a [u8]) -> Low<'a> {
        Low {
            back: true,
            ..Low::forward(data)
        }
    }

    pub fn fill(&mut self) {
        while self.have <= 56 {
            let byte = match (self.back, self.next < self.data.len()) {
                (_, false) => 0,
                (false, true) => self.data[self.next],
                (true, true) => self.data[self.data.len() - 1 - self.next],
            };

            self.buf |= u64::from(byte) << self.have;
            self.have += 8;
            self.next += 1;
        }
    }

    pub fn peek(&mut self, n: u32) -> u32 {
        if self.have < n {
            self.fill();
        }

        (self.buf & ((1u64 << n) - 1)) as u32
    }

    pub fn skip(&mut self, n: u32) {
        self.buf >>= n;
        self.have -= n;
        self.taken += n as usize;
    }

    pub fn take(&mut self, n: u32) -> u32 {
        let v = self.peek(n);
        self.skip(n);

        v
    }

    pub fn used(&self) -> usize {
        self.taken.div_ceil(8)
    }
}
