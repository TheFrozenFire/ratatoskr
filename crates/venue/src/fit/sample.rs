//! Kept inputs of one direction.
//!
//! The curve is the pool's own quote at those inputs. A quote between two of
//! them is the straight chord. The ends are the smallest input that pays and
//! the last input that still increases the output. Further inputs are kept
//! where a chord misses the pool by the most. A piece is finished when that
//! miss is at most one percent of the pool's output. At most 100 inputs are
//! kept, and the search spends at most 10_000 quotes.

use alloy_primitives::U256;
use chain::detail::PoolDetail;
use num_bigint::BigInt;
use num_traits::Zero;

const TOLERANCE: u32 = 100;
const SLOP: u32 = 1_000;
const KNOT_CAP: usize = 100;
const PROBE_CAP: u32 = 10_000;
const SEARCH_STEPS: u32 = 40;

struct Rel {
    num: BigInt,
    den: BigInt,
}

struct Hit {
    x: U256,
    y: U256,
    miss: Rel,
}

struct Gap {
    hit: Option<Hit>,
}

struct Probes {
    left: u32,
}

struct Ask<'a> {
    detail: &'a PoolDetail,
    token_in: alloy_primitives::Address,
    token_out: alloy_primitives::Address,
}

struct Ends {
    lo: U256,
    lo_out: U256,
    hi: U256,
    hi_out: U256,
}

pub(super) struct Sampled {
    pub knots: Vec<(BigInt, BigInt)>,
    pub score: i64,
}

pub(super) fn sample_direction(
    detail: &PoolDetail,
    token_in: alloy_primitives::Address,
    token_out: alloy_primitives::Address,
) -> Option<Sampled> {
    let ask = Ask {
        detail,
        token_in,
        token_out,
    };
    let mut probes = Probes { left: PROBE_CAP };
    let (left, left_out) = smallest_paying(&ask, &mut probes)?;
    let (right, right_out) = last_increasing(&ask, left, left_out, &mut probes);
    let mut knots = vec![(left, left_out)];
    let mut gaps = Vec::new();
    if right > left {
        knots.push((right, right_out));
        gaps.push(Gap { hit: None });
    }
    while knots.len() < KNOT_CAP && probes.left > 0 {
        let mut worst: Option<usize> = None;
        for (index, gap) in gaps.iter_mut().enumerate() {
            if gap.hit.is_some() {
                continue;
            }
            gap.hit = worst_between(
                &ask,
                Ends {
                    lo: knots[index].0,
                    lo_out: knots[index].1,
                    hi: knots[index + 1].0,
                    hi_out: knots[index + 1].1,
                },
                &mut probes,
            );
        }
        for (index, gap) in gaps.iter().enumerate() {
            let Some(hit) = gap.hit.as_ref() else {
                continue;
            };
            let replace = match worst {
                None => true,
                Some(best) => worse(&hit.miss, &gaps[best].hit.as_ref().unwrap().miss),
            };
            if replace {
                worst = Some(index);
            }
        }
        let Some(index) = worst else {
            break;
        };
        let hit = gaps[index].hit.as_ref().unwrap();
        if within(&hit.miss, TOLERANCE) {
            break;
        }
        let x = hit.x;
        let y = hit.y;
        knots.insert(index + 1, (x, y));
        gaps[index].hit = None;
        gaps.insert(index + 1, Gap { hit: None });
    }
    level(&ask, &mut knots, &mut gaps, &mut probes);
    let mut worst = Rel {
        num: BigInt::from(0),
        den: BigInt::from(1),
    };
    for gap in &gaps {
        if let Some(hit) = gap.hit.as_ref() {
            if worse(&hit.miss, &worst) {
                worst = Rel {
                    num: hit.miss.num.clone(),
                    den: hit.miss.den.clone(),
                };
            }
        }
    }
    let knots = knots
        .into_iter()
        .map(|(input, output)| (u256_bigint(input), u256_bigint(output)))
        .collect();
    Some(Sampled {
        knots,
        score: bps(&worst),
    })
}

fn smallest_paying(ask: &Ask<'_>, probes: &mut Probes) -> Option<(U256, U256)> {
    let mut lo = U256::ZERO;
    let mut hi = U256::from(1u8);
    loop {
        let out = quote(ask, hi, probes)?;
        if !out.is_zero() {
            break;
        }
        if hi == U256::MAX {
            return None;
        }
        lo = hi;
        hi = if hi > U256::MAX / U256::from(2u8) {
            U256::MAX
        } else {
            hi * U256::from(2u8)
        };
    }
    let mut left = lo;
    let mut right = hi;
    while left + U256::from(1u8) < right && probes.left > 0 {
        let mid = left + (right - left) / U256::from(2u8);
        match quote(ask, mid, probes) {
            Some(out) if !out.is_zero() => right = mid,
            _ => left = mid,
        }
    }
    let out = quote(ask, right, probes)?;
    (!out.is_zero()).then_some((right, out))
}

fn last_increasing(
    ask: &Ask<'_>,
    start: U256,
    start_out: U256,
    probes: &mut Probes,
) -> (U256, U256) {
    let mut prev = start;
    let mut prev_out = start_out;
    loop {
        if prev == U256::MAX || probes.left == 0 {
            return (prev, prev_out);
        }
        let next = if prev > U256::MAX / U256::from(2u8) {
            U256::MAX
        } else {
            prev * U256::from(2u8)
        };
        let Some(out) = quote(ask, next, probes) else {
            return (prev, prev_out);
        };
        if out <= prev_out {
            return last_above(ask, prev, prev_out, next, probes);
        }
        prev = next;
        prev_out = out;
        if next == U256::MAX {
            return (prev, prev_out);
        }
    }
}

fn last_above(
    ask: &Ask<'_>,
    mut left: U256,
    left_out: U256,
    mut right: U256,
    probes: &mut Probes,
) -> (U256, U256) {
    let mut best = (left, left_out);
    while left + U256::from(1u8) < right && probes.left > 0 {
        let mid = left + (right - left) / U256::from(2u8);
        match quote(ask, mid, probes) {
            Some(out) if out > left_out => {
                best = (mid, out);
                left = mid;
            }
            _ => right = mid,
        }
    }
    best
}

fn level(ask: &Ask<'_>, knots: &mut [(U256, U256)], gaps: &mut [Gap], probes: &mut Probes) {
    for _ in 0..4 {
        if probes.left < 64 || gaps.is_empty() {
            break;
        }
        fill_gaps(ask, knots, gaps, probes);
        let Some(worst) = worst_gap(gaps) else {
            break;
        };
        let Some(neighbor) = calmer_neighbor(gaps, worst) else {
            break;
        };
        let Some(worst_hit) = gaps[worst].hit.as_ref() else {
            break;
        };
        let Some(neighbor_hit) = gaps[neighbor].hit.as_ref() else {
            break;
        };
        if within_slop(&worst_hit.miss, &neighbor_hit.miss) {
            break;
        }
        let boundary = worst.max(neighbor);
        if !move_boundary(ask, knots, gaps, boundary, probes) {
            break;
        }
    }
}

fn fill_gaps(ask: &Ask<'_>, knots: &[(U256, U256)], gaps: &mut [Gap], probes: &mut Probes) {
    for (index, gap) in gaps.iter_mut().enumerate() {
        if gap.hit.is_some() || probes.left == 0 {
            continue;
        }
        gap.hit = worst_between(
            ask,
            Ends {
                lo: knots[index].0,
                lo_out: knots[index].1,
                hi: knots[index + 1].0,
                hi_out: knots[index + 1].1,
            },
            probes,
        );
    }
}

fn worst_gap(gaps: &[Gap]) -> Option<usize> {
    let mut worst: Option<usize> = None;
    for (index, gap) in gaps.iter().enumerate() {
        let Some(hit) = gap.hit.as_ref() else {
            continue;
        };
        let replace = match worst {
            None => true,
            Some(best) => worse(&hit.miss, &gaps[best].hit.as_ref().unwrap().miss),
        };
        if replace {
            worst = Some(index);
        }
    }
    worst
}

fn calmer_neighbor(gaps: &[Gap], index: usize) -> Option<usize> {
    let hit = gaps[index].hit.as_ref()?;
    let mut best: Option<usize> = None;
    for neighbor in [index.checked_sub(1), Some(index + 1)] {
        let Some(neighbor) = neighbor else {
            continue;
        };
        let Some(other) = gaps.get(neighbor).and_then(|gap| gap.hit.as_ref()) else {
            continue;
        };
        if !worse(&hit.miss, &other.miss) {
            continue;
        }
        let replace = match best {
            None => true,
            Some(best) => worse(&gaps[best].hit.as_ref().unwrap().miss, &other.miss),
        };
        if replace {
            best = Some(neighbor);
        }
    }
    best
}

fn move_boundary(
    ask: &Ask<'_>,
    knots: &mut [(U256, U256)],
    gaps: &mut [Gap],
    boundary: usize,
    probes: &mut Probes,
) -> bool {
    let left = boundary - 1;
    let right = boundary;
    let mut lo = knots[left].0 + U256::from(1u8);
    let mut hi = knots[right + 1].0 - U256::from(1u8);
    if lo > hi {
        return false;
    }
    if gaps[left].hit.is_none() || gaps[right].hit.is_none() {
        return false;
    }
    let mut moved = false;
    for _ in 0..6 {
        if probes.left < 8 || lo > hi {
            break;
        }
        let mid = lo + (hi - lo) / U256::from(2u8);
        let Some(y) = quote(ask, mid, probes) else {
            break;
        };
        let left_hit = worst_between(
            ask,
            Ends {
                lo: knots[left].0,
                lo_out: knots[left].1,
                hi: mid,
                hi_out: y,
            },
            probes,
        );
        let right_hit = worst_between(
            ask,
            Ends {
                lo: mid,
                lo_out: y,
                hi: knots[right + 1].0,
                hi_out: knots[right + 1].1,
            },
            probes,
        );
        let (Some(left_hit), Some(right_hit)) = (left_hit, right_hit) else {
            break;
        };
        let old_left = gaps[left].hit.as_ref().unwrap();
        let old_right = gaps[right].hit.as_ref().unwrap();
        let old_max = if worse(&old_left.miss, &old_right.miss) {
            &old_left.miss
        } else {
            &old_right.miss
        };
        let new_max = if worse(&left_hit.miss, &right_hit.miss) {
            &left_hit.miss
        } else {
            &right_hit.miss
        };
        if worse(new_max, old_max) {
            if worse(&left_hit.miss, &right_hit.miss) {
                hi = mid.saturating_sub(U256::from(1u8));
            } else {
                lo = mid.saturating_add(U256::from(1u8));
            }
            continue;
        }
        knots[boundary] = (mid, y);
        gaps[left].hit = Some(left_hit);
        gaps[right].hit = Some(right_hit);
        moved = true;
        if within_slop(
            &gaps[left].hit.as_ref().unwrap().miss,
            &gaps[right].hit.as_ref().unwrap().miss,
        ) {
            break;
        }
        if worse(
            &gaps[left].hit.as_ref().unwrap().miss,
            &gaps[right].hit.as_ref().unwrap().miss,
        ) {
            hi = mid.saturating_sub(U256::from(1u8));
        } else {
            lo = mid.saturating_add(U256::from(1u8));
        }
    }
    moved
}

fn worst_between(ask: &Ask<'_>, ends: Ends, probes: &mut Probes) -> Option<Hit> {
    if ends.hi <= ends.lo + U256::from(1u8) || probes.left == 0 {
        return None;
    }
    let mut lo = ends.lo;
    let mut hi = ends.hi;
    let mut best: Option<Hit> = None;
    for _ in 0..SEARCH_STEPS {
        if hi <= lo + U256::from(1u8) || probes.left == 0 {
            break;
        }
        let span = hi - lo;
        let third = span / U256::from(3u8);
        if third.is_zero() {
            let mut x = lo + U256::from(1u8);
            while x < hi && probes.left > 0 {
                best = prefer(best, probe(ask, &ends, x, probes));
                x += U256::from(1u8);
            }
            break;
        }
        let m1 = lo + third;
        let m2 = hi - third;
        let left = probe(ask, &ends, m1, probes);
        let right = probe(ask, &ends, m2, probes);
        let agree = match (left.as_ref(), right.as_ref()) {
            (Some(left), Some(right)) => within_slop(&left.miss, &right.miss),
            _ => false,
        };
        let go_left = match (left.as_ref(), right.as_ref()) {
            (Some(left), Some(right)) => worse(&left.miss, &right.miss),
            (Some(_), None) => true,
            _ => false,
        };
        if go_left {
            hi = m2;
        } else {
            lo = m1;
        }
        best = prefer(best, left);
        best = prefer(best, right);
        if agree && span <= U256::from(4u8) {
            break;
        }
    }
    best
}

fn prefer(best: Option<Hit>, next: Option<Hit>) -> Option<Hit> {
    match (best, next) {
        (None, next) => next,
        (best, None) => best,
        (Some(best), Some(next)) => {
            if worse(&next.miss, &best.miss) {
                Some(next)
            } else {
                Some(best)
            }
        }
    }
}

fn probe(ask: &Ask<'_>, ends: &Ends, x: U256, probes: &mut Probes) -> Option<Hit> {
    if x <= ends.lo || x >= ends.hi {
        return None;
    }
    let y = quote(ask, x, probes)?;
    let chord = chord_at(ends.lo, ends.lo_out, ends.hi, ends.hi_out, x);
    Some(Hit {
        x,
        y,
        miss: rel(&chord, &y),
    })
}

fn chord_at(a: U256, qa: U256, b: U256, qb: U256, x: U256) -> U256 {
    let span = u256_bigint(b - a);
    if span.is_zero() {
        return qa;
    }
    let dx = u256_bigint(x - a);
    let start = u256_bigint(qa);
    let end = u256_bigint(qb);
    let value = &start + (end - &start) * dx / span;
    bigint_u256(&value).unwrap_or(qa)
}

fn rel(chord: &U256, quote: &U256) -> Rel {
    let diff = if chord >= quote {
        chord - quote
    } else {
        quote - chord
    };
    if quote.is_zero() {
        Rel {
            num: u256_bigint(diff),
            den: BigInt::from(0),
        }
    } else {
        Rel {
            num: u256_bigint(diff),
            den: u256_bigint(*quote),
        }
    }
}

fn worse(left: &Rel, right: &Rel) -> bool {
    match (left.den.is_zero(), right.den.is_zero()) {
        (true, false) => !left.num.is_zero(),
        (false, true) => false,
        (true, true) => left.num > right.num,
        (false, false) => &left.num * &right.den > &right.num * &left.den,
    }
}

fn within(miss: &Rel, denom: u32) -> bool {
    !miss.den.is_zero() && &miss.num * denom <= miss.den
}

fn within_slop(left: &Rel, right: &Rel) -> bool {
    if left.den.is_zero() || right.den.is_zero() {
        return false;
    }
    let one = &left.num * &right.den;
    let two = &right.num * &left.den;
    let diff = if one >= two { one - two } else { two - one };
    &diff * SLOP <= &left.den * &right.den
}

fn bps(miss: &Rel) -> i64 {
    if miss.den.is_zero() {
        return i64::MAX;
    }
    let v = &miss.num * 10_000 / &miss.den;
    i64::try_from(&v).unwrap_or(i64::MAX)
}

fn quote(ask: &Ask<'_>, amount: U256, probes: &mut Probes) -> Option<U256> {
    if probes.left == 0 {
        return None;
    }
    probes.left -= 1;
    ask.detail
        .quote(ask.token_in, ask.token_out, amount)
        .ok()
        .map(|quote| quote.amount_out)
}

fn bigint_u256(value: &BigInt) -> Option<U256> {
    if value.sign() == num_bigint::Sign::Minus {
        return None;
    }
    let digits: Vec<u8> = value.to_bytes_le().1;
    if digits.len() > 32 {
        return None;
    }
    let mut bytes = [0u8; 32];
    bytes[..digits.len()].copy_from_slice(&digits);
    Some(U256::from_le_bytes(bytes))
}

fn u256_bigint(value: U256) -> BigInt {
    match u128::try_from(value) {
        Ok(small) => BigInt::from(small),
        Err(_) => BigInt::from_bytes_le(num_bigint::Sign::Plus, &value.to_le_bytes::<32>()),
    }
}
