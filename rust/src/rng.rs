//! CPython-compatible deterministic random stream for seeded matches.
const N: usize = 624;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Random {
    state: [u32; N],
    index: usize,
}
impl Random {
    pub(crate) fn audit_index(&self) -> usize { self.index }
    pub fn new(seed: u64) -> Self {
        let mut state = [0u32; N];
        state[0] = 19650218;
        for i in 1..N {
            let prev = state[i - 1];
            state[i] = (prev ^ (prev >> 30))
                .wrapping_mul(1812433253)
                .wrapping_add(i as u32);
        }
        // Integer seeds are arrays of little-endian words, including one word for zero.
        let words = [seed as u32, (seed >> 32) as u32];
        let length = if words[1] == 0 { 1 } else { 2 };
        let mut i = 1;
        for step in 0..(2 * N - 1) {
            let prev = state[i - 1];
            let mixed = prev ^ (prev >> 30);
            state[i] = if step < N {
                let j = step % length;
                (state[i] ^ mixed.wrapping_mul(1664525))
                    .wrapping_add(words[j])
                    .wrapping_add(j as u32)
            } else {
                (state[i] ^ mixed.wrapping_mul(1566083941)).wrapping_sub(i as u32)
            };
            i += 1;
            if i == N {
                state[0] = state[N - 1];
                i = 1;
            }
        }
        state[0] = 1 << 31;
        Self { state, index: N }
    }
    fn word(&mut self) -> u32 {
        if self.index == N {
            for i in 0..N {
                let pair = (self.state[i] & 0x80000000) | (self.state[(i + 1) % N] & 0x7fffffff);
                self.state[i] = self.state[(i + 397) % N]
                    ^ (pair >> 1)
                    ^ if pair & 1 != 0 { 0x9908b0df } else { 0 };
            }
            self.index = 0;
        }
        let mut y = self.state[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c5680;
        y ^= (y << 15) & 0xefc60000;
        y ^ (y >> 18)
    }
    pub fn random(&mut self) -> f64 {
        let a = u64::from(self.word() >> 5);
        let b = u64::from(self.word() >> 6);
        ((a << 26) | b) as f64 / 9007199254740992.0
    }
    pub fn randbelow(&mut self, n: usize) -> usize {
        assert!(n > 0, "empty range");
        let bits = usize::BITS - n.leading_zeros();
        loop {
            let x = if bits <= 32 {
                u64::from(self.word() >> (32 - bits))
            } else {
                u64::from(self.word()) | (u64::from(self.word() >> (64 - bits)) << 32)
            };
            if x < n as u64 {
                return x as usize;
            }
        }
    }
    pub fn choice<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        (!items.is_empty()).then(|| &items[self.randbelow(items.len())])
    }
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.randbelow(i + 1))
        }
    }
    /// CPython switches between a shrinking pool and rejection sampling.
    /// The selection algorithm determines subsequent RNG consumption.
    pub fn sample<T: Clone>(&mut self, items: &[T], k: usize) -> Vec<T> {
        assert!(k <= items.len(), "sample larger than population");
        let mut threshold = 21;
        if k > 5 {
            let mut size = 1;
            while size < 3 * k {
                size *= 4;
            }
            threshold += size;
        }
        if items.len() <= threshold {
            let mut pool = items.to_vec();
            (0..k)
                .map(|_| pool.swap_remove(self.randbelow(pool.len())))
                .collect()
        } else {
            let mut seen = std::collections::BTreeSet::new();
            (0..k)
                .map(|_| {
                    loop {
                        let i = self.randbelow(items.len());
                        if seen.insert(i) {
                            break items[i].clone();
                        }
                    }
                })
                .collect()
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn python312_sequences() {
        for (seed, order, float, choice, wide, last) in [
            (
                0,
                [7, 8, 1, 5, 3, 4, 2, 0, 9, 6],
                0.3580493746949883,
                5,
                307110291574,
                7,
            ),
            (
                42,
                [7, 3, 2, 8, 5, 6, 9, 4, 0, 1],
                0.5904925124490397,
                7,
                201991441006,
                24,
            ),
            (
                1 << 32,
                [8, 9, 3, 2, 4, 7, 0, 6, 5, 1],
                0.013998308316504615,
                9,
                953297164300,
                1,
            ),
            (
                u64::MAX,
                [2, 6, 7, 9, 8, 1, 4, 5, 3, 0],
                0.7371253534596319,
                3,
                1062273470235,
                17,
            ),
        ] {
            let mut r = Random::new(seed);
            let mut cards = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
            r.shuffle(&mut cards);
            assert_eq!(cards, order);
            assert_eq!(r.random(), float);
            assert_eq!(r.choice(&cards), Some(&choice));
            assert_eq!(r.randbelow(1 << 40), wide);
            for _ in 0..999 {
                r.randbelow(40);
            }
            assert_eq!(r.randbelow(40), last);
        }
    }
    #[test]
    fn python_sample() {
        let mut r = Random::new(42);
        let items: Vec<_> = (0..100).collect();
        assert_eq!(r.sample(&items[..10], 6), [1, 0, 4, 9, 6, 5]);
        assert_eq!(r.sample(&items, 4), [94, 13, 86, 69]);
        assert_eq!(r.choice::<i32>(&[]), None);
    }
}
