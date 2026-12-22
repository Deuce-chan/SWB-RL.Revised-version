//! Action IDs are fixed, including gaps between the choice and evolution ranges.
use super::rl::ACTION_SIZE;
#[derive(Default, Clone, Copy)]
pub(super) struct Slots(u128);
impl Slots {
    pub(super) fn insert(&mut self, id: usize) -> bool {
        assert!(id < ACTION_SIZE);
        let bit = 1u128 << id;
        let fresh = self.0 & bit == 0;
        self.0 |= bit;
        fresh
    }
    pub(super) fn has(self, id: usize) -> bool {
        id < ACTION_SIZE && self.0 & (1u128 << id) != 0
    }
    pub(super) fn len(self) -> usize {
        self.0.count_ones() as usize
    }
    pub(super) fn nth(mut self, n: usize) -> usize {
        for _ in 0..n {
            self.0 &= self.0 - 1;
        }
        self.0.trailing_zeros() as usize
    }
    pub(super) fn bytes(self) -> [u8; ACTION_SIZE] {
        #[cfg(target_arch = "x86_64")]
        if is_x86_feature_detected!("avx2") {
            return unsafe { expand(self.0) };
        }
        std::array::from_fn(|i| u8::from(self.has(i)))
    }
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn expand(mut v: u128) -> [u8; ACTION_SIZE] {
    use std::arch::x86_64::*;
    const _: () = assert!(ACTION_SIZE == 112);
    let mut out = [0u8; 128];
    let indices = _mm256_set_epi64x(
        0x0303030303030303,
        0x0202020202020202,
        0x0101010101010101,
        0,
    );
    let bits = _mm256_set1_epi64x(0x8040201008040201u64 as i64);
    for block in out.as_chunks_mut::<32>().0 {
        let bytes = _mm256_shuffle_epi8(_mm256_set1_epi32(v as i32), indices);
        let clear = _mm256_cmpeq_epi8(_mm256_and_si256(bytes, bits), _mm256_setzero_si256());
        let flags = _mm256_andnot_si256(clear, _mm256_set1_epi8(1));
        // The final 16 padding bytes are never exposed to the policy.
        unsafe {
            _mm256_storeu_si256(block.as_mut_ptr().cast(), flags);
        }
        v >>= 32;
    }
    out[..ACTION_SIZE].try_into().unwrap()
}
#[test]
fn stable_slot_order_and_expansion() {
    for k in 0..ACTION_SIZE {
        let mut set = Slots::default();
        let expected = std::array::from_fn(|i| u8::from(i == k || (i + k) % 11 == 0));
        let mut order = vec![];
        for (i, &on) in expected.iter().enumerate() {
            if on != 0 {
                assert!(set.insert(i));
                assert!(!set.insert(i));
                order.push(i);
            }
        }
        assert_eq!(set.bytes(), expected);
        assert_eq!(set.len(), order.len());
        for (i, id) in order.into_iter().enumerate() {
            assert_eq!(set.nth(i), id);
        }
    }
}
