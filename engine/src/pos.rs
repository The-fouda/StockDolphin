//! A position as one player sees it, and sampling of the hidden hands.
use crate::{policy::{self, Move, Public}, rules::*, tracker::Tracker, Rng};

/// One opponent/partner choice and what it says about the rest of their hand.
#[derive(Clone, Debug)]
pub struct Choice {
    pub seat: u8, // relative to us, 1..
    pub played: u8,
    pub draws: u8,             // tiles that player had drawn before this choice
    pub val: [f32; N],         // attractiveness of every tile then, 0 = not playable
    pub moves: Vec<Move>,      // everything they might have played, the played move first
    pub forced: bool,          // had to open with their highest tile
}
impl Choice {
    /// `view` is the table just before `seat` plays `code`.
    pub fn new(view: &Tracker, seat: usize, code: u8) -> Self {
        let (r, b, played) = (&view.rules, &view.board, (code >> 2) as usize);
        let mut val = [0f32; N];
        let public = view.public();
        let w = policy::weights(r, false);
        let forced = view.open_highest && b.first < 0;
        let (m, n) = b.moves(ALL & !public.gone, r.muggins);
        // Arms that are alike are listed once, perhaps not under the code that was played.
        let alike = |c: u8| c >> 2 == code >> 2 && b.ends[(c & 3) as usize] == b.ends[(code & 3) as usize];
        let listed = if m[..n].contains(&code) { code } else { *m[..n].iter().find(|&&c| alike(c)).unwrap_or(&code) };
        let mut moves = Vec::with_capacity(n);
        for &c in &m[..n] {
            let t = (c >> 2) as usize;
            let mut nb = *b;
            nb.place(t, (c & 3) as usize, r.spin);
            let v = ((sum(t) as f32 + 1.5 * play_points(&nb, r) as f32) / view.temp).exp();
            if v > val[t] { val[t] = v; }
            let mut x = policy::prepare(b, c, seat, &public, r, w, true);
            if forced { x.score = if rank(t) > rank(played) { 1e3 } else { 0. }; }
            // The played move goes first.
            if c == listed { moves.insert(0, x); } else { moves.push(x); }
        }
        debug_assert_eq!(moves.first().map(|x: &Move| x.code), Some(listed));
        Choice { seat: view.rel(seat) as u8, played: played as u8, draws: 0, val, moves, forced }
    }

    /// Chance that a player with this hand (played tile included) makes this choice, per
    /// kind of player: strong (the fitted policy), simple (sheds pips and scores), random.
    fn chance(&self, hand: u32, w: &policy::Staged) -> [f32; 3] {
        let own = self.moves[0].with_hand(hand & !(1 << self.played), w);
        let (mut total, mut n) = (1f32, 1);
        for m in &self.moves[1..] {
            let t = m.code >> 2;
            if hand >> t & 1 == 0 { continue; }
            if self.forced { if m.score > 0. { return [1e-6; 3]; } continue; }
            total += (m.with_hand(hand & !(1 << t), w) - own).exp();
            n += 1;
        }
        if self.forced { return [1.; 3]; }
        // The simple player is sharper than `val`, which was made for use on its own.
        let cube = |t: usize| self.val[t] * self.val[t] * self.val[t];
        let simple = cube(self.played as usize) / tiles(hand).map(cube).sum::<f32>();
        // Everybody does something arbitrary now and then.
        let arbitrary = 1. / n as f32;
        [0.95 / total + 0.05 * arbitrary, 0.95 * simple + 0.05 * arbitrary, arbitrary]
    }
}
/// Seat 0 is us; seats go in turn order.
#[derive(Clone, Debug)]
pub struct Pos {
    pub rules: Rules,
    pub board: Board,
    pub hand: u32,
    pub unseen: u32,
    /// Per other seat, oldest tile first: pips that this tile certainly does not have.
    pub bans: [Vec<u8>; 3],
    /// Per other seat: which of their draws each of these tiles is (0 = dealt).
    pub born: [Vec<u8>; 3],
    /// Per other seat: the whole story, when it is unclear whether a tile they
    /// played was an old one or a drawn one (else empty).
    pub log: [Vec<Event>; 3],
    pub turn: usize,
    pub base: [i32; 4], // match score per seat (its team's score), this round included
    pub gain: [i32; 4], // of which scored in this round
    pub history: Vec<Choice>,
    pub public: Public,
}

pub struct World {
    pub hands: [u32; 4],
    pub yard: [u8; N],
    pub yard_len: usize,
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    Stuck(u8), // nothing fits these pips
    Draw,
    Forced,    // played the tile just drawn
    Play(u8),  // index in `history`
}

/// Who holds what, and since which draw.
struct Deal {
    tiles: [[u8; N]; 3],
    born: [[u8; N]; 3],
    len: [usize; 3],
    from: [u8; N], // per choice in `history`: which draw the played tile was
    rest: u32,
    w: f32,
}

impl Pos {
    pub fn hand_size(&self, seat: usize) -> usize {
        if seat == 0 { self.hand.count_ones() as usize } else { self.bans[seat - 1].len() }
    }
    pub fn yard_size(&self) -> usize {
        self.unseen.count_ones() as usize - self.bans.iter().map(|b| b.len()).sum::<usize>()
    }

    fn deal(&self, only: [u32; 3], rng: &mut Rng) -> Deal {
        for attempt in 0..12 {
            // The more options we pick from, the less often we deal each of them: `w` makes up for it.
            let mut d = Deal { tiles: [[0; N]; 3], born: [[0; N]; 3], len: [0; 3], from: [0; N], rest: self.unseen, w: 1. };
            let mut ok = true;
            'seats: for i in 0..self.rules.seats - 1 {
                let mut slots = [(0u8, 0u8); N];
                let mut n = self.bans[i].len();
                if self.log[i].is_empty() {
                    for k in 0..n { slots[k] = (self.bans[i][k], self.born[i][k]); }
                } else {
                    n = self.replay(i, &mut slots, &mut d, rng);
                }
                // Oldest first; allowed pools are nested, so uniform picks stay unbiased.
                for &(ban, born) in &slots[..n] {
                    let mut allowed = d.rest & only[i];
                    // Contradictory evidence: the last try ignores it.
                    if attempt < 11 { for p in 0..7 { if ban >> p & 1 != 0 { allowed &= !PIP[p]; } } }
                    let options = allowed.count_ones() as usize;
                    if options == 0 { ok = false; break 'seats; }
                    d.w *= options as f32;
                    for _ in 0..rng.below(options) { allowed &= allowed - 1; }
                    let t = allowed.trailing_zeros();
                    d.rest &= !(1 << t);
                    d.tiles[i][d.len[i]] = t as u8;
                    d.born[i][d.len[i]] = born;
                    d.len[i] += 1;
                }
            }
            if ok { return d; }
        }
        panic!("hand sizes exceed the unseen tiles");
    }

    /// Picks which tile was which in a player's story. Returns the number of tiles left.
    fn replay(&self, i: usize, slots: &mut [(u8, u8); N], d: &mut Deal, rng: &mut Rng) -> usize {
        let draws = |e: &&Event| matches!(e, Event::Draw);
        let gone = self.log[i].iter().filter(|e| matches!(e, Event::Forced | Event::Play(_))).count();
        let mut n = self.bans[i].len() + gone - self.log[i].iter().filter(draws).count();
        let mut drawn = 0;
        for e in &self.log[i] {
            match *e {
                Event::Stuck(open) => for s in &mut slots[..n] { s.0 |= open; },
                Event::Draw => { drawn += 1; slots[n] = (0, drawn); n += 1; }
                Event::Forced => n -= 1,
                Event::Play(k) => {
                    let mask = pip_mask(self.history[k as usize].played as usize);
                    // Newer tiles have fewer bans, so everything after the first fit fits too.
                    let first = slots[..n].iter().position(|s| s.0 & mask == 0).unwrap_or(0);
                    let j = first + rng.below(n - first);
                    d.w *= (n - first) as f32;
                    d.from[k as usize] = slots[j].1;
                    slots.copy_within(j + 1..n, j);
                    n -= 1;
                }
            }
        }
        n
    }

    /// Goes through the choices, latest first, with the hand held at that time.
    fn choices(&self, d: &Deal, mut look: impl FnMut(&Choice, u32)) {
        let mut played = [0u32; 3]; // tiles they held then and played since
        for (k, c) in self.history.iter().enumerate().rev() {
            let s = c.seat as usize - 1;
            let mut hand = 1 << c.played;
            for j in 0..d.len[s] { if d.born[s][j] <= c.draws { hand |= 1 << d.tiles[s][j]; } }
            if self.log[s].is_empty() { hand |= played[s]; } else {
                for (l, x) in self.history.iter().enumerate().skip(k + 1) {
                    if x.seat == c.seat && d.from[l] <= c.draws { hand |= 1 << x.played; }
                }
            }
            played[s] |= 1 << c.played;
            look(c, hand);
        }
    }

    /// Relative likelihood of the observed choices under the simple rule.
    fn likelihood(&self, d: &Deal) -> f32 {
        let mut w = 1f32;
        self.choices(d, |c, hand| {
            let own = c.val[c.played as usize];
            let total: f32 = tiles(hand).map(|t| c.val[t]).sum();
            w *= if own > 0. { own / total } else { 1e-9 };
        });
        w
    }

    /// Deal the unseen tiles: fits the hard evidence, prefers deals that explain how people played.
    pub fn sample(&self, worlds: usize, rng: &mut Rng) -> World {
        let mut pick = self.deal([ALL; 3], rng);
        if worlds > 1 && !self.history.is_empty() && !(self.rules.seats == 2 && self.yard_size() == 0) {
            let mut total = self.likelihood(&pick);
            for _ in 1..worlds {
                let d = self.deal([ALL; 3], rng);
                let l = self.likelihood(&d);
                total += l;
                if rng.f32() * total < l { pick = d; }
            }
        }
        self.world(pick.hands(), rng)
    }

    /// The other hands are fixed; what is left lies in the yard in random order.
    pub fn world(&self, h: [u32; 3], rng: &mut Rng) -> World {
        let mut w = World { hands: [self.hand, h[0], h[1], h[2]], yard: [0; N], yard_len: 0 };
        for t in tiles(self.unseen & !(h[0] | h[1] | h[2])) { w.yard[w.yard_len] = t as u8; w.yard_len += 1; }
        rng.shuffle(&mut w.yard[..w.yard_len]);
        w
    }

    /// A deal that fits the hard evidence with hands taken from `only`: the hands, the weight
    /// that makes all possible deals equal, and the chance of the observed play.
    /// `trust` is how likely a player is a strong one at first; their own play then tells. None = the simple choice rule.
    pub fn weigh(&self, only: [u32; 3], trust: Option<f32>, rng: &mut Rng) -> ([u32; 3], f32, f32) {
        let d = self.deal(only, rng);
        let p = match trust {
            None => self.likelihood(&d),
            Some(trust) => {
                let weights = policy::weights(&self.rules, false);
                let mut kinds = [[trust, (1. - trust) * 0.7, (1. - trust) * 0.3]; 3];
                self.choices(&d, |c, hand| {
                    let p = c.chance(hand, weights);
                    for k in 0..3 { kinds[c.seat as usize - 1][k] *= p[k]; }
                });
                kinds.iter().map(|k| k.iter().sum::<f32>()).product()
            }
        };
        (d.hands(), d.w, p)
    }
}
impl Deal {
    fn hands(&self) -> [u32; 3] {
        let mut h = [0; 3];
        for i in 0..3 { for &t in &self.tiles[i][..self.len[i]] { h[i] |= 1 << t; } }
        h
    }
}

/// Weighted deals shared by all simulations of a decision: it grows while the search
/// runs, so the reading of the hands keeps getting sharper.
#[derive(Default)]
pub struct Pool { deals: Vec<[u32; 3]>, upto: Vec<f64> }
impl Pool {
    const MAX: usize = 1 << 15;
    pub fn pick(&mut self, pos: &Pos, grow: usize, trust: f32, rng: &mut Rng) -> [u32; 3] {
        let want = if self.deals.is_empty() { 64 } else { grow };
        for _ in 0..want {
            if self.deals.len() >= Self::MAX { break; }
            let (h, w, p) = pos.weigh([ALL; 3], Some(trust), rng);
            self.upto.push(self.upto.last().unwrap_or(&0.) + w as f64 * p as f64);
            self.deals.push(h);
        }
        let x = rng.f32() as f64 * self.upto[self.upto.len() - 1];
        self.deals[self.upto.partition_point(|&u| u <= x).min(self.deals.len() - 1)]
    }
}
