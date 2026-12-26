//! PlayDrift rules. Tiles are bone ids 0..28 in the site's order (6|6, 5|6, 4|6 ... 0|1, 0|0).
//! Arms: 0 left, 1 up, 2 right, 3 down. A move code is `tile * 4 + arm`.
//! Mirrors content_script.js, which is verified against the site's own engine.

pub const N: usize = 28;
pub const ALL: u32 = (1 << N) - 1;

const fn tables() -> ([u8; N], [u8; N], [u32; 7]) {
    let (mut lo, mut hi, mut pip) = ([0u8; N], [0u8; N], [0u32; 7]);
    let (mut t, mut h) = (0, 7);
    while h > 0 {
        h -= 1;
        let mut l = h + 1;
        while l > 0 {
            l -= 1;
            lo[t] = l as u8;
            hi[t] = h as u8;
            pip[l] |= 1 << t;
            pip[h] |= 1 << t;
            t += 1;
        }
    }
    (lo, hi, pip)
}
const T: ([u8; N], [u8; N], [u32; 7]) = tables();
pub static LO: [u8; N] = T.0;
pub static HI: [u8; N] = T.1;
/// Tiles containing each pip.
pub static PIP: [u32; 7] = T.2;

pub const DOUBLES: u32 = 1 | 1 << 7 | 1 << 13 | 1 << 18 | 1 << 22 | 1 << 25 | 1 << 27;

#[inline] pub fn sum(t: usize) -> i32 { (LO[t] + HI[t]) as i32 }
#[inline] pub fn is_double(t: usize) -> bool { LO[t] == HI[t] }
#[inline] pub fn pip_mask(t: usize) -> u8 { 1 << LO[t] | 1 << HI[t] }

/// Iterate over the set bits (tiles) of a hand.
#[inline]
pub fn tiles(mut m: u32) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        if m == 0 { return None; }
        let t = m.trailing_zeros() as usize;
        m &= m - 1;
        Some(t)
    })
}
#[inline] pub fn pips(hand: u32) -> i32 { tiles(hand).map(sum).sum() }

/// Order used for ties and forced openings: any double outranks any non-double.
#[inline]
pub fn rank(t: usize) -> i32 { is_double(t) as i32 * 1000 + sum(t) * 10 + HI[t] as i32 }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Board {
    pub first: i8,       // -1 = empty; the spinner once a double was played (spin rule)
    pub ends: [i8; 4],   // open pip per arm, -1 = closed
    pub pts: [u8; 4],    // what the arm's last tile counts for
    pub len: [u8; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    pub muggins: bool, // points for multiples of `mult` during play
    pub mult: i32,
    pub spin: bool,
    pub spanish: bool, // 2v2: the partner's pips count for the winner too
    pub can_draw: bool,
    pub limit: i32,
    pub seats: usize,
    pub teams: [u8; 4], // team id = lowest seat of the team
}
impl Rules {
    pub fn same_team(&self, a: usize, b: usize) -> bool { self.teams[a] == self.teams[b] }
}

pub type Moves = ([u8; N], usize); // 4 arms with 7 tiles each at most

impl Default for Board {
    fn default() -> Self { Board { first: -1, ends: [-1; 4], pts: [0; 4], len: [0; 4] } }
}
impl Board {
    #[inline]
    pub fn spinner(&self) -> bool { self.first >= 0 && is_double(self.first as usize) }

    pub fn place(&mut self, t: usize, arm: usize, spin: bool) {
        if self.first < 0 {
            self.first = t as i8;
            self.ends[0] = HI[t] as i8; self.pts[0] = HI[t];
            self.ends[2] = LO[t] as i8; self.pts[2] = LO[t];
            return;
        }
        let dbl = is_double(t);
        if spin && dbl && !self.spinner() {
            // The first double becomes the spinner: everything played hangs off the opposite arm.
            self.len[arm ^ 2] += self.len[arm] + 1;
            self.first = t as i8;
            self.len[arm] = 0;
            self.ends[arm] = LO[t] as i8; self.pts[arm] = LO[t];
            return;
        }
        let out = if LO[t] as i8 == self.ends[arm] { HI[t] } else { LO[t] };
        self.ends[arm] = out as i8;
        self.pts[arm] = if dbl { 2 * out } else { out };
        self.len[arm] += 1;
        if spin && self.ends[1] < 0 && self.spinner() && self.len[0] > 0 && self.len[2] > 0 {
            for a in [1, 3] { self.ends[a] = LO[self.first as usize] as i8; self.pts[a] = LO[self.first as usize]; }
        }
    }

    /// Sum of the exposed ends (Muggins count).
    pub fn score(&self) -> i32 {
        let mut s = 0;
        for a in 0..4 { if self.len[a] > 0 { s += self.pts[a] as i32; } }
        if self.first >= 0 && (self.len[0] == 0 || self.len[2] == 0) {
            if self.spinner() { s += sum(self.first as usize); }
            else { for a in [0, 2] { if self.len[a] == 0 { s += self.ends[a] as i32; } } }
        }
        s
    }

    /// Bit mask of open pips.
    #[inline]
    pub fn open(&self) -> u8 {
        let mut m = 0;
        for e in self.ends { if e >= 0 { m |= 1 << e; } }
        m
    }
    /// Tiles that fit somewhere.
    #[inline]
    pub fn fits(&self) -> u32 {
        if self.first < 0 { return ALL; }
        let mut m = 0;
        for e in self.ends { if e >= 0 { m |= PIP[e as usize]; } }
        m
    }

    /// Legal move codes; arms where the result is equivalent are merged.
    pub fn moves(&self, hand: u32, muggins: bool) -> Moves {
        let (mut out, mut n) = ([0u8; N], 0);
        if self.first < 0 {
            for t in tiles(hand) { out[n] = t as u8 * 4; n += 1; }
            return (out, n);
        }
        for a in 0..4 {
            if self.ends[a] < 0 { continue; }
            let dup = (0..a).any(|b| self.ends[b] == self.ends[a]
                && (!muggins || (self.pts[b] == self.pts[a] && (self.len[b] == 0) == (self.len[a] == 0))));
            if dup { continue; }
            for t in tiles(hand & PIP[self.ends[a] as usize]) { out[n] = (t * 4 + a) as u8; n += 1; }
        }
        (out, n)
    }
}

/// Winning seat when the round ends: empty hand, else fewest pips, else lowest single bone.
pub fn round_winner(hands: &[u32]) -> usize {
    let low = |h: u32| tiles(h).map(rank).min().unwrap_or(-1);
    let (mut best, mut best_pips) = (0, i32::MAX);
    for (i, &h) in hands.iter().enumerate() {
        if h == 0 { return i; }
        let p = pips(h);
        if p < best_pips || (p == best_pips && low(hands[best]) > low(h)) { best = i; best_pips = p; }
    }
    best
}

/// Points for the winning seat at the end of the round.
pub fn round_pot(hands: &[u32], winner: usize, r: &Rules) -> i32 {
    let mut pot = 0;
    for (i, &h) in hands.iter().enumerate() {
        if i == winner || (!r.spanish && r.same_team(i, winner)) { continue; }
        pot += pips(h);
    }
    if r.muggins { (2 * pot + r.mult) / (2 * r.mult) * r.mult } else { pot }
}

/// Points scored immediately by the tile just placed.
#[inline]
pub fn play_points(b: &Board, r: &Rules) -> i32 {
    if !r.muggins { return 0; }
    let p = b.score();
    if p % r.mult == 0 { p } else { 0 }
}
