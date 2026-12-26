//! Paired benchmark: every deal is played twice with the sides swapped, which
//! removes most of the luck of the deal.
//!
//! bench MODE A B [pairs=1000] [threads=4] [sims=400] [seed=1] [bones=7, 5 for 2v2] [match=1: whole matches]
//!   MODE  draw | block | fives | threes, plus 2v2: draw4 | block4 | fives4 | threes4
//!   A, B  player: `base` or comma separated settings, e.g. `sims=4000,trust=0.8`
//!         `policy=0,playout=0,worlds=4` is the engine before the fitted policy,
//!         `solve=0` no exact endings,
//!         `cheat=1` sees every hand (ceiling for hand reading), `greedy=1`, `random=1`
use domino_engine::{rules::*, search::{Cfg, Outcome, Search}, tracker::Tracker, Rng};
use std::sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Mutex};

#[derive(Clone)]
struct Player { cfg: Cfg, sims: u32, cheat: bool, greedy: bool, random: bool }
fn player(s: &str, sims: u32) -> Player {
    let mut p = Player { cfg: Cfg::default(), sims, cheat: false, greedy: false, random: false };
    for kv in s.split(',').filter(|x| *x != "base" && !x.is_empty()) {
        let (k, v) = kv.split_once('=').expect("key=value");
        let f: f32 = v.parse().unwrap();
        match k {
            "sims" => p.sims = f as u32,
            "cheat" => p.cheat = f != 0.,
            "greedy" => p.greedy = f != 0.,
            "random" => p.random = f != 0.,
            "ucb" => p.cfg.ucb = f,
            "worlds" => p.cfg.worlds = f as usize,
            "policy" => p.cfg.policy = f != 0.,
            "trust" => p.cfg.trust = f,
            "playout" => p.cfg.playout = f,
            "solve" => p.cfg.solve = f != 0.,
            "temp" => p.cfg.temp = f,
            _ => panic!("unknown setting {k}"),
        }
    }
    p
}

fn choose(p: &Player, view: &Tracker, seat: usize, hands: &[u32; 4], m: &[u8], rng: &mut Rng) -> u8 {
    if m.len() == 1 { return m[0]; }
    if p.random { return m[rng.below(m.len())]; }
    if p.greedy { return *m.iter().max_by_key(|&&c| sum((c >> 2) as usize)).unwrap(); }
    let mut s = Search::new(view.pos(seat), p.cfg.clone(), rng.next());
    if p.cheat {
        let mut k = [0; 4];
        for i in 0..view.rules.seats { k[i] = hands[(seat + i) % view.rules.seats]; }
        s.known = Some(k);
    }
    if !s.solve() { for _ in 0..p.sims { s.simulate(); } }
    s.ranked()[0].code
}

/// Plays one round; returns (win, net points) for the side holding the even seats.
fn round(r: &Rules, bones: usize, sides: [&Player; 2], deck: &[u8; N], starter: usize, base: [i32; 4], rng: &mut Rng) -> (f64, f64, [i32; 2]) {
    let n = r.seats;
    let mut hands = [0u32; 4];
    for s in 0..n { for &t in &deck[s * bones..][..bones] { hands[s] |= 1 << t; } }
    let mut yard: Vec<u8> = deck[n * bones..].to_vec();
    let mut view: Vec<Tracker> = (0..n)
        .map(|s| Tracker::new(s, *r, hands[s], &vec![bones; n], base, sides[s % 2].cfg.temp)).collect();
    let (mut b, mut gain, mut seat, mut passes) = (Board::default(), [0i32; 4], starter, 0);
    let mut limit_team = None;
    loop {
        while hands[seat] & b.fits() == 0 && r.can_draw && !yard.is_empty() {
            let t = yard.pop().unwrap() as usize;
            hands[seat] |= 1 << t;
            for v in &mut view { v.draw(seat, (v.me == seat).then_some(t)); }
        }
        let (m, k) = b.moves(hands[seat], r.muggins);
        if k == 0 {
            for v in &mut view { v.stuck(seat); }
            passes += 1;
            if passes >= n { break; }
            seat = (seat + 1) % n;
            continue;
        }
        passes = 0;
        let code = choose(sides[seat % 2], &view[seat], seat, &hands, &m[..k], rng);
        hands[seat] &= !(1 << (code >> 2));
        b.place((code >> 2) as usize, (code & 3) as usize, r.spin);
        let pts = play_points(&b, r);
        for v in &mut view { v.play(seat, code, pts); }
        let team = r.teams[seat] as usize;
        gain[team] += pts;
        if base[team] + gain[team] >= r.limit { limit_team = Some(team as u8); break; }
        if hands[seat] == 0 { break; }
        seat = (seat + 1) % n;
    }
    let o = if limit_team.is_some() { Outcome { gain, limit_team } } else { Outcome::finish(gain, &hands[..n], r, &base) };
    (o.win(0, r) as f64, o.net(0, r) as f64, [o.gain[0], o.gain[1]])
}

/// A whole match to the score limit; the same as `round`, with the final lead as net.
fn game(r: &Rules, bones: usize, sides: [&Player; 2], starter: usize, rng: &mut Rng) -> (f64, f64) {
    let (mut score, mut k) = ([0; 2], starter);
    while score[0].max(score[1]) < r.limit || score[0] == score[1] {
        let mut deck: [u8; N] = std::array::from_fn(|t| t as u8);
        rng.shuffle(&mut deck);
        let base = if score[0].max(score[1]) < r.limit { [score[0], score[1], score[0], score[1]] } else { [0; 4] };
        let g = round(r, bones, sides, &deck, k % r.seats, base, &mut rng.clone()).2;
        for t in 0..2 { score[t] += g[t]; }
        k += 1;
    }
    ((score[0] > score[1]) as u8 as f64, (score[0] - score[1]) as f64)
}

pub fn rules(mode: &str) -> Rules {
    let (kind, seats) = match mode.strip_suffix('4') { Some(k) => (k, 4), None => (mode, 2) };
    let muggins = kind == "fives" || kind == "threes";
    assert!(muggins || kind == "draw" || kind == "block", "unknown mode {mode}");
    Rules { muggins, mult: if kind == "threes" { 3 } else { 5 }, spin: muggins, spanish: false, can_draw: kind != "block",
            limit: if muggins { 150 } else { 100 }, seats, teams: [0, 1, 0, 1] }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 3 { eprintln!("bench MODE A B [pairs=1000] [threads=4] [sims=400] [seed=1]"); std::process::exit(2); }
    let opt = |k: &str, d: usize| a[3..].iter().find_map(|x| x.strip_prefix(&format!("{k}="))).map_or(d, |v| v.parse().unwrap());
    let (pairs, threads, sims, seed) = (opt("pairs", 1000), opt("threads", 4), opt("sims", 400), opt("seed", 1));
    let r = rules(&a[0]);
    let bones = opt("bones", if r.seats == 4 { 5 } else { 7 });
    let (pa, pb) = (player(&a[1], sims as u32), player(&a[2], sims as u32));
    let next = AtomicUsize::new(0);
    let all = Mutex::new(Vec::with_capacity(pairs));
    let t0 = std::time::Instant::now();
    std::thread::scope(|sc| for _ in 0..threads { sc.spawn(|| loop {
        let i = next.fetch_add(1, Relaxed);
        if i >= pairs { break; }
        let mut rng = Rng::new((seed as u64) << 32 | i as u64);
        let mut deck = [0u8; N];
        for t in 0..N { deck[t] = t as u8; }
        rng.shuffle(&mut deck);
        if opt("match", 0) == 1 {
            let (w1, n1) = game(&r, bones, [&pa, &pb], i % r.seats, &mut rng.clone());
            let (w2, n2) = game(&r, bones, [&pb, &pa], i % r.seats, &mut rng);
            all.lock().unwrap().push(((w1 + 1. - w2) / 2., (n1 - n2) / 2.));
            continue;
        }
        // Same random numbers in both games: they differ only where the players differ.
        let (w1, n1, _) = round(&r, bones, [&pa, &pb], &deck, i % r.seats, [0; 4], &mut rng.clone());
        let (w2, n2, _) = round(&r, bones, [&pb, &pa], &deck, i % r.seats, [0; 4], &mut rng);
        all.lock().unwrap().push(((w1 + 1. - w2) / 2., (n1 - n2) / 2.));
    }); });
    let v = all.into_inner().unwrap();
    let stat = |f: &dyn Fn(&(f64, f64)) -> f64| {
        let m = v.iter().map(f).sum::<f64>() / v.len() as f64;
        let var = v.iter().map(|x| (f(x) - m).powi(2)).sum::<f64>() / v.len() as f64;
        (m, 1.96 * (var / v.len() as f64).sqrt())
    };
    let ((w, we), (n, ne)) = (stat(&|x| 100. * x.0), stat(&|x| x.1));
    println!("{} | {} vs {} | A wins {w:.1}% ±{we:.1} | net {n:+.2} ±{ne:.2} per round | sims={sims} | {pairs} pairs, {:.0}s", a[0], a[1], a[2], t0.elapsed().as_secs_f64());
}
