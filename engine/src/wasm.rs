//! C-style ABI for the browser extension; one search per wasm instance (= per worker).
//!
//! JS writes a position to `input()`, then calls `load(len, seed)`, `think(n)` as often as it
//! likes and `results()`. Position layout, little endian, seats relative to us (0 = us):
//!   0  version (2)          1  seats 2..4          2  seat to move
//!   3  flags: 1 muggins, 2 spin, 4 spanish, 8 can draw, 16 first round opens with the highest tile
//!   4  score multiple       5  number of events    6  u16 score limit
//!   8  team per seat: u8 x4 (lowest seat of the team)
//!   12 match score per seat: i32 x4
//!   28 u32 our hand         32 u32 unseen tiles (bit = tile id)
//!   Then the round as we followed it, from the first moment we saw (usually the deal):
//!   36 board: i8 first (-1 empty), i8 ends x4 (-1 closed), u8 pts x4, u8 len x4
//!   49 hand size of seats 1..3 (0 for a seat that does not exist): u8 x3
//!   52 per tile of seat 1, then 2, then 3, oldest first: mask of pips it cannot have
//!   .. per event: u8 kind * 4 + seat, u8 value. Kinds: 0 play (value = tile * 4 + arm),
//!      1 draw (value = tile if it is ours, else ignored), 2 pass
//! Scores, our hand and the unseen tiles are those after the last event.
use crate::{pos::Pos, rules::*, search::{Cfg, Row, Search}, tracker::Tracker};

const VERSION: u8 = 2;
const HEAD: usize = 52;
const MAX_INPUT: usize = 1024;
/// An exact answer counts as this many simulations, which also tells the caller to stop.
const EXACT_SIMS: f64 = 20_000.;
const MAX_OUTPUT: usize = 4 + N * 5;

static mut INPUT: [u8; MAX_INPUT] = [0; MAX_INPUT];
static mut OUTPUT: [f64; MAX_OUTPUT] = [0.; MAX_OUTPUT];
static mut SEARCH: Option<Search> = None;

// SAFETY: a wasm instance without shared memory is single threaded, native callers (the
// iPhone app, ios/Core/engine.h) make all calls from one serial queue, and no reference
// to these statics outlives the exported call that made it.
#[allow(static_mut_refs)]
fn search() -> &'static mut Option<Search> { unsafe { &mut SEARCH } }

#[no_mangle]
pub extern "C" fn input() -> *mut u8 { &raw mut INPUT as *mut u8 }

/// 0 = ok, otherwise the position is rejected (the code says why) and nothing is loaded.
#[no_mangle]
#[allow(static_mut_refs)]
pub extern "C" fn load(len: usize, seed: u32) -> i32 {
    *search() = None;
    if len > MAX_INPUT { return 1; }
    let cfg = Cfg::default();
    match parse(unsafe { &INPUT[..len] }, cfg.temp) {
        Ok(pos) => {
            let mut s = Search::new(pos, cfg, seed as u64);
            s.solve();
            *search() = Some(s);
            0
        }
        Err(code) => code,
    }
}

/// Runs `n` more simulations.
#[no_mangle]
pub extern "C" fn think(n: u32) {
    if let Some(s) = search().as_mut().filter(|s| !s.solved()) { for _ in 0..n { s.simulate(); } }
}

/// f64s: number of rows, then sims, wins, util, points of the position itself, then per legal
/// move code, sims, wins, util, points. All are sums over the simulations, so workers just add up.
#[no_mangle]
#[allow(static_mut_refs)]
pub extern "C" fn results() -> *const f64 {
    let out = unsafe { &mut OUTPUT };
    out[..5].fill(0.);
    if let Some(s) = search() {
        let sums = |r: &Row| { let n = if s.solved() { EXACT_SIMS } else { r.n as f64 }; [n, r.win as f64 * n, r.util as f64 * n, r.pts as f64 * n] };
        out[1..5].copy_from_slice(&sums(&s.total()));
        let p = &s.pos;
        let (m, n) = if p.turn == 0 { p.board.moves(p.hand, p.rules.muggins) } else { ([0; N], 0) };
        // While we are stuck the root also has moves with tiles we might draw: not ours to choose.
        for (i, r) in s.ranked().iter().filter(|r| m[..n].contains(&r.code)).enumerate() {
            let at = 5 + i * 5;
            out[at] = r.code as f64;
            out[at + 1..at + 5].copy_from_slice(&sums(r));
            out[0] += 1.;
        }
    }
    out.as_ptr()
}

fn parse(b: &[u8], temp: f32) -> Result<Pos, i32> {
    let ok = |cond: bool, code: i32| if cond { Ok(()) } else { Err(code) };
    ok(b.len() >= HEAD, 1)?;
    ok(b[0] == VERSION, 2)?;
    let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let (seats, turn) = (b[1] as usize, b[2] as usize);
    ok((2..=4).contains(&seats) && turn < seats, 3)?;
    let teams = [b[8], b[9], b[10], b[11]];
    ok((0..seats).all(|s| teams[s] as usize <= s && teams[teams[s] as usize] == teams[s]), 4)?;
    ok((1..=100).contains(&b[4]), 5)?;
    let rules = Rules {
        muggins: b[3] & 1 != 0, spin: b[3] & 2 != 0, spanish: b[3] & 4 != 0, can_draw: b[3] & 8 != 0,
        mult: b[4] as i32, limit: u16::from_le_bytes([b[6], b[7]]) as i32, seats, teams,
    };
    let base = [12, 16, 20, 24].map(|i| u32_at(i) as i32);
    ok(base.iter().all(|x| x.abs_diff(0) < 1 << 20), 6)?;
    let (hand, unseen) = (u32_at(28), u32_at(32));
    ok(hand != 0 && (hand | unseen) & !ALL == 0 && hand & unseen == 0, 7)?;
    let board = board(&b[36..49])?;
    let sizes = [b[49] as usize, b[50] as usize, b[51] as usize];
    ok((0..3).all(|i| (sizes[i] > 0) == (i + 1 < seats)), 9)?;
    let hidden: usize = sizes.iter().sum();
    ok(b.len() == HEAD + hidden + b[5] as usize * 2, 11)?;
    let mut at = HEAD;
    let theirs = sizes.map(|n| { at += n; b[at - n..at].to_vec() });
    let events: Vec<(u8, usize, u8)> = b[at..].chunks_exact(2).map(|e| (e[0] >> 2, (e[0] & 3) as usize, e[1])).collect();

    // Undo the events to get what we knew at the start.
    let (mut hand0, mut unseen0) = (hand, unseen);
    for &(kind, seat, value) in events.iter().rev() {
        ok(kind < 3 && seat < seats, 12)?;
        let ours = seat == 0;
        if kind == 2 || (kind == 1 && !ours) { continue; }
        let t = if kind == 0 { value >> 2 } else { value };
        ok((t as usize) < N, 12)?;
        let t = 1 << t;
        if kind == 1 {
            ok(hand0 & t != 0, 13)?;
            hand0 &= !t;
            unseen0 |= t;
        } else {
            ok((hand0 | unseen0) & t == 0, 13)?;
            if ours { hand0 |= t; } else { unseen0 |= t; }
        }
    }
    let [b1, b2, b3] = theirs;
    let mut t = Tracker::join(rules, board, hand0, unseen0, [vec![0; hand0.count_ones() as usize], b1, b2, b3], temp);
    t.open_highest = b[3] & 16 != 0;
    let mut yard = (unseen0.count_ones() as usize).checked_sub(hidden).ok_or(10)?;
    for (kind, seat, value) in events {
        match kind {
            0 => {
                let (tile, arm) = ((value >> 2) as usize, (value & 3) as usize);
                let fits = if t.board.first < 0 { arm == 0 } else { t.board.ends[arm] >= 0 && pip_mask(tile) >> t.board.ends[arm] & 1 != 0 };
                ok(fits && t.sizes()[seat] > 0 && t.board.len.iter().all(|&l| (l as usize) < N), 14)?;
                let mut after = t.board;
                after.place(tile, arm, rules.spin);
                t.play(seat, value, play_points(&after, &rules));
            }
            1 => {
                ok(yard > 0 && rules.can_draw, 15)?;
                yard -= 1;
                t.draw(seat, (seat == 0).then_some(value as usize));
            }
            _ => t.stuck(seat),
        }
    }
    ok((1..seats).all(|s| t.sizes()[s] > 0), 9)?;
    t.base = base;
    Ok(t.pos(turn))
}

fn board(b: &[u8]) -> Result<Board, i32> {
    let four = |i: usize| [b[i], b[i + 1], b[i + 2], b[i + 3]];
    let r = Board { first: b[0] as i8, ends: four(1).map(|x| x as i8), pts: four(5), len: four(9) };
    let empty = r.first == -1;
    let valid = r.first >= -1 && r.first < N as i8
        && r.ends.iter().enumerate().all(|(a, &e)| if empty { e == -1 } else { e < 7 && (e >= 0 || (e == -1 && a % 2 == 1)) })
        && r.pts.iter().all(|&p| p <= 12) && r.len.iter().all(|&l| l as usize <= N);
    if valid { Ok(r) } else { Err(8) }
}
