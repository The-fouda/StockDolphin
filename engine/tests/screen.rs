//! Draws tables like the game does and lets the reader and the follower look at them.
use domino_engine::{follow::*, rules::{HI, LO}, screen::{tile, Frame, Table}};

const W: usize = 590;
const H: usize = 1278;
const HALF: usize = 54;

struct Screen(Vec<u8>);
impl Screen {
    fn new() -> Self { Screen(vec![55; W * H]) }
    fn rect(&mut self, x: usize, y: usize, w: usize, h: usize, v: u8) {
        for row in y..y + h { self.0[row * W + x..row * W + x + w].fill(v); }
    }
    /// A tile with its corner at x, y; a is the left or upper half.
    fn tile(&mut self, x: usize, y: usize, lying: bool, (a, b): (u8, u8), half: usize, white: u8) {
        let (w, h) = if lying { (2 * half, half) } else { (half, 2 * half) };
        self.rect(x, y, w, h, 90);
        self.rect(x + 1, y + 1, w - 2, h - 2, white);
        for (i, pips) in [a, b].into_iter().enumerate() {
            let spots: &[(usize, usize)] = match pips {
                0 => &[], 1 => &[(2, 2)], 2 => &[(1, 1), (3, 3)], 3 => &[(1, 1), (2, 2), (3, 3)], 4 => &[(1, 1), (1, 3), (3, 1), (3, 3)],
                5 => &[(1, 1), (1, 3), (2, 2), (3, 1), (3, 3)], _ => &[(1, 1), (1, 3), (2, 1), (2, 3), (3, 1), (3, 3)],
            };
            for &(along, across) in spots {
                let (l, c) = (i * half + along * half / 4, across * half / 4);
                let (cx, cy) = if lying { (x + l, y + c) } else { (x + c, y + l) };
                for dy in 0..11 { for dx in 0..11 { if (dx as i32 - 5).pow(2) + (dy as i32 - 5).pow(2) <= 25 { self.0[(cy + dy - 5) * W + cx + dx - 5] = 25; } } }
            }
        }
    }
    fn bar(&mut self, ours: bool) { self.rect(280, 1035, 80, 20, if ours { 130 } else { 30 }); }
    fn read(&self) -> Option<Table> { Frame { w: W, h: H, px: &self.0 }.read() }
}

#[test]
fn reads_only_what_adds_up() {
    let mut s = Screen::new();
    assert_eq!(s.read(), None); // no counters
    for (i, t) in [(6, 3), (4, 4), (0, 0)].into_iter().enumerate() { s.tile(150 + 80 * i, 1090, false, t, 68, 110); }
    s.tile(200, 600, true, (1, 5), HALF, 245);
    assert_eq!(s.read(), None);
    assert_eq!(Frame { w: 0, h: 0, px: &[] }.read(), None);
    assert_eq!(Frame { w: W, h: H, px: &s.0[1..] }.read(), None);
}

fn table(hand: &[(u8, u8)], chain: &[(u8, u8)], opponent: u8, yard: Option<u8>, our_turn: bool) -> Option<Table> {
    Some(Table { hand: hand.iter().fold(0, |m, &(a, b)| m | 1 << tile(a, b)), chain: chain.to_vec(), opponent, yard, our_turn })
}

#[test]
fn follows_a_round() {
    let mut f = Follower::default();
    let mut see = |t: Option<Table>| { let first = f.see(t.clone()); let second = f.see(t); assert!(!first); (second, f.round.clone().unwrap()) };
    let all = [(6, 6), (6, 3), (5, 4), (4, 4), (2, 2), (2, 1), (2, 0)];
    let (_, r) = see(table(&all, &[], 7, Some(14), true));
    assert!(r.our_turn && r.start.our_turn);
    let (changed, r) = see(table(&all[1..], &[(6, 6)], 7, Some(14), true));
    assert!(changed && !r.our_turn);
    // They draw twice and play, all between two readable pictures; the line is read from its other end.
    let (_, r) = see(table(&all[1..], &[(5, 6), (6, 6)], 8, Some(12), true));
    assert_eq!(r.events[1..], [Event::Draw(None), Event::Draw(None), Event::Play { ours: false, tile: tile(5, 6), right: false }]);
    // An impossible picture changes nothing.
    assert!(!see(table(&all[1..], &[(5, 6), (6, 6)], 7, Some(13), true)).0);
    // We play 6|3 and the yard counter hides it.
    let hand: Vec<_> = [(5, 4), (4, 4), (2, 2), (2, 1), (2, 0)].to_vec();
    let (changed, r) = see(table(&hand, &[(6, 6), (6, 5)], 8, None, false));
    assert!(changed);
    assert_eq!((r.yard(), r.chain.len(), r.our_turn), (12, 3, false));
    // It stays hidden while they play.
    let (_, r) = see(table(&hand, &[(6, 6), (6, 5), (5, 5)], 7, None, true));
    assert_eq!((r.yard(), r.chain.len(), r.our_turn), (12, 4, true));
    // Another round begins.
    let next = [(6, 5), (5, 5), (5, 3), (5, 0), (4, 4), (2, 0), (1, 1)];
    let (changed, r) = see(table(&next, &[], 7, Some(14), false));
    assert!(changed && r.events.is_empty() && !r.our_turn);
    let (_, r) = see(table(&next, &[(6, 6)], 6, Some(14), true));
    assert!(!r.start.our_turn && r.our_turn && r.events.len() == 1);
}

#[test]
fn joins_a_round_in_the_middle() {
    let mut f = Follower::default();
    let t = table(&[(6, 3), (4, 4)], &[(1, 5), (5, 6)], 6, Some(18), true);
    f.see(t.clone());
    assert!(f.see(t));
    assert_eq!(f.round.unwrap().start.chain, [(1, 5), (5, 6)]);
}

/// Every tile, in both directions and both kinds of light, through the C interface's reader.
#[test]
fn reads_every_tile() {
    let digit = |s: &mut Screen, d: u8, x: usize, y: usize, w: usize, h: usize| {
        let shape = domino_engine::screen::digit_shape(d);
        for j in 0..h { for i in 0..w { s.0[(y + j) * W + x + i] = shape[j * 14 / h * 10 + i * 10 / w]; } }
    };
    for t in 0..28 {
        for lying in [true, false] {
            let mine = if t == 5 { 6 } else { 5 };
            let mut s = Screen::new();
            s.tile(250, 600, lying, (LO[t], HI[t]), HALF, 245);
            s.tile(200, 1090, false, (HI[mine], LO[mine]), 68, if lying { 110 } else { 248 });
            s.bar(lying);
            digit(&mut s, 9, 35, 335, 14, 18); // yard only: the other counter is covered
            let r = s.read().unwrap_or_else(|| panic!("tile {t} {lying}"));
            assert_eq!(r.chain, [(LO[t], HI[t])]);
            assert_eq!((r.hand, r.opponent, r.yard, r.our_turn), (1 << mine, 17, Some(9), lying));
        }
    }
}
