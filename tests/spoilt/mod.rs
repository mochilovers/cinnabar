#![allow(dead_code)]

use std::time::{Duration, Instant};

use cinnabar::{Game, check};

pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;

        (self.0 % n.max(1) as u64) as usize
    }
}

fn spoilt(seed: &str, pieces: &[&str], random: &mut Random) -> String {
    let mut text: Vec<char> = seed.chars().collect();
    for _ in 0..1 + random.next(4) {
        let at = random.next(text.len() + 1);
        match random.next(3) {
            0 => {
                let piece: Vec<char> = pieces[random.next(pieces.len())].chars().collect();
                text.splice(at..at, piece);
            }
            1 => {
                let end = (at + 1 + random.next(8)).min(text.len());
                text.drain(at.min(end)..end);
            }
            _ => {
                let from = random.next(text.len() + 1);
                let end = (from + random.next(12)).min(text.len());
                let copy: Vec<char> = text[from..end].to_vec();
                text.splice(at..at, copy);
            }
        }
    }

    text.into_iter().collect()
}

pub fn never_panics(rounds: usize, seeds: &[String], pieces: &[&str], mut random: Random, game: impl Fn(&mut Random) -> Game) {
    let mut slowest = Duration::ZERO;
    for _ in 0..rounds {
        let seed = &seeds[random.next(seeds.len())];
        let source = spoilt(seed, pieces, &mut random);
        let game = game(&mut random);
        let started = Instant::now();
        let found = check(&source, "t.gsc", game);
        slowest = slowest.max(started.elapsed());
        assert!(found.len() <= 1);

        if let Some(m) = found.first() {
            assert!(
                m.line >= 1 && m.col >= 1 && !m.said.is_empty() && m.said != "internal compiler error",
                "{source:?} -> {m:?}"
            );
        }
    }

    assert!(slowest < Duration::from_secs(10), "a check took {slowest:?}");
}
