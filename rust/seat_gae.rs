//! Self-play GAE for V1. Inputs are contiguous, time-major, with one seat per game.
use std::slice;

#[derive(Clone, Copy, Default)]
struct Seat {
    seen: bool,
    next: f32,
    trace: f32,
}

fn compute(
    input: (&[u8], &[u8], &[f32]),
    winners: &[u8],
    gamma: f32,
    decay: f32,
    output: (&mut [f32], &mut [f32]),
) -> Option<()> {
    let (live, seats, values) = input;
    let (advantages, returns) = output;
    let mut states = vec![[Seat::default(); 2]; winners.len()];
    let mut out = advantages.len();
    for i in (0..live.len()).rev() {
        if live[i] == 0 {
            continue;
        }
        let lane = i % winners.len();
        let seat = seats[i];
        let state = states[lane].get_mut(usize::from(seat))?;
        let reward = if state.seen {
            0.0
        } else if winners[lane] == seat {
            1.0
        } else {
            -1.0
        };
        // NumPy promotes i64 rewards plus the f32 product to f64, and rounds
        // the trace once per decision on assignment into the f32 state.
        let delta = reward + f64::from(gamma * state.next) - f64::from(values[i]);
        let trace = (delta + f64::from(decay * state.trace)) as f32;
        *state = Seat {
            seen: true,
            next: values[i],
            trace,
        };
        out = out.checked_sub(1)?;
        advantages[out] = trace;
        returns[out] = trace + values[i];
    }
    (out == 0).then_some(())
}

/// Compute advantages and returns, packed in forward order without idle lanes.
///
/// # Safety
/// The caller owns all buffers until return. Inputs have rows*games elements,
/// except winners (games). The two disjoint writable outputs have count elements.
/// All pointers must be aligned and valid and outputs must not alias inputs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn swb_gae_v1(
    rows: usize,
    games: usize,
    count: usize,
    gamma: f32,
    decay: f32,
    live: *const u8,
    seats: *const u8,
    values: *const f32,
    winners: *const u8,
    advantages: *mut f32,
    returns: *mut f32,
) -> i32 {
    let Some(len) = rows.checked_mul(games) else {
        return 1;
    };
    if games == 0
        || games > 4096
        || count > len
        || len > isize::MAX as usize / 4
        || live.is_null()
        || seats.is_null()
        || values.is_null()
        || winners.is_null()
        || advantages.is_null()
        || returns.is_null()
        || !gamma.is_finite()
        || !decay.is_finite()
    {
        return 1;
    }
    // SAFETY: Python checks shape, type, alignment and contiguity and allocates
    // separate outputs before calling. No reference outlives the call.
    unsafe {
        let input = (
            slice::from_raw_parts(live, len),
            slice::from_raw_parts(seats, len),
            slice::from_raw_parts(values, len),
        );
        let output = (
            slice::from_raw_parts_mut(advantages, count),
            slice::from_raw_parts_mut(returns, count),
        );
        let winners = slice::from_raw_parts(winners, games);
        if winners.iter().any(|&w| w > 1) || compute(input, winners, gamma, decay, output).is_none()
        {
            2
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_seat_and_idle() {
        let mut adv = [0.; 5];
        let mut ret = [0.; 5];
        compute(
            (
                &[1, 1, 1, 1, 1, 0],
                &[0, 1, 0, 0, 1, 255],
                &[0., 0., 0., 0., 0., f32::NAN],
            ),
            &[0, 1],
            0.5,
            0.5,
            (&mut adv, &mut ret),
        )
        .unwrap();
        assert_eq!(adv, [0.5, 1., 1., -1., -1.]);
        assert_eq!(adv, ret);
    }
    #[test]
    fn invalid_seat_or_count() {
        assert!(compute((&[1], &[2], &[0.]), &[0], 1., 1., (&mut [0.], &mut [0.])).is_none());
        assert!(compute((&[1], &[0], &[0.]), &[0], 1., 1., (&mut [], &mut [])).is_none());
    }
}
