//! Turns the tables read from the screen into a round: how it started and what happened since.
use crate::{rules::{tiles, HI, LO, N}, screen::{tile, Table}};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event { Play { ours: bool, tile: usize, right: bool }, Draw(Option<usize>) } // our own drawn tile

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start { pub hand: u32, pub chain: Vec<(u8, u8)>, pub opponent: u8, pub our_turn: bool }

/// A two-player Draw round. Passes are not events: they follow from an empty yard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Round {
    pub start: Start,
    pub hand: u32,
    pub chain: Vec<(u8, u8)>, // left to right
    pub opponent: u8,
    pub our_turn: bool,
    pub events: Vec<Event>,
}

impl Round {
    fn fits(&self, t: usize) -> bool {
        let (Some(first), Some(last)) = (self.chain.first(), self.chain.last()) else { return true };
        [first.0, last.1].iter().any(|&e| e == LO[t] || e == HI[t])
    }
    fn on_table(&self) -> u32 { self.chain.iter().fold(0, |m, &(a, b)| m | 1 << tile(a, b)) }
    fn unseen(&self) -> u32 { crate::rules::ALL & !self.hand & !self.on_table() }
    pub fn yard(&self) -> u8 { (self.unseen().count_ones() as u8).saturating_sub(self.opponent) }
    fn can_play(&self, hand: u32) -> bool { tiles(hand).any(|t| self.fits(t)) }

    /// With an empty yard whoever cannot play passes.
    fn pass(&mut self) {
        if self.chain.is_empty() || self.yard() > 0 || self.hand == 0 || self.opponent == 0 { return; }
        let (us, them) = (self.can_play(self.hand), self.can_play(self.unseen()));
        if us != them { self.our_turn = us; }
    }
    fn draw(&mut self, t: Option<usize>) -> bool {
        if self.yard() == 0 || self.chain.is_empty() || t.is_some() != self.our_turn { return false; }
        match t {
            Some(t) if self.can_play(self.hand) || self.unseen() >> t & 1 == 0 => return false,
            Some(t) => self.hand |= 1 << t,
            None => self.opponent += 1,
        }
        self.events.push(Event::Draw(t));
        self.pass();
        true
    }
    fn play(&mut self, (a, b): (u8, u8), right: bool) -> bool {
        let t = tile(a, b);
        if self.our_turn {
            if self.hand >> t & 1 == 0 { return false; }
            self.hand &= !(1 << t);
        } else {
            if self.unseen() >> t & 1 == 0 || self.opponent == 0 { return false; }
            self.opponent -= 1;
        }
        // The first tile lies with its higher half to the left, as in the engine.
        if self.chain.is_empty() { self.chain.push((HI[t], LO[t])); }
        else if right { self.chain.push((a, b)); } else { self.chain.insert(0, (a, b)); }
        self.events.push(Event::Play { ours: self.our_turn, tile: t, right: right && self.chain.len() > 1 });
        self.our_turn = !self.our_turn;
        self.pass();
        true
    }

    /// The round after the changes that lead to `new`; None if it cannot follow from this one.
    /// `new.chain` must be complete and lie in our direction.
    fn advance(&self, new: &Table) -> Option<Round> {
        let mut r = self.clone();
        let n = self.chain.len();
        let at = if n == 0 { 0 } else { (0..(new.chain.len() + 1).checked_sub(n)?).find(|&i| new.chain[i..i + n] == self.chain[..])? };
        // What was added at each side, nearest first.
        let (mut left, mut right): (Vec<_>, Vec<_>) = if n == 0 {
            if new.chain.len() > 1 { return None; }
            (vec![], new.chain.clone())
        } else { (new.chain[..at].iter().rev().copied().collect(), new.chain[at + n..].to_vec()) };
        // The opening tile tells who started.
        if let (0, Some(&(a, b))) = (n, right.first()) { r.our_turn = r.hand >> tile(a, b) & 1 != 0; r.start.our_turn = r.our_turn; }
        for _ in 0..80 {
            let head = |v: &Vec<(u8, u8)>| v.first().copied();
            let id = |x: (u8, u8)| tile(x.0, x.1);
            if r.our_turn {
                let ours = |x: &(u8, u8)| r.hand >> id(*x) & 1 != 0;
                if r.can_play(r.hand) {
                    if let Some(x) = head(&left).filter(ours) { if !r.play(x, false) { return None; } left.remove(0); continue; }
                    if let Some(x) = head(&right).filter(ours) { if !r.play(x, true) { return None; } right.remove(0); continue; }
                    break;
                }
                // Tiles we drew and hold, those that do not fit first, or one that we played at once.
                let drawn = new.hand & !r.hand;
                let next = tiles(drawn).find(|&t| !r.fits(t)).or_else(|| tiles(drawn).next())
                    .or_else(|| head(&left).or(head(&right)).map(id));
                match next { Some(t) if r.draw(Some(t)) => continue, _ => break }
            }
            let plays = head(&left).map(|x| (x, false)).or(head(&right).map(|x| (x, true)));
            let more = left.len() + right.len() > 2; // only the last of several plays can be told from its draws
            let target = new.opponent + plays.is_some() as u8;
            if !more && r.opponent < target { if r.draw(None) { continue; } return None; }
            let Some((x, side)) = plays else { break };
            // Our own tile at the other side was played later.
            let (x, side) = if self.hand >> id(x) & 1 != 0 && !side { (head(&right)?, true) } else { (x, side) };
            if !r.play(x, side) { return None; }
            if side { right.remove(0); } else { left.remove(0); }
        }
        (left.is_empty() && right.is_empty() && r.hand == new.hand && r.opponent == new.opponent && new.yard == Some(r.yard())).then_some(r)
    }
}

#[derive(Default)]
pub struct Follower { last: Option<Table>, repeats: u32, failures: u32, pub round: Option<Round> }

impl Follower {
    /// Takes the next picture's table; true if the round changed.
    pub fn see(&mut self, table: Option<Table>) -> bool {
        let Some(mut t) = table else { return false };
        // Tiles and counters move at different times: believe only what stays the same.
        if self.last.as_ref().is_some_and(|l| l.hand == t.hand && l.chain == t.chain && l.opponent == t.opponent && l.yard == t.yard) { self.repeats += 1; } else { self.repeats = 0; }
        self.last = Some(t.clone());
        if self.repeats == 0 { return false; }

        if let Some(r) = &self.round {
            if t.yard.is_none() && !uncover(&mut t, r) { return false; }
            let mut back = t.clone();
            back.chain = t.chain.iter().rev().map(|&(a, b)| (b, a)).collect();
            if let Some(next) = r.advance(&t).or_else(|| r.advance(&back)) {
                self.failures = 0;
                let mut next = next;
                if next.chain.is_empty() { next.our_turn = t.our_turn; next.start.our_turn = t.our_turn; }
                let changed = next != *r;
                self.round = Some(next);
                return changed;
            }
        }
        if t.yard.is_none() { return false; }
        let fresh = t.hand.count_ones() == 7 && t.opponent == 7 && t.chain.is_empty();
        // Give a round that is already followed a second to explain itself before starting over.
        self.failures += 1;
        if !fresh && self.round.is_some() && self.failures < 6 { return false; }
        if t.hand == 0 || t.opponent == 0 { return false; }
        if !fresh && t.chain.is_empty() { return false; } // still dealing
        self.failures = 0;
        let mut chain = t.chain.clone();
        if let [x] = &mut chain[..] { *x = (x.0.max(x.1), x.0.min(x.1)); }
        let start = Start { hand: t.hand, chain: chain.clone(), opponent: t.opponent, our_turn: t.our_turn };
        let mut r = Round { start, hand: t.hand, chain, opponent: t.opponent, our_turn: t.our_turn, events: vec![] };
        r.pass();
        self.round = Some(r);
        true
    }
}

/// Fills in the tile behind the yard counter: one that we knew there, or the one we just played.
fn uncover(t: &mut Table, r: &Round) -> bool {
    let Some(&(end, _)) = t.chain.first() else { return false };
    let first = t.chain[0];
    let shown = |x: usize| t.chain.iter().any(|&(a, b)| tile(a, b) == x);
    let known = r.chain.windows(2).flat_map(|w| {
        [(w[1] == first).then_some(w[0]), ((w[0].1, w[0].0) == first).then_some((w[1].1, w[1].0))]
    }).flatten().find(|&(a, b)| !shown(tile(a, b)));
    let played = || {
        let mut gone = tiles(r.hand & !t.hand).filter(|&x| !shown(x));
        let x = gone.next().filter(|_| gone.next().is_none())?;
        if HI[x] == end { Some((LO[x], end)) } else if LO[x] == end { Some((HI[x], end)) } else { None }
    };
    let Some(x) = known.or_else(played) else { return false };
    t.chain.insert(0, x);
    let seen = t.chain.len() + t.hand.count_ones() as usize + t.opponent as usize;
    t.yard = N.checked_sub(seen).map(|y| y as u8);
    t.yard.is_some()
}

// ---- C interface for the iPhone app (ios/Core/engine.h). One follower; like the search in
// wasm.rs, all calls must come from one serial queue.
static mut FOLLOWER: Option<Follower> = None;
static mut ROUND: [u8; 256] = [0; 256];

#[no_mangle]
pub extern "C" fn screen_reset() { unsafe { FOLLOWER = None; } }

/// Looks at a grey picture of the screen. -1: no table to read, 0: nothing new, 1: the round changed.
/// # Safety
/// `px` must point to `w * h` bytes.
#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn screen_see(px: *const u8, w: usize, h: usize) -> i32 {
    let table = crate::screen::Frame { w, h, px: std::slice::from_raw_parts(px, w * h) }.read();
    if table.is_none() { return -1; }
    FOLLOWER.get_or_insert_with(Follower::default).see(table) as i32
}

/// The round: who starts (0 = us), opponent's tiles, chain length, our tiles (u32, little endian), the
/// chain's pips, number of events, then per event kind * 4 + seat and a value as in wasm.rs.
#[no_mangle]
#[allow(static_mut_refs)]
pub extern "C" fn screen_round() -> *const u8 {
    let out = unsafe { &mut ROUND };
    out.fill(0);
    if let Some(r) = unsafe { FOLLOWER.as_ref() }.and_then(|f| f.round.as_ref()) {
        let s = &r.start;
        let mut b = vec![!s.our_turn as u8, s.opponent, s.chain.len() as u8];
        b.extend(s.hand.to_le_bytes());
        for &(x, y) in &s.chain { b.extend([x, y]); }
        b.push(r.events.len() as u8);
        for e in &r.events {
            b.extend(match *e {
                Event::Play { ours, tile, right } => [!ours as u8, (tile * 4) as u8 + 2 * right as u8],
                Event::Draw(Some(t)) => [4, t as u8],
                Event::Draw(None) => [5, 0],
            });
        }
        out[..b.len()].copy_from_slice(&b);
    }
    out.as_ptr()
}
