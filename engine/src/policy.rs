//! What a strong player tends to play: a softmax over the legal moves. The weights
//! (weights.rs) are fitted on self-play by `belief fit`. Only public information and
//! the mover's own hand are used, so it can read other players and drive playouts.
use crate::{rules::*, weights::W, Rng};

pub const F: usize = 41;
/// Separate weights by the number of tiles the mover holds: 1-2, 3-4, 5-6, 7+.
pub const STAGES: usize = 4;
pub fn stage(size: u8) -> usize { ((size.max(1) as usize - 1) / 2).min(STAGES - 1) }
pub const NOBODY: u8 = 9;

/// Public facts besides the board, indexed by seat.
#[derive(Clone, Copy, Debug)]
pub struct Public {
    pub lacks: [u8; 4], // pips that no tile of this seat has, for certain
    pub sizes: [u8; 4],
    pub owner: [u8; 4], // who played the end of each arm
    pub gone: u32,      // tiles on the board
}

impl Public {
    /// `seat` drew `n` tiles because nothing fitted. If the last one fits, it is played at once.
    pub fn drew(&mut self, seat: usize, n: usize, open: u8, fits: bool) {
        if n > 1 || n == 1 && !fits { self.lacks[seat] = 0; }
        self.lacks[seat] |= open;
        self.sizes[seat] += n as u8;
    }
    pub fn played(&mut self, seat: usize, code: u8, first: bool) {
        if first { self.owner = [seat as u8; 4]; }
        self.owner[(code & 3) as usize] = seat as u8;
        self.sizes[seat] -= 1;
        self.gone |= 1 << (code >> 2);
    }
}

/// The part of a move that decides how the rest of the mover's hand matters.
#[derive(Clone, Copy, Debug)]
pub struct Move { pub code: u8, pub score: f32, fits: u32, new: u32, old: u32, twin: u32, gone: u32, dbl: bool, stage: u8 }

/// Reports every feature that does not depend on the mover's hand to `add`.
/// `replies` also looks at what the next player could score (too slow for playouts).
#[inline]
fn public_features(b: &Board, code: u8, seat: usize, p: &Public, r: &Rules, replies: bool, mut add: impl FnMut(usize, f32)) -> Move {
    let (t, arm) = ((code >> 2) as usize, (code & 3) as usize);
    let mut nb = *b;
    nb.place(t, arm, r.spin);
    let (dbl, s, stage) = (is_double(t), sum(t) as f32 / 10., p.sizes[seat] as f32 / 7.);
    let gone = p.gone | 1 << t;
    let (open, fits) = (nb.open(), nb.fits());
    add(0, s);
    add(1, s * stage);
    if dbl { add(2, 1.); add(21, stage); }
    let near = (0..r.seats).any(|q| !r.same_team(q, seat) && p.sizes[q] <= 2);
    if near { add(5, s); }
    add(6, (fits & !gone).count_ones() as f32 / 10.);
    let (next, prev) = ((seat + 1) % r.seats, (seat + r.seats - 1) % r.seats);
    let across = (seat + 2) % r.seats;
    let mut lack = |q: usize, i: usize| {
        let l = open & p.lacks[q];
        if l != 0 {
            add(i + 1, l.count_ones() as f32 / open.count_ones() as f32);
            if l == open { add(i, 1.); }
        }
    };
    lack(next, 7);
    if r.seats > 2 { lack(prev, 11); }
    if r.seats == 4 { lack(across, 9); }
    if open & (open - 1) == 0 { add(17, 1.); }
    if b.first < 0 {
        add(23, s);
        if dbl { add(22, 1.); }
    } else {
        let o = p.owner[arm] as usize;
        if o < r.seats { add(if o == seat { 13 } else if o == next { 15 } else if o == prev { 16 } else { 14 }, 1.); }
    }
    if r.muggins {
        let pts = play_points(&nb, r);
        if pts > 0 { add(3, pts as f32 / 10.); add(4, 1.); }
        add(20, nb.score() as f32 / 10.);
        if replies {
            let (m, n) = nb.moves(ALL & !gone, true);
            let (mut top, mut total) = (0, 0);
            for &c in &m[..n] {
                let mut x = nb;
                x.place((c >> 2) as usize, (c & 3) as usize, r.spin);
                let v = play_points(&x, r);
                top = top.max(v);
                total += v;
            }
            if n > 0 { add(18, top as f32 / 10.); add(19, total as f32 / 10. / n as f32); }
        }
    }
    let old = if b.first < 0 { LO[t] } else { b.ends[arm] as u8 };
    let new = if LO[t] == old { HI[t] } else { LO[t] };
    Move { code, score: 0., fits, new: PIP[new as usize], old: PIP[old as usize], twin: PIP[new as usize] & DOUBLES, gone, dbl, stage: 0 }
}

/// Reports the features that depend on what the mover keeps.
#[inline]
fn hand_features(m: &Move, rest: u32, mut add: impl FnMut(usize, f32)) {
    let keep = (rest & m.fits).count_ones() as usize;
    add(24 + keep.min(5), 1.);
    let suit = (rest & m.new).count_ones() as usize;
    if m.dbl { add(35, suit as f32); } else {
        add(30 + suit.min(3), 1.);
        add(34, (rest & m.old).count_ones() as f32);
        if rest & m.twin != 0 { add(39, 1.); }
    }
    let others = (m.fits & !m.gone & !rest).count_ones() as usize;
    if others < 3 { add(36 + others, 1.); }
    if keep > 0 && rest & (rest - 1) == 0 { add(40, 1.); }
}

pub type Weights = [f32; F];
pub type Staged = [Weights; STAGES];
/// Entry of the weight table: [mode][0 = reading players, 1 = playouts].
pub fn weights(r: &Rules, playout: bool) -> &'static Staged {
    let kind = if r.muggins { if r.mult == 3 { 3 } else { 2 } } else { !r.can_draw as usize };
    &W[kind + if r.seats == 4 && r.same_team(0, 2) { 4 } else { 0 }][playout as usize]
}

/// The move with its hand-independent score filled in.
#[inline]
pub fn prepare(b: &Board, code: u8, seat: usize, p: &Public, r: &Rules, w: &Staged, replies: bool) -> Move {
    let (mut s, stage) = (0., stage(p.sizes[seat]));
    let w = &w[stage];
    let mut m = public_features(b, code, seat, p, r, replies, |i, v| s += w[i] * v);
    m.score = s;
    m.stage = stage as u8;
    m
}
impl Move {
    #[inline]
    pub fn with_hand(&self, rest: u32, w: &Staged) -> f32 {
        let w = &w[self.stage as usize];
        let mut s = self.score;
        hand_features(self, rest, |i, v| s += w[i] * v);
        s
    }
}

/// Plays like the fitted policy: `heat` 1 = as varied as the fitted players, 0 = always the likeliest move.
pub fn playout(b: &Board, hand: u32, m: &[u8], seat: usize, p: &Public, r: &Rules, w: &Staged, heat: f32, rng: &mut Rng) -> u8 {
    if m.len() == 1 || hand & (hand - 1) == 0 { return m[0]; }
    let mut s = [0f32; N];
    let mut top = f32::MIN;
    for (s, &c) in s.iter_mut().zip(m) {
        *s = prepare(b, c, seat, p, r, w, false).with_hand(hand & !(1 << (c >> 2)), w);
        top = top.max(*s);
    }
    let mut total = 0.;
    for s in &mut s[..m.len()] { *s = ((*s - top) / heat).exp(); total += *s; }
    let mut x = rng.f32() * total;
    for (s, &c) in s.iter().zip(m) { x -= s; if x < 0. { return c; } }
    m[0]
}

/// Raw feature row, for fitting.
pub fn row(b: &Board, code: u8, hand: u32, seat: usize, p: &Public, r: &Rules, replies: bool) -> Weights {
    let mut x = [0.; F];
    let m = public_features(b, code, seat, p, r, replies, |i, v| x[i] += v);
    hand_features(&m, hand & !(1 << (code >> 2)), |i, v| x[i] += v);
    x
}
pub fn table() -> [[Staged; 2]; 8] { W }
