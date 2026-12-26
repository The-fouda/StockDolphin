//! The endgame solver against plain minimax, and its speed.
use domino_engine::{rules::*, search::{Cfg, Outcome, Search}, solver::{outcome, Solver}, tracker::Tracker, Rng};

fn modes() -> Vec<(&'static str, Rules)> {
    let mut v = vec![];
    for (name, muggins, mult) in [("draw", false, 5), ("block", false, 5), ("fives", true, 5), ("threes", true, 3)] {
        for seats in [2, 4] {
            v.push((name, Rules { muggins, mult, spin: muggins, spanish: false, can_draw: name != "block", limit: if muggins { 150 } else { 100 },
                                  seats, teams: [0, 1, 0, 1] }));
        }
    }
    v
}

/// Random play from a random deal until `left` tiles are in the hands. Nothing is drawn.
fn ending(r: &Rules, left: usize, rng: &mut Rng) -> (Board, [u32; 4], usize) {
    'again: loop {
        let mut deck: Vec<u8> = (0..28).collect();
        rng.shuffle(&mut deck);
        let mut h = [0u32; 4];
        let each = (left / r.seats + 1 + rng.below(5)).min(28 / r.seats);
        for s in 0..r.seats { for &t in &deck[s * each..][..each] { h[s] |= 1 << t; } }
        let (mut b, mut seat, mut passes) = (Board::default(), 0, 0);
        while h.iter().map(|x| x.count_ones() as usize).sum::<usize>() > left {
            let (m, n) = b.moves(h[seat], r.muggins);
            if n == 0 { passes += 1; if passes == r.seats { continue 'again; } } else {
                passes = 0;
                let c = m[rng.below(n)] as usize;
                h[seat] &= !(1 << (c >> 2));
                b.place(c >> 2, c & 3, r.spin);
                if h[seat] == 0 { continue 'again; }
            }
            seat = (seat + 1) % r.seats;
        }
        return (b, h, seat);
    }
}

/// Every line of play, no cut-offs: (win, net) for seat 0's side.
fn brute(r: &Rules, base: &[i32; 4], b: &Board, h: [u32; 4], seat: usize, passes: usize, gain: [i32; 4]) -> (f32, i32) {
    let end = |o: Outcome| (o.win(0, r), o.net(0, r));
    let (m, n) = b.moves(h[seat], r.muggins);
    let next = (seat + 1) % r.seats;
    if n == 0 {
        if passes + 1 == r.seats { return end(Outcome::finish(gain, &h[..r.seats], r, base)); }
        return brute(r, base, b, h, next, passes + 1, gain);
    }
    let kids = m[..n].iter().map(|&c| {
        let (mut nb, mut nh, mut ng) = (*b, h, gain);
        nb.place((c >> 2) as usize, (c & 3) as usize, r.spin);
        nh[seat] &= !(1 << (c >> 2));
        let team = r.teams[seat] as usize;
        let pts = play_points(&nb, r);
        ng[team] += pts;
        if pts > 0 && base[team] + ng[team] >= r.limit { return end(Outcome { gain: ng, limit_team: Some(team as u8) }); }
        if nh[seat] == 0 { return end(Outcome::finish(ng, &nh[..r.seats], r, base)); }
        brute(r, base, &nb, nh, next, 0, ng)
    });
    let value = |x: &(f32, i32)| x.0 as f64 * 0.85 + 0.075 * (x.1 as f64 / 30.).tanh();
    let by = |x: &(f32, i32), y: &(f32, i32)| value(x).total_cmp(&value(y));
    if seat % 2 == 0 { kids.max_by(by).unwrap() } else { kids.min_by(by).unwrap() }
}

#[test]
fn equals_plain_minimax() {
    let mut rng = Rng::new(5);
    for (name, r0) in modes() {
        for spanish in [false, true] {
            if spanish && r0.seats == 2 { continue; }
            let r = Rules { spanish, ..r0 };
            for i in 0..1500 {
                let left = r.seats + rng.below(12 - r.seats);
                let (b, h, seat) = ending(&r, left, &mut rng);
                // Often close to the limit, where the match can end in mid-round.
                let mut base = [0; 4];
                if r.muggins && i % 3 > 0 { for s in 0..2 { base[s] = (r.limit - 1 - rng.below(80) as i32) / r.mult * r.mult; base[s + 2] = base[s]; } }
                let gain = if r.muggins && i % 2 == 0 { [r.mult * rng.below(2) as i32, 0, 0, 0] } else { [0; 4] };
                if (0..2).any(|s| base[s] + gain[s] >= r.limit) { continue; }
                // A tiny table forces replacements.
                let mut s = Solver::new(r, base, 8);
                let v = s.solve(&b, h, seat, gain, u64::MAX).unwrap();
                let (o, want) = (outcome(v), brute(&r, &base, &b, h, seat, 0, gain));
                assert_eq!((o.win(0, &r), o.net(0, &r)), want, "{name} {r:?} {b:?} {h:?} seat {seat} base {base:?} gain {gain:?}");
                // Reuse of the same table must not change anything, and the best move must reach the value.
                if seat == 0 && gain == [0; 4] {
                    if let Some(x) = s.moves(&b, h, u64::MAX).unwrap().first() { assert_eq!(x.1, v, "{name}"); }
                }
            }
        }
    }
}

/// A root with every hand certain gives exact values.
#[test]
fn certain_root_is_solved() {
    let (mut rng, mut done) = (Rng::new(8), 0);
    for (_, r) in modes().into_iter().filter(|m| m.1.seats == 2) {
        for _ in 0..200 {
            let (b, h, seat) = ending(&r, 8, &mut rng);
            if seat != 0 || h[0] & b.fits() == 0 { continue; }
            let mut t = Tracker::new(0, r, h[0], &[0, h[1].count_ones() as usize], [0; 4], 12.);
            t.board = b;
            let mut p = t.pos(0);
            p.unseen = h[1];
            let mut s = Search::new(p, Cfg::default(), 1);
            assert!(s.solve());
            let rows = s.ranked();
            let best = brute(&r, &[0; 4], &b, h, 0, 0, [0; 4]);
            assert_eq!((rows[0].win, rows[0].pts), (best.0, best.1 as f32));
            done += 1;
        }
    }
    assert!(done > 100, "{done}");
}

/// Times to value every root move, with the scores level and close to the limit.
/// cargo test --release --test solver -- --ignored --nocapture
#[test]
#[ignore]
fn speed() {
    let mut rng = Rng::new(9);
    for (name, r) in modes() {
        for near in [false, true] {
            if near && !r.muggins { continue; }
            let base = if near { [r.limit - 30; 4] } else { [0; 4] };
            for left in (6..=28).step_by(2) {
                let (mut ms, t) = (vec![], std::time::Instant::now());
                while ms.len() < 100 && t.elapsed().as_secs() < 8 {
                    let (b, h, seat) = ending(&r, left, &mut rng);
                    if seat != 0 || h[0] & b.fits() == 0 { continue; }
                    let mut s = Solver::new(r, base, 20);
                    let t = std::time::Instant::now();
                    let v = s.moves(&b, h, 30_000_000);
                    ms.push(if v.is_some() { t.elapsed().as_secs_f64() * 1e3 } else { f64::INFINITY });
                }
                ms.sort_by(f64::total_cmp);
                let k = ms.len();
                println!("{name}{}{} {left:2} tiles: median {:.3} ms, max {:.1} ms, n={k}", r.seats, if near { " near limit" } else { "" }, ms[k / 2], ms[k - 1]);
                if ms[k / 2] > 100. { break; }
            }
        }
    }
}
