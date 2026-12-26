//! Information-set Monte Carlo tree search: every simulation samples the hidden
//! tiles and all of them share one tree of public moves.
use crate::{policy, pos::{Pool, Pos, World}, rules::*, solver::{self, Solver}, Rng};

#[derive(Clone, Debug)]
pub struct Cfg {
    pub ucb: f32,
    pub worlds: usize, // deals drawn per simulation; the simple rule needs at least 2 to read players
    pub temp: f32,     // how loosely players are assumed to follow the obvious move
    pub policy: bool,  // read players with the fitted policy instead of the simple rule
    pub trust: f32,    // share of players assumed to be strong, before seeing them play
    pub playout: f32,  // playouts follow the fitted policy, this loosely (0 = simple rule)
    pub max_nodes: usize,
    pub solve: bool,   // exact play once the only opponent's hand is certain
}
impl Default for Cfg {
    fn default() -> Self { Cfg { ucb: 0.6, worlds: 1, temp: 12., policy: true, trust: 0.6, playout: 1., max_nodes: 300_000, solve: true } }
}

/// Give up on an exact root after this many positions (under a second).
const SOLVE_NODES: u64 = 2_000_000;

#[derive(Clone, Copy, Default)]
struct Node { n: u32, avail: u32, wins: f64, pts: f64, util: f64, val: f64, code: u8, seat: u8, kid: u32, sib: u32 }

pub struct Search {
    pub pos: Pos,
    pub cfg: Cfg,
    nodes: Vec<Node>, // 0 = root; index 0 also means "none" in kid/sib
    pool: Pool,
    pub rng: Rng,
    /// Cheating mode for measurements: the true hands of the other seats.
    pub known: Option<[u32; 4]>,
    /// Exact values of our moves, when `solve` succeeded.
    exact: Option<Vec<Row>>,
}

#[derive(Clone, Debug)]
pub struct Row { pub code: u8, pub n: u32, pub win: f32, pub util: f32, pub pts: f32 }

/// Playout policy: go out, score, shed pips, keep replies. Never looks at other hands.
fn rollout_move(b: &Board, hand: u32, m: &[u8], r: &Rules, rng: &mut Rng) -> u8 {
    if m.len() == 1 || hand & (hand - 1) == 0 { return m[0]; }
    let (mut best, mut best_s) = (m[0], f32::MIN);
    for &c in m {
        let (t, arm) = ((c >> 2) as usize, (c & 3) as usize);
        let mut nb = *b;
        nb.place(t, arm, r.spin);
        let s = sum(t) as f32 + rng.f32() * 6. + 1.5 * play_points(&nb, r) as f32
            + 1.5 * (hand & !(1 << t) & nb.fits()).count_ones() as f32;
        if s > best_s { best_s = s; best = c; }
    }
    best
}

/// Result of a round for one team, from the points gained in it.
pub struct Outcome { pub gain: [i32; 4], pub limit_team: Option<u8> }
impl Outcome {
    pub fn finish(gain: [i32; 4], hands: &[u32], r: &Rules, base: &[i32; 4]) -> Self {
        let mut o = Outcome { gain, limit_team: None };
        let w = round_winner(hands);
        let team = r.teams[w] as usize;
        o.gain[team] += round_pot(hands, w, r);
        if !r.muggins || base[team] + o.gain[team] >= r.limit { o.limit_team = Some(team as u8); }
        o
    }
    /// Won the round (scoring modes: out-scored the others in it). Ties are shared.
    pub fn win(&self, team: usize, r: &Rules) -> f32 {
        if let Some(t) = self.limit_team { return (t as usize == team) as u8 as f32; }
        let top = (0..r.seats).map(|i| self.gain[r.teams[i] as usize]).max().unwrap();
        if self.gain[team] < top { return 0.; }
        let tied = (0..r.seats).filter(|&i| r.teams[i] as usize == i && self.gain[i] == top).count();
        1. / tied as f32
    }
    pub fn net(&self, team: usize, r: &Rules) -> i32 {
        let other = (0..r.seats).filter(|&i| i != team).map(|i| self.gain[i]).max().unwrap().max(0);
        self.gain[team] - other
    }
    /// What moves aim at. Matches are won on points: measured on whole matches, a weight of 0.5
    /// beats 0.15 in all modes, and in scoring modes counting only the points still to come
    /// is at least as good as aiming at the round with the points already scored.
    pub fn util(&self, team: usize, r: &Rules) -> f32 {
        0.5 * self.win(team, r) + 0.25 * (1. + (self.net(team, r) as f32 / 30.).tanh())
    }
    /// The same with the points scored in the round before `pos`: who really wins the round.
    fn whole(&self, pos: &Pos) -> Self {
        let mut gain = self.gain;
        for t in 0..pos.rules.seats { if pos.rules.teams[t] as usize == t { gain[t] += pos.gain[t]; } }
        Outcome { gain, limit_team: self.limit_team }
    }
}

impl Search {
    pub fn new(pos: Pos, cfg: Cfg, seed: u64) -> Self {
        Search { pos, cfg, nodes: vec![Node::default()], pool: Pool::default(), rng: Rng::new(seed), known: None, exact: None }
    }

    /// Tries to replace the search by exact play: call it before simulating, and if it
    /// returns true, `ranked` already has the final answer.
    pub fn solve(&mut self) -> bool {
        let (p, r) = (&self.pos, &self.pos.rules);
        if !self.cfg.solve || p.turn != 0 || r.seats != 2 || p.yard_size() > 0 { return false; }
        let mut s = Solver::new(*r, p.base, 18);
        let Some(moves) = s.moves(&p.board, [p.hand, p.unseen, 0, 0], SOLVE_NODES) else { return false };
        if moves.is_empty() { return false; }
        self.exact = Some(moves.into_iter().map(|(code, v)| {
            let o = solver::outcome(v);
            Row { code, n: 1, win: o.whole(p).win(0, r), util: o.util(0, r), pts: o.net(0, r) as f32 }
        }).collect());
        true
    }
    pub fn solved(&self) -> bool { self.exact.is_some() }

    fn world(&mut self) -> World {
        if let Some(h) = self.known {
            let mut w = World { hands: h, yard: [0; N], yard_len: 0 };
            for t in tiles(self.pos.unseen & !(h[1] | h[2] | h[3])) { w.yard[w.yard_len] = t as u8; w.yard_len += 1; }
            self.rng.shuffle(&mut w.yard[..w.yard_len]);
            return w;
        }
        if self.cfg.policy {
            let h = self.pool.pick(&self.pos, self.cfg.worlds, self.cfg.trust, &mut self.rng);
            return self.pos.world(h, &mut self.rng);
        }
        self.pos.sample(self.cfg.worlds, &mut self.rng)
    }

    pub fn simulate(&mut self) {
        let World { mut hands, yard, mut yard_len } = self.world();
        let r = self.pos.rules;
        let mut b = self.pos.board;
        let mut gain = [0i32; 4];
        let mut path = [0u32; 64];
        let (mut depth, mut node, mut in_tree) = (1, 0usize, true);
        let (mut seat, mut passes) = (self.pos.turn, 0);
        let mut limit = None;
        let mut public = self.pos.public;
        let weights = policy::weights(&r, true);
        loop {
            let had = yard_len;
            while hands[seat] & b.fits() == 0 && r.can_draw && yard_len > 0 {
                yard_len -= 1;
                hands[seat] |= 1 << yard[yard_len];
            }
            let (m, n) = b.moves(hands[seat], r.muggins);
            if n == 0 || had > yard_len { public.drew(seat, had - yard_len, b.open(), n > 0); }
            if n == 0 {
                passes += 1;
                if passes >= r.seats { break; }
                seat = (seat + 1) % r.seats;
                continue;
            }
            passes = 0;
            let m = &m[..n];
            let code;
            if in_tree {
                // Children seen so far, matched against the moves legal in this deal.
                let (mut best, mut best_v, mut seen) = (0usize, f32::MIN, 0u128);
                let mut k = self.nodes[node].kid as usize;
                let mut legal = 0u128;
                for &c in m { legal |= 1 << c; }
                while k != 0 {
                    let kid = &mut self.nodes[k];
                    if kid.seat as usize == seat && legal >> kid.code & 1 != 0 {
                        seen |= 1 << kid.code;
                        kid.avail += 1;
                        let v = (kid.val / kid.n as f64) as f32 + self.cfg.ucb * ((kid.avail as f32).ln() / kid.n as f32).sqrt();
                        if v > best_v { best_v = v; best = k; }
                    }
                    k = kid.sib as usize;
                }
                let mut fresh = legal & !seen;
                if fresh != 0 {
                    in_tree = false;
                    for _ in 0..self.rng.below(fresh.count_ones() as usize) { fresh &= fresh - 1; }
                    code = fresh.trailing_zeros() as u8;
                    if self.nodes.len() < self.cfg.max_nodes {
                        let id = self.nodes.len();
                        self.nodes.push(Node { avail: 1, code, seat: seat as u8, sib: self.nodes[node].kid, ..Default::default() });
                        self.nodes[node].kid = id as u32;
                        path[depth] = id as u32;
                        depth += 1;
                    }
                } else {
                    code = self.nodes[best].code;
                    node = best;
                    path[depth] = best as u32;
                    depth += 1;
                }
            } else {
                code = if self.cfg.playout > 0. { policy::playout(&b, hands[seat], m, seat, &public, &r, weights, self.cfg.playout, &mut self.rng) }
                    else { rollout_move(&b, hands[seat], m, &r, &mut self.rng) };
            }
            public.played(seat, code, b.first < 0);
            let t = (code >> 2) as usize;
            hands[seat] &= !(1 << t);
            b.place(t, (code & 3) as usize, r.spin);
            let pts = play_points(&b, &r);
            if pts > 0 {
                let team = r.teams[seat] as usize;
                gain[team] += pts;
                if self.pos.base[team] + gain[team] >= r.limit { limit = Some(team as u8); break; }
            }
            if hands[seat] == 0 { break; }
            seat = (seat + 1) % r.seats;
        }
        let o = if limit.is_some() { Outcome { gain, limit_team: limit } }
            else { Outcome::finish(gain, &hands[..r.seats], &r, &self.pos.base) };
        let us = r.teams[0] as usize;
        let (win, net, util) = (o.whole(&self.pos).win(us, &r) as f64, o.net(us, &r) as f64, o.util(us, &r) as f64);
        for &i in &path[..depth] {
            let x = &mut self.nodes[i as usize];
            x.n += 1;
            x.wins += win;
            x.pts += net;
            x.util += util;
            let team = r.teams[x.seat as usize] as usize;
            x.val += if team == us { util } else { o.util(team, &r) as f64 };
        }
    }

    pub fn sims(&self) -> u32 { self.nodes[0].n }

    /// The position itself, whoever is to move (`code` means nothing here).
    pub fn total(&self) -> Row {
        if let Some(rows) = &self.exact { return rows[0].clone(); }
        let (x, n) = (&self.nodes[0], self.nodes[0].n.max(1) as f64);
        Row { code: 0, n: x.n, win: (x.wins / n) as f32, util: (x.util / n) as f32, pts: (x.pts / n) as f32 }
    }

    /// Our candidate moves, best first.
    pub fn ranked(&self) -> Vec<Row> {
        if let Some(rows) = &self.exact { return rows.clone(); }
        let mut v = Vec::new();
        let mut k = self.nodes[0].kid as usize;
        while k != 0 {
            let x = &self.nodes[k];
            if x.seat == 0 { v.push(Row { code: x.code, n: x.n, win: (x.wins / x.n as f64) as f32, util: (x.util / x.n as f64) as f32, pts: (x.pts / x.n as f64) as f32 }); }
            k = x.sib as usize;
        }
        v.sort_by(|a, b| b.util.total_cmp(&a.util));
        v
    }
}
