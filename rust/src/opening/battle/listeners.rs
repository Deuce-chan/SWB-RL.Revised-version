//! Preselect only static board triggers. Dynamic requirements, silence and
//! effect order still belong to the authoritative queue.
use super::*;
use crate::rulebook::board_trigger::Event;
fn portable(bits: &[u32; 8], event: u32) -> u32 {
    bits.iter()
        .enumerate()
        .fold(0, |mask, (i, x)| mask | (u32::from(x & event != 0) << i))
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn packed(bits: &[u32; 8], event: u32) -> u32 {
    use std::arch::x86_64::*;
    // Exactly one unaligned 32-byte read from the local zero-padded array.
    let v = unsafe { _mm256_loadu_si256(bits.as_ptr().cast()) };
    let matches = _mm256_cmpeq_epi32(
        _mm256_and_si256(v, _mm256_set1_epi32(event as i32)),
        _mm256_set1_epi32(event as i32),
    );
    _mm256_movemask_ps(_mm256_castsi256_ps(matches)) as u32
}
fn select(bits: &[u32; 8], event: u32) -> u32 {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        return unsafe { packed(bits, event) };
    }
    portable(bits, event)
}
impl Battle<'_> {
    pub(super) fn listener_indices(
        &self,
        i: usize,
        event: Event,
    ) -> impl Iterator<Item = usize> + use<> {
        let board = &self.boards[i];
        let mut flags = [0; 8];
        for (j, u) in board.iter().enumerate() {
            if !matches!(event, Event::Heal) || (!u.destroyed && (u.amulet || u.health > 0)) {
                flags[j] = u.listener_flags;
            }
        }
        let mut hits = if board.is_empty() {
            0
        } else {
            select(&flags, event.flag())
        };
        std::iter::from_fn(move || {
            if hits == 0 {
                return None;
            }
            let j = hits.trailing_zeros() as usize;
            hits &= hits - 1;
            Some(j)
        })
    }

    pub(super) fn board_event(&mut self, i: usize, event: Event) {
        for j in self.listener_indices(i, event) {
            let u = &self.boards[i][j];
            self.queue(i, u.card_id, u.entity_id, event.name());
        }
    }
}
#[test]
fn exact_trigger_positions() {
    for event in Event::ALL {
        for mask in 0..=255 {
            let flags = std::array::from_fn(|i| {
                if mask & (1 << i) != 0 {
                    u32::MAX
                } else {
                    !event.flag()
                }
            });
            assert_eq!(select(&flags, event.flag()), mask);
            assert_eq!(portable(&flags, event.flag()), mask);
        }
    }
}
