//! Follows a round from one player's seat and builds the `Pos` they see.
//! Seats here are absolute; `Pos` is relative to the viewer.
use crate::{policy::{Public, NOBODY}, pos::{Choice, Event, Pos}, rules::*};

#[derive(Clone)]
pub struct Tracker {
    pub me: usize,
    pub rules: Rules, // with absolute teams
    pub board: Board,
    pub hand: u32,
    seen: u32,
    bans: [Vec<u8>; 4], // per seat, oldest tile first; our own too: it is what the others know
    born: [Vec<u8>; 4], // per tile: which of the seat's draws it is, 0 = dealt
    log: [Vec<Event>; 4],
    owner: [u8; 4],     // who played the end of each arm
    history: Vec<(usize, Choice)>,
    drew: bool,
    /// First round of the scoring modes: the opener had to play their highest tile.
    pub open_highest: bool,
    pub base: [i32; 4],
    pub gain: [i32; 4], // points per seat (its team's) in this round, part of `base`
    pub temp: f32,
}

impl Tracker {
    pub fn new(me: usize, rules: Rules, hand: u32, sizes: &[usize], base: [i32; 4], temp: f32) -> Self {
        let mut bans: [Vec<u8>; 4] = Default::default();
        for (s, &n) in sizes.iter().enumerate() { bans[s] = vec![0; n]; }
        let born = bans.clone();
        Tracker { me, rules, board: Board::default(), hand, seen: hand, bans, born, log: Default::default(), owner: [NOBODY; 4], history: vec![], drew: false, open_highest: false, base, gain: [0; 4], temp }
    }
    /// Joins a round that is under way: only `bans` is known about the past.
    /// `unseen`: tiles that are neither ours nor on the board. Our seat is 0.
    pub fn join(rules: Rules, board: Board, hand: u32, unseen: u32, bans: [Vec<u8>; 4], temp: f32) -> Self {
        let mut t = Tracker::new(0, rules, hand, &[], [0; 4], temp);
        t.board = board;
        t.seen = ALL & !unseen;
        t.born = bans.clone().map(|b| vec![0; b.len()]);
        t.bans = bans;
        t
    }
    pub fn rel(&self, seat: usize) -> usize { (seat as isize - self.me as isize).rem_euclid(self.rules.seats as isize) as usize }

    /// Seat had no playable tile: nothing they hold now fits the open ends.
    pub fn stuck(&mut self, seat: usize) {
        let open = self.board.open();
        for b in &mut self.bans[seat] { *b |= open; }
        self.log[seat].push(Event::Stuck(open));
        self.drew = false; // a pass ends the turn, also after drawing; `draw` sets it again
    }
    fn draws(&self, seat: usize) -> u8 { self.log[seat].iter().filter(|e| matches!(e, Event::Draw)).count() as u8 }
    /// `tile` is Some only for our own draws.
    pub fn draw(&mut self, seat: usize, tile: Option<usize>) {
        self.stuck(seat);
        self.bans[seat].push(0);
        self.log[seat].push(Event::Draw);
        self.born[seat].push(self.draws(seat));
        self.drew = true;
        if seat == self.me {
            let t = 1 << tile.expect("own draws are visible");
            self.hand |= t;
            self.seen |= t;
            return;
        }
    }
    pub fn play(&mut self, seat: usize, code: u8, points: i32) {
        let t = (code >> 2) as usize;
        if seat == self.me { self.hand &= !(1 << t); }
        else if !self.drew {
            let mut c = Choice::new(self, seat, code);
            c.draws = self.draws(seat);
            self.log[seat].push(Event::Play(self.history.len() as u8));
            self.history.push((seat, c));
        }
        let mask = pip_mask(t);
        let v = &mut self.bans[seat];
        if self.drew {
            v.pop();
            self.born[seat].pop();
            self.log[seat].push(Event::Forced);
        } else {
            // Bans are nested (older tiles have more). The tile sat in some slot that
            // allows it; dropping the oldest such slot is valid for all of them.
            let i = v.iter().position(|b| b & mask == 0).unwrap_or(0);
            v.remove(i);
            self.born[seat].remove(i);
        }
        self.drew = false;
        self.seen |= 1 << t;
        if self.board.first < 0 { self.owner = [seat as u8; 4]; }
        self.owner[(code & 3) as usize] = seat as u8;
        self.board.place(t, (code & 3) as usize, self.rules.spin);
        for s in 0..self.rules.seats { if self.rules.same_team(s, seat) { self.base[s] += points; self.gain[s] += points; } }
    }

    /// What everybody at the table knows, by absolute seat.
    pub fn public(&self) -> Public {
        let mut p = Public { lacks: [0; 4], sizes: [0; 4], owner: self.owner, gone: self.seen & !self.hand };
        for (s, b) in self.bans.iter().enumerate() {
            p.sizes[s] = b.len() as u8;
            if !b.is_empty() { p.lacks[s] = b.iter().fold(!0, |m, x| m & x); }
        }
        p
    }

    pub fn sizes(&self) -> Vec<usize> {
        (0..self.rules.seats).map(|s| if s == self.me { self.hand.count_ones() as usize } else { self.bans[s].len() }).collect()
    }
    /// Checks that a revealed hand is possible under everything we were sure about.
    pub fn check_evidence(&self, seat: usize, hand: u32) -> Result<(), String> {
        let v = &self.bans[seat];
        if hand.count_ones() as usize != v.len() { return Err(format!("seat {seat}: {} tiles, expected {}", hand.count_ones(), v.len())); }
        for (i, ban) in v.iter().enumerate() {
            // Bans are nested, so slot i needs i+1 tiles that satisfy it.
            let ok = tiles(hand).filter(|&t| pip_mask(t) & ban == 0).count();
            if ok < i + 1 { return Err(format!("seat {seat} slot {i}: ban {ban:07b} contradicts the hand")); }
        }
        Ok(())
    }

    pub fn pos(&self, turn: usize) -> Pos {
        let n = self.rules.seats;
        let mut rules = self.rules;
        let abs = |r: usize| (r + self.me) % n;
        for r in 0..n { rules.teams[r] = (0..n).find(|&q| self.rules.same_team(abs(q), abs(r))).unwrap() as u8; }
        let mut bans: [Vec<u8>; 3] = Default::default();
        let (mut born, mut log): ([Vec<u8>; 3], [Vec<Event>; 3]) = Default::default();
        for r in 1..n {
            let l = &self.log[abs(r)];
            born[r - 1] = self.born[abs(r)].clone();
            let first_draw = l.iter().position(|e| matches!(e, Event::Draw)).unwrap_or(l.len());
            if l[first_draw..].iter().any(|e| matches!(e, Event::Play(_))) { log[r - 1] = l.clone(); }
        }
        let (mut base, mut gain, all) = ([0; 4], [0; 4], self.public());
        let mut public = all;
        for r in 0..n { public.lacks[r] = all.lacks[abs(r)]; public.sizes[r] = all.sizes[abs(r)]; }
        for o in &mut public.owner { if *o < n as u8 { *o = self.rel(*o as usize) as u8; } }
        for r in 0..n { base[r] = self.base[abs(r)]; gain[r] = self.gain[abs(r)]; if r > 0 { bans[r - 1] = self.bans[abs(r)].clone(); } }
        Pos { rules, board: self.board, hand: self.hand, unseen: ALL & !self.seen, bans, born, log, turn: self.rel(turn), base, gain,
              history: self.history.iter().map(|(_, c)| c.clone()).collect(), public }
    }
}
