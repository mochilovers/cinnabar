use std::hash::Hash;

use crate::FxMap;

const NONE: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct Entry {
    hash: u32,
    next: u32,
    prev: u32,
}

pub struct Chain {
    entries: Vec<Entry>,
    head: u32,
    tail: u32,
    buckets: Vec<u32>,
}

impl Chain {
    pub fn new() -> Self {
        Chain {
            entries: Vec::new(),
            head: NONE,
            tail: NONE,
            buckets: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.head = NONE;
        self.tail = NONE;
        self.buckets.clear();
    }

    #[inline]
    pub fn push(&mut self, hash: u64) -> usize {
        if self.buckets.is_empty() {
            self.buckets.resize(8, NONE);
        }

        let wanted = self.entries.len() + 1;
        if wanted > self.buckets.len() {
            self.rehash(grown(self.buckets.len(), wanted));
        }

        let i = self.entries.len() as u32;
        self.entries.push(Entry {
            hash: hash as u32,
            next: NONE,
            prev: NONE,
        });

        self.place(i);

        i as usize
    }

    #[inline]
    fn bucket(&self, i: u32) -> usize {
        (self.entries[i as usize].hash as usize) & (self.buckets.len() - 1)
    }

    #[inline]
    fn unlink(&mut self, i: u32) {
        let e = self.entries[i as usize];
        let (p, n) = (e.prev, e.next);
        match p {
            NONE => self.head = n,
            _ => self.entries[p as usize].next = n,
        }

        match n {
            NONE => self.tail = p,
            _ => self.entries[n as usize].prev = p,
        }

        self.entries[i as usize].prev = NONE;
        self.entries[i as usize].next = NONE;
    }

    #[inline]
    fn link_before(&mut self, i: u32, at: u32) {
        let p = match at {
            NONE => self.tail,
            _ => self.entries[at as usize].prev,
        };

        self.entries[i as usize].prev = p;
        self.entries[i as usize].next = at;

        match p {
            NONE => self.head = i,
            _ => self.entries[p as usize].next = i,
        }

        match at {
            NONE => self.tail = i,
            _ => self.entries[at as usize].prev = i,
        }
    }

    #[inline]
    fn place(&mut self, i: u32) {
        let b = self.bucket(i);
        let lo = self.buckets[b];
        self.link_before(i, lo);
        self.buckets[b] = i;
    }

    fn rehash(&mut self, count: usize) {
        self.buckets.clear();
        self.buckets.resize(count.next_power_of_two(), NONE);

        let mask = self.buckets.len() - 1;
        let mut at = self.head;
        while at != NONE {
            let e = self.entries[at as usize];
            let after = e.next;
            let b = (e.hash as usize) & mask;
            let lo = self.buckets[b];
            if lo != NONE {
                self.unlink(at);
                self.link_before(at, lo);
            }

            self.buckets[b] = at;
            at = after;
        }
    }

    #[inline]
    pub fn each(&self) -> impl Iterator<Item = usize> + Clone + '_ {
        std::iter::successors(Some(self.head).filter(|&at| at != NONE), |&at| {
            let n = self.entries[at as usize].next;

            (n != NONE).then_some(n)
        })
        .map(|at| at as usize)
    }
}

pub struct Numbered {
    chain: Chain,
    at: Vec<usize>,
    keys: Vec<usize>,
}

const GONE: usize = usize::MAX;

impl Numbered {
    pub fn new(keys: usize) -> Self {
        Numbered {
            chain: Chain::new(),
            at: vec![GONE; keys],
            keys: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        for &key in &self.keys {
            self.at[key] = GONE;
        }

        self.chain.clear();
        self.keys.clear();
    }

    #[inline]
    pub fn entry(&mut self, key: usize, hash: u64) -> (usize, bool) {
        match self.at[key] {
            GONE => {
                let at = self.chain.push(hash);
                self.at[key] = at;
                self.keys.push(key);

                (at, true)
            }
            at => (at, false),
        }
    }

    #[inline]
    pub fn contains(&self, key: usize) -> bool {
        self.at[key] != GONE
    }

    #[inline]
    pub fn key(&self, index: usize) -> usize {
        self.keys[index]
    }

    #[inline]
    pub fn each(&self) -> impl Iterator<Item = usize> + Clone + '_ {
        self.chain.each()
    }
}

impl Default for Chain {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Ordered<K, V> {
    keys: Vec<K>,
    values: Vec<V>,
    find: FxMap<K, usize>,
    chain: Chain,
}

impl<K: Clone + Eq + Hash, V> Ordered<K, V> {
    pub fn new() -> Self {
        Ordered {
            keys: Vec::new(),
            values: Vec::new(),
            find: FxMap::default(),
            chain: Chain::new(),
        }
    }

    pub fn clear(&mut self) {
        self.keys.clear();
        self.values.clear();
        self.find.clear();
        self.chain.clear();
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn get(&self, key: &K) -> Option<&V> {
        self.find.get(key).map(|&i| &self.values[i])
    }

    pub fn contains(&self, key: &K) -> bool {
        self.find.contains_key(key)
    }

    pub fn at(&self, index: usize) -> &V {
        &self.values[index]
    }

    pub fn at_mut(&mut self, index: usize) -> &mut V {
        &mut self.values[index]
    }

    pub fn entry(&mut self, key: K, hash: u64, make: impl FnOnce() -> V) -> (usize, bool) {
        if let Some(&i) = self.find.get(&key) {
            return (i, false);
        }

        let i = self.chain.push(hash);
        self.keys.push(key.clone());
        self.values.push(make());
        self.find.insert(key, i);

        (i, true)
    }

    pub fn order(&self) -> Vec<usize> {
        self.chain.each().collect()
    }

    pub fn each(&self) -> impl Iterator<Item = usize> + Clone + '_ {
        self.chain.each()
    }

    pub fn key(&self, index: usize) -> &K {
        &self.keys[index]
    }
}

fn grown(old: usize, wanted: usize) -> usize {
    let req = wanted.max(8);
    if old >= req {
        old
    } else if old < 512 && old * 8 >= req {
        old * 8
    } else {
        req.next_power_of_two()
    }
}

pub fn width(keys: usize) -> usize {
    let mut buckets = 8;
    for wanted in 1..=keys {
        if wanted > buckets {
            buckets = grown(buckets, wanted).next_power_of_two();
        }
    }

    buckets
}

impl<K: Clone + Eq + Hash, V> Default for Ordered<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walk(hashes: &[u64]) -> Vec<u64> {
        let mut map: Ordered<u64, ()> = Ordered::new();
        for &h in hashes {
            map.entry(h, h, || ());
        }

        map.order().into_iter().map(|i| *map.key(i)).collect()
    }

    #[test]
    fn a_shared_bucket_takes_new_keys_at_its_front() {
        assert_eq!(walk(&[1, 2, 9]), vec![9, 1, 2]);
        assert_eq!(walk(&[3, 1, 2]), vec![3, 1, 2]);
    }

    #[test]
    fn growing_replaces_in_list_order() {
        let keys: Vec<u64> = vec![0, 1, 2, 3, 4, 5, 6, 7, 64];
        let got = walk(&keys);
        assert_eq!(got, vec![64, 0, 1, 2, 3, 4, 5, 6, 7]);

        let got = walk(&[16, 8, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(got, vec![8, 16, 1, 2, 3, 4, 5, 6, 7]);
    }

    #[test]
    fn counts_grow_eightfold_then_by_powers_of_two() {
        let mut map: Ordered<u64, ()> = Ordered::new();
        for h in 0..600u64 {
            map.entry(h, h.wrapping_mul(0x9E3779B97F4A7C15), || ());
            let want = match map.len() {
                0..=8 => 8,
                9..=64 => 64,
                65..=512 => 512,
                _ => 1024,
            };

            assert_eq!(map.chain.buckets.len(), want, "at {}", map.len());
            assert_eq!(width(map.len()), want, "at {}", map.len());
        }

        assert_eq!(map.order().len(), 600);
    }

    #[test]
    fn a_cleared_map_walks_as_a_new_one() {
        let hashes: Vec<u64> = (0..700u64).map(|h| h.wrapping_mul(0x9E3779B97F4A7C15) >> 7).collect();
        let mut map: Ordered<u64, ()> = Ordered::new();
        for &h in &hashes {
            map.entry(h, h, || ());
        }

        map.clear();
        for &h in &hashes[..40] {
            map.entry(h, h, || ());
        }

        let again: Vec<u64> = map.each().map(|i| *map.key(i)).collect();
        assert_eq!(again, walk(&hashes[..40]));
    }
}
