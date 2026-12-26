//! Reading of hidden hands: fits the policy on self-play and measures how much it tells.
//!
//! belief fit [rounds=8000] [sims=400] [threads=3] [seed=1000] [MODES...]   prints and stores src/weights.rs
//! belief gain [rounds=300] [sims=400] [threads=3] [seed=1] [greedy=1] [MODES...]
//!   information gain in nats per decision, ln(P(play | true hands) / mean P(play | possible hands))
use domino_engine::{policy::{self, Weights, F, STAGES}, rules::*, search::{Cfg, Search}, tracker::Tracker, Rng};
use std::sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Mutex};

const MODES: [&str; 8] = ["draw", "block", "fives", "threes", "draw4", "block4", "fives4", "threes4"];

fn rules(mode: usize) -> Rules {
    let k = mode % 4;
    Rules { muggins: k > 1, mult: if k == 3 { 3 } else { 5 }, spin: k > 1, spanish: false, can_draw: k != 1,
            limit: if k > 1 { 150 } else { 100 }, seats: if mode < 4 { 2 } else { 4 }, teams: [0, 1, 0, 1] }
}

/// Plays a round; `watch` sees every real decision (views, seat, hands, moves, chosen move).
fn play(r: &Rules, sims: u32, greedy: bool, rng: &mut Rng, mut watch: impl FnMut(&[Tracker], usize, &[u32; 4], &[u8], u8, &mut Rng)) {
    let (n, bones) = (r.seats, if r.seats == 4 { 5 } else { 7 });
    let mut deck: Vec<u8> = (0..N as u8).collect();
    rng.shuffle(&mut deck);
    let mut hands = [0u32; 4];
    for s in 0..n { for t in deck.drain(..bones) { hands[s] |= 1 << t; } }
    let mut view: Vec<Tracker> = (0..n).map(|s| Tracker::new(s, *r, hands[s], &vec![bones; n], [0; 4], 12.)).collect();
    let (mut seat, mut passes) = (rng.below(n), 0);
    while passes < n {
        let b = view[0].board;
        while hands[seat] & b.fits() == 0 && r.can_draw && !deck.is_empty() {
            let t = deck.pop().unwrap() as usize;
            hands[seat] |= 1 << t;
            for v in &mut view { v.draw(seat, (v.me == seat).then_some(t)); }
        }
        let (m, k) = b.moves(hands[seat], r.muggins);
        if k == 0 {
            for v in &mut view { v.stuck(seat); }
            passes += 1;
        } else {
            passes = 0;
            let mut code = m[0];
            if k > 1 {
                if greedy { code = *m[..k].iter().max_by_key(|&&c| sum((c >> 2) as usize)).unwrap(); } else {
                    let mut s = Search::new(view[seat].pos(seat), Cfg::default(), rng.next());
                    for _ in 0..sims { s.simulate(); }
                    code = s.ranked()[0].code;
                }
                watch(&view, seat, &hands, &m[..k], code, rng);
            }
            hands[seat] &= !(1 << (code >> 2));
            let mut nb = b;
            nb.place((code >> 2) as usize, (code & 3) as usize, r.spin);
            let pts = play_points(&nb, r);
            for v in &mut view { v.play(seat, code, pts); }
            if hands[seat] == 0 || view[0].base[seat] >= r.limit { return; }
        }
        seat = (seat + 1) % n;
    }
}

/// Runs `job` for every round on all threads and collects what it returns.
fn parallel<T: Send>(rounds: usize, threads: usize, job: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let (next, out) = (AtomicUsize::new(0), Mutex::new(vec![]));
    std::thread::scope(|sc| for _ in 0..threads { sc.spawn(|| loop {
        let i = next.fetch_add(1, Relaxed);
        if i >= rounds { break; }
        let x = job(i);
        out.lock().unwrap().push(x);
    }); });
    out.into_inner().unwrap()
}

/// One decision: feature rows of the legal moves, the chosen one first,
/// and the stage of the round.
type Decision = (usize, Vec<Weights>);

fn probabilities(d: &[Weights], w: &Weights) -> Vec<f64> {
    let s: Vec<f64> = d.iter().map(|x| x.iter().zip(w).map(|(a, b)| (a * b) as f64).sum()).collect();
    let top = s.iter().cloned().fold(f64::MIN, f64::max);
    let e: Vec<f64> = s.iter().map(|x| (x - top).exp()).collect();
    let z: f64 = e.iter().sum();
    e.iter().map(|x| x / z).collect()
}
/// Mean surprise in nats, and the share of moves guessed right.
fn loss(data: &[Decision], w: &policy::Staged) -> (f64, f64) {
    let (mut l, mut hit) = (0., 0.);
    for (stage, d) in data {
        let p = probabilities(d, &w[*stage]);
        l -= p[0].ln();
        if p[1..].iter().all(|x| *x < p[0]) { hit += 1.; }
    }
    (l / data.len() as f64, hit / data.len() as f64)
}
/// Multinomial logistic regression by Newton's method; a small ridge keeps unused features at 0.
fn fit(data: &[Decision], stage: usize) -> Weights {
    let mut w = [0f32; F];
    for _ in 0..12 {
        let mut a = vec![[0f64; F + 1]; F]; // Hessian | gradient
        for (i, row) in a.iter_mut().enumerate() { row[i] = 3.; row[F] = -3. * w[i] as f64; }
        for (_, d) in data.iter().filter(|d| d.0 == stage) {
            let p = probabilities(d, &w);
            let mut mean = [0f64; F];
            for (x, p) in d.iter().zip(&p) { for i in 0..F { mean[i] += p * x[i] as f64; } }
            for (x, p) in d.iter().zip(&p) {
                for i in 0..F {
                    let di = x[i] as f64 - mean[i];
                    if di == 0. { continue; }
                    for j in 0..F { a[i][j] += p * di * (x[j] as f64 - mean[j]); }
                }
            }
            for i in 0..F { a[i][F] += d[0][i] as f64 - mean[i]; }
        }
        for i in 0..F { // the matrix is positive definite: no pivoting needed
            let pivot = a[i];
            for k in 0..F {
                if k == i { continue; }
                let f = a[k][i] / pivot[i];
                for j in i..=F { a[k][j] -= f * pivot[j]; }
            }
        }
        for i in 0..F { w[i] += (a[i][F] / a[i][i]) as f32; }
    }
    w
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str, d: usize| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).map_or(d, |v| v.parse().unwrap());
    let (sims, threads, greedy) = (opt("sims", 400) as u32, opt("threads", 3), opt("greedy", 0) == 1);
    let modes: Vec<usize> = (0..8).filter(|&m| a.iter().any(|x| x == MODES[m]) || !a.iter().any(|x| MODES.contains(&&x[..]))).collect();
    match a.first().map(|x| &x[..]) {
        Some("fit") => {
            let mut table = policy::table();
            for m in modes {
                let r = rules(m);
                // [reading, playout] rows of each decision, per round.
                let data = parallel(opt("rounds", 8000), threads, |i| {
                    let mut out: [Vec<Decision>; 2] = Default::default();
                    let mut rng = Rng::new((opt("seed", 1000) as u64) << 32 | i as u64);
                    play(&r, sims, false, &mut rng, |view, seat, hands, moves, code, _| {
                        let v = &view[seat];
                        for (k, out) in out.iter_mut().enumerate() {
                            let mut d: Vec<Weights> = moves.iter().map(|&c| policy::row(&v.board, c, hands[seat], seat, &v.public(), &r, k == 0)).collect();
                            d.swap(0, moves.iter().position(|&c| c == code).unwrap());
                            out.push((policy::stage(v.public().sizes[seat]), d));
                        }
                    });
                    out
                });
                for k in 0..2 {
                    let part = |test: bool| -> Vec<Decision> {
                        data.iter().enumerate().filter(|(i, _)| (i % 10 == 0) == test).flat_map(|(_, x)| x[k].iter().cloned()).collect()
                    };
                    let (train, test) = (part(false), part(true));
                    let w = std::array::from_fn(|s| fit(&train, s));
                    let ((l0, _), (l1, _), (l, hit)) = (loss(&test, &[[0.; F]; STAGES]), loss(&test, &table[m][k]), loss(&test, &w));
                    println!("{} {}: {} decisions, surprise {l:.3} nats (random {l0:.3}, weights before {l1:.3}), guessed {:.0}%",
                        MODES[m], ["reading", "playout"][k], train.len(), 100. * hit);
                    table[m][k] = w;
                }
            }
            let mut s = String::from("//! Generated by `belief fit`: [mode][reading, playout][stage][feature].\nuse crate::policy::Staged;\npub const W: [[Staged; 2]; 8] = [\n");
            for m in 0..8 {
                s += &format!("    [ // {}\n", MODES[m]);
                for w in &table[m] { s += "        [\n";
                    for w in w { s += &format!("            [{}],\n", w.map(|x| format!("{x:.3}")).join(", ").replace("0.000", "0.")); }
                    s += "        ],\n"; }
                s += "    ],\n";
            }
            s += "];\n";
            std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/src/weights.rs"), s).unwrap();
        }
        Some("gain") => for m in modes {
            let r = rules(m);
            let models = [None, Some(1.), Some(0.8), Some(0.6)];
            let data = parallel(opt("rounds", 300), threads, |i| {
                let mut out: Vec<[f64; 4]> = vec![];
                play(&r, sims, greedy, &mut Rng::new((opt("seed", 1) as u64) << 32 | i as u64), |view, seat, hands, _, _, rng| {
                    let pos = view[seat].pos(seat);
                    if pos.history.is_empty() { return; }
                    let mut truth = [0; 3];
                    for q in 1..r.seats { truth[q - 1] = hands[(seat + q) % r.seats]; }
                    out.push(models.map(|e| {
                        let mut mean = |only, k| {
                            let (mut a, mut b) = (0f64, 0f64);
                            for _ in 0..k { let (_, w, p) = pos.weigh(only, e, rng); a += w as f64 * p as f64; b += w as f64; }
                            a / b
                        };
                        (mean(truth, 100) / mean([ALL; 3], 1500)).ln()
                    }));
                });
                out
            });
            let rounds: Vec<_> = data.iter().filter(|x| !x.is_empty()).collect();
            let total: f64 = rounds.iter().map(|x| x.len() as f64).sum();
            print!("{:8}", MODES[m]);
            for k in 0..4 {
                // Decisions of a round belong together: the error is over rounds.
                let mean = rounds.iter().flat_map(|x| x.iter()).map(|x| x[k]).sum::<f64>() / total;
                let var = rounds.iter().map(|x| x.iter().map(|y| y[k] - mean).sum::<f64>().powi(2)).sum::<f64>();
                print!(" | {} {mean:+.3} ±{:.3}", ["simple rule", "trust 1", "trust 0.8", "trust 0.6"][k], 1.96 * var.sqrt() / total);
            }
            println!(" | {total} decisions");
        },
        _ => { eprintln!("belief fit|gain, see the top of src/bin/belief.rs"); std::process::exit(2); }
    }
}
