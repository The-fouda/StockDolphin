//! Exact endgame play with every hand known and nothing left to draw: alpha-beta over
//! two sides (2 players, or 2v2 with partners maximising together).
//!
//! A value is one integer from the mover's side: +-WIN for the round, plus the point margin.
//! This orders results exactly like `Outcome::util`.
use crate::{rules::*, search::Outcome};

const WIN: i32 = 10_000;
const INF: i32 = 30_000;
const LOWER: u64 = 1;
const UPPER: u64 = 2;

pub struct Solver {
    r: Rules,
    base: [i32; 2],
    /// [key, value | bound | best move]. Keys are 64-bit hashes; a false match is as unlikely as in chess engines.
    table: Vec<[u64; 2]>,
    pub nodes: u64,
    budget: u64,
}

/// Value of a finished round by margin alone (no side at the score limit).
fn by_margin(d: i32) -> i32 { WIN * d.signum() + d }
/// Largest margin whose value is at most `v`.
fn margin_floor(v: i32) -> i32 {
    if v >= WIN { v - WIN } else if v >= 0 { 0 } else if v >= -WIN { -1 } else { v + WIN }
}
/// Smallest margin whose value is at least `v`.
fn margin_ceil(v: i32) -> i32 { -margin_floor(-v) }

fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 32)).wrapping_mul(0xD6E8FEB86659FD93);
    z = (z ^ (z >> 32)).wrapping_mul(0xD6E8FEB86659FD93);
    z ^ (z >> 32)
}

/// Round result for the side of seat 0 from a value.
pub fn outcome(v: i32) -> Outcome {
    let (net, limit_team) = if v > WIN / 2 { (v - WIN, Some(0)) } else if v < -WIN / 2 { (v + WIN, Some(1)) } else { (v, None) };
    Outcome { gain: [net.max(0), (-net).max(0), 0, 0], limit_team }
}

impl Solver {
    /// Needs two sides that alternate turns.
    pub fn supports(r: &Rules) -> bool {
        r.seats == 2 || (r.seats == 4 && r.teams == [0, 1, 0, 1])
    }
    /// The table holds 2^bits entries of 16 bytes.
    pub fn new(r: Rules, base: [i32; 4], bits: u32) -> Self {
        assert!(Self::supports(&r));
        Solver { r, base: [base[0], base[1]], table: vec![[0; 2]; 1 << bits], nodes: 0, budget: 0 }
    }

    /// Value for the side of seat 0, or None if it takes more than `budget` positions.
    /// `gain`: points already scored this round, per team.
    pub fn solve(&mut self, b: &Board, hands: [u32; 4], seat: usize, gain: [i32; 4], budget: u64) -> Option<i32> {
        self.nodes = 0;
        self.budget = budget;
        let v = self.search(b, hands, seat, [gain[0], gain[1]], self.r.muggins, -INF, INF);
        (self.nodes <= budget).then_some(if seat & 1 == 0 { v } else { -v })
    }

    /// Exact value of every move of `seat` 0, best first.
    pub fn moves(&mut self, b: &Board, hands: [u32; 4], budget: u64) -> Option<Vec<(u8, i32)>> {
        let (m, n) = b.moves(hands[0], self.r.muggins);
        self.nodes = 0;
        self.budget = budget;
        let mut out: Vec<_> = m[..n].iter().map(|&c| (c, self.play(b, hands, 0, [0; 2], self.r.muggins, c, -INF, INF))).collect();
        out.sort_by_key(|x| -x.1);
        (self.nodes <= budget).then_some(out)
    }

    /// Value of the finished round for `side`.
    fn finish(&self, h: &[u32; 4], side: usize, mut g: [i32; 2], exact_gain: bool) -> i32 {
        let hands = &h[..self.r.seats];
        let w = round_winner(hands);
        let pot = round_pot(hands, w, &self.r);
        let sign = if w & 1 == side { 1 } else { -1 };
        if !self.r.muggins { return sign * (WIN + pot); }
        if !exact_gain { return sign * pot; }
        g[w & 1] += pot;
        let net = g[side] - g[side ^ 1];
        if self.base[w & 1] + g[w & 1] >= self.r.limit { sign * WIN + net } else { by_margin(net) }
    }

    /// Could either side still reach the score limit this round? (safe over-estimate)
    fn limit_in_reach(&self, b: &Board, h: &[u32; 4], g: [i32; 2]) -> bool {
        let (left, held) = ([h[0] | h[2], h[1] | h[3]], [h[0], h[1], h[2], h[3]]);
        // No count can exceed the four largest things that may show on four arms.
        let mut top = [0i32; 5];
        let mut add = |x: i32| { top[4] = x; let mut i = 4; while i > 0 && top[i] > top[i - 1] { top.swap(i, i - 1); i -= 1; } };
        for a in 0..4 { if b.ends[a] >= 0 { add(b.pts[a] as i32); } }
        if b.spinner() { add(sum(b.first as usize)); }
        for t in tiles(left[0] | left[1]) { add(HI[t] as i32 * (1 + is_double(t) as i32)); }
        if b.first < 0 { top[0] += 6; }
        let most = top[..4].iter().sum::<i32>() / self.r.mult * self.r.mult;
        (0..2).any(|s| {
            let mut pot = pips(left[s ^ 1]);
            if self.r.spanish { pot += pips(held[s]).max(pips(held[s + 2])); }
            self.base[s] + g[s] + most * left[s].count_ones() as i32 + pot + self.r.mult >= self.r.limit
        })
    }

    fn key(&self, b: &Board, h: &[u32; 4], seat: usize, g: [i32; 2], exact_gain: bool) -> u64 {
        let r = &self.r;
        // Arms are interchangeable, so they are described in sorted order.
        let mut arm = [31u8; 4];
        for a in 0..4 {
            if b.ends[a] < 0 { continue; }
            arm[a] = b.ends[a] as u8;
            if r.muggins && b.pts[a] as i8 != b.ends[a] { arm[a] |= 8; }
            if (r.muggins || r.spin) && b.len[a] > 0 { arm[a] |= 16; }
        }
        for (i, j) in [(0, 1), (2, 3), (0, 2), (1, 3), (1, 2)] { if arm[i] > arm[j] { arm.swap(i, j); } }
        let mut k = seat as u64 | (((r.muggins || r.spin) && b.spinner()) as u64) << 2;
        for x in arm { k = k << 5 | x as u64; }
        if exact_gain { k = k << 17 | 1 << 16 | (g[0] as u64) << 8 | g[1] as u64; }
        mix(mix(mix(h[0] as u64 | (h[1] as u64) << 32) ^ k) ^ (h[2] as u64 | (h[3] as u64) << 32)) | 1
    }

    /// Value of playing `code` for the side of `seat`.
    fn play(&mut self, b: &Board, mut h: [u32; 4], seat: usize, mut g: [i32; 2], exact_gain: bool, code: u8, alpha: i32, beta: i32) -> i32 {
        let t = (code >> 2) as usize;
        let mut nb = *b;
        nb.place(t, (code & 3) as usize, self.r.spin);
        h[seat] &= !(1 << t);
        let (side, pts) = (seat & 1, play_points(&nb, &self.r));
        // Out of reach of the limit only the margin matters, so values are relative to the points so far.
        let shift = if exact_gain { 0 } else { pts };
        if exact_gain {
            g[side] += pts;
            if pts > 0 && self.base[side] + g[side] >= self.r.limit { return WIN + g[side] - g[side ^ 1]; }
        }
        if h[seat] == 0 { return shift + self.finish(&h, side, g, exact_gain); }
        shift - self.search(&nb, h, (seat + 1) % self.r.seats, g, exact_gain, shift - beta, shift - alpha)
    }

    /// Fail-soft alpha-beta. `exact_gain`: values are absolute and depend on the points so far, because the limit is in reach.
    fn search(&mut self, b: &Board, h: [u32; 4], seat: usize, g: [i32; 2], exact_gain: bool, mut alpha: i32, beta: i32) -> i32 {
        self.nodes += 1;
        if self.nodes > self.budget { return 0; }
        let side = seat & 1;
        if exact_gain && !self.limit_in_reach(b, &h, g) {
            let d = g[side] - g[side ^ 1];
            return by_margin(d + self.search(b, h, seat, g, false, margin_floor(alpha) - d, margin_ceil(beta) - d));
        }
        let fits = b.fits();
        if h[seat] & fits == 0 {
            let n = self.r.seats;
            return match (1..n).map(|i| (seat + i) % n).find(|&s| h[s] & fits != 0) {
                None => self.finish(&h, side, g, exact_gain),
                Some(s) if s & 1 == side => self.search(b, h, s, g, exact_gain, alpha, beta),
                Some(s) => -self.search(b, h, s, g, exact_gain, -beta, -alpha),
            };
        }
        let key = self.key(b, &h, seat, g, exact_gain);
        let slot = (key >> 20) as usize & (self.table.len() - 1);
        let [k, data] = self.table[slot];
        let mut hint = 255u8;
        if k == key {
            let (v, bound) = ((data >> 16) as i32 - INF, data >> 8 & 3);
            if bound == LOWER | UPPER || (bound == LOWER && v >= beta) || (bound == UPPER && v <= alpha) { return v; }
            hint = data as u8;
        }
        let (mut m, n) = b.moves(h[seat], self.r.muggins);
        let mut score = [0i32; N];
        if n > 1 {
            // Show the strongest replies first: scoring, heavy tiles, and ends the next player cannot meet.
            let next = h[(seat + 1) % self.r.seats];
            for i in 0..n {
                let c = m[i];
                let t = (c >> 2) as usize;
                let mut nb = *b;
                nb.place(t, (c & 3) as usize, self.r.spin);
                let f = nb.fits();
                score[i] = if c == hint { INF } else {
                    sum(t) + 3 * play_points(&nb, &self.r) + 4 * (h[seat] & !(1 << t) & f).count_ones() as i32
                        - 6 * (next & f).count_ones() as i32
                };
            }
        }
        let (start, mut best, mut best_code) = (alpha, -INF, m[0]);
        for i in 0..n {
            let j = (i..n).max_by_key(|&j| score[j]).unwrap();
            m.swap(i, j);
            score.swap(i, j);
            let v = self.play(b, h, seat, g, exact_gain, m[i], alpha, beta);
            if v > best { best = v; best_code = m[i]; }
            if best > alpha { alpha = best; }
            if alpha >= beta { break; }
        }
        if self.nodes <= self.budget {
            let bound = if best >= beta { LOWER } else if best <= start { UPPER } else { LOWER | UPPER };
            self.table[slot] = [key, ((best + INF) as u64) << 16 | bound << 8 | best_code as u64];
        }
        best
    }
}
