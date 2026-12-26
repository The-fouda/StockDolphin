//! Looks for systematic mistakes of the engine in self-play.
//!
//! review MODE [rounds=300] [sims=1000] [threads=4] [seed=1] [greedy=1: the odd seats just shed pips]
//!   win     shown win chance against what happened
//!   tiles   chance given to "this player holds this tile" against the truth
//!   moves   the best move against the runner-up, both played out from the true position
use domino_engine::{pos::Pool, rules::*, search::{Cfg, Outcome, Search}, tracker::Tracker, Rng};
use std::{collections::BTreeMap, sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Mutex}};

#[derive(Clone)]
struct Table { r: Rules, hands: [u32; 4], yard: Vec<u8>, view: Vec<Tracker>, seat: usize, passes: usize, end: Option<(f64, f64)> }

impl Table {
    fn deal(r: Rules, rng: &mut Rng) -> Self {
        let bones = if r.seats == 4 { 5 } else { 7 };
        let mut yard: Vec<u8> = (0..N as u8).collect();
        rng.shuffle(&mut yard);
        let mut hands = [0u32; 4];
        for s in 0..r.seats { for t in yard.drain(..bones) { hands[s] |= 1 << t; } }
        let view = (0..r.seats).map(|s| Tracker::new(s, r, hands[s], &vec![bones; r.seats], [0; 4], 12.)).collect();
        Table { r, hands, yard, view, seat: rng.below(r.seats), passes: 0, end: None }
    }
    fn gain(&self) -> [i32; 4] { let mut g = [0; 4]; for s in 0..self.r.seats { if self.r.teams[s] as usize == s { g[s] = self.view[0].base[s]; } } g }
    fn finish(&mut self, o: Outcome) { self.end = Some((o.win(0, &self.r) as f64, o.net(0, &self.r) as f64)); }
    /// Draws and passes until somebody can move; the legal moves, none when the round is over.
    fn moves(&mut self) -> Vec<u8> {
        while self.end.is_none() {
            let b = self.view[0].board;
            while self.hands[self.seat] & b.fits() == 0 && self.r.can_draw && !self.yard.is_empty() {
                let t = self.yard.pop().unwrap() as usize;
                self.hands[self.seat] |= 1 << t;
                for v in &mut self.view { v.draw(self.seat, (v.me == self.seat).then_some(t)); }
            }
            let (m, k) = b.moves(self.hands[self.seat], self.r.muggins);
            if k > 0 { self.passes = 0; return m[..k].to_vec(); }
            for v in &mut self.view { v.stuck(self.seat); }
            self.passes += 1;
            if self.passes == self.r.seats { let o = Outcome::finish(self.gain(), &self.hands[..self.r.seats], &self.r, &[0; 4]); self.finish(o); }
            self.seat = (self.seat + 1) % self.r.seats;
        }
        vec![]
    }
    fn play(&mut self, code: u8) {
        let s = self.seat;
        self.hands[s] &= !(1 << (code >> 2));
        let mut b = self.view[0].board;
        b.place((code >> 2) as usize, (code & 3) as usize, self.r.spin);
        let pts = play_points(&b, &self.r);
        for v in &mut self.view { v.play(s, code, pts); }
        let team = self.r.teams[s];
        if pts > 0 && self.gain()[team as usize] >= self.r.limit { let o = Outcome { gain: self.gain(), limit_team: Some(team) }; self.finish(o); }
        else if self.hands[s] == 0 { let o = Outcome::finish(self.gain(), &self.hands[..self.r.seats], &self.r, &[0; 4]); self.finish(o); }
        self.seat = (s + 1) % self.r.seats;
    }
    fn search(&self, sims: u32, rng: &mut Rng) -> Search {
        let mut s = Search::new(self.view[self.seat].pos(self.seat), Cfg::default(), rng.next());
        if !s.solve() { for _ in 0..sims { s.simulate(); } }
        s
    }
    fn choose(&self, m: &[u8], sims: u32, greedy: bool, rng: &mut Rng) -> u8 {
        if m.len() == 1 { return m[0]; }
        if greedy && self.seat % 2 == 1 { return *m.iter().max_by_key(|&&c| sum((c >> 2) as usize)).unwrap(); }
        self.search(sims, rng).ranked()[0].code
    }
    fn play_out(mut self, sims: u32, greedy: bool, rng: &mut Rng) -> (f64, f64) {
        loop {
            let m = self.moves();
            if m.is_empty() { return self.end.unwrap(); }
            let c = self.choose(&m, sims, greedy, rng);
            self.play(c);
        }
    }
}

/// Sums of (predicted, true, squares of the difference), per label. Rounds are the independent units.
type Sums = BTreeMap<String, (f64, f64, f64)>;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str, d: usize| a.iter().find_map(|x| x.strip_prefix(&format!("{k}="))).map_or(d, |v| v.parse().unwrap());
    let (rounds, sims, greedy) = (opt("rounds", 300), opt("sims", 1000) as u32, opt("greedy", 0) == 1);
    let (kind, seats) = match a[0].strip_suffix('4') { Some(k) => (k, 4), None => (&a[0][..], 2) };
    let muggins = kind == "fives" || kind == "threes";
    let r = Rules { muggins, mult: if kind == "threes" { 3 } else { 5 }, spin: muggins, spanish: false, can_draw: kind != "block",
                    limit: if muggins { 150 } else { 100 }, seats, teams: [0, 1, 0, 1] };
    let (next, all) = (AtomicUsize::new(0), Mutex::new(vec![]));
    std::thread::scope(|sc| for _ in 0..opt("threads", 4) { sc.spawn(|| loop {
        let i = next.fetch_add(1, Relaxed);
        if i >= rounds { break; }
        let mut rng = Rng::new((opt("seed", 1) as u64) << 32 | i as u64);
        let mut t = Table::deal(r, &mut rng);
        let mut wins = vec![]; // (label, shown) of the engine's decisions, from the mover's side
        let mut out = Sums::new();
        let mut add = |k: String, p: f64, q: f64| { let e = out.entry(k).or_default(); e.0 += p; e.1 += q; e.2 += 1.; };
        loop {
            let m = t.moves();
            if m.is_empty() { break; }
            let ours = !(greedy && t.seat % 2 == 1);
            let mut code = if m.len() == 1 || !ours { t.choose(&m, sims, greedy, &mut rng) } else { 0 };
            if m.len() > 1 && ours {
                let s = t.search(sims, &mut rng);
                let rows = s.ranked();
                code = rows[0].code;
                let g = t.gain();
                let lead = (g[t.seat % 2] - g[1 - t.seat % 2]).signum();
                let half = (rows[0].win * 5.).min(4.) as i32;
                wins.push((format!("win    {:>2}-{:>3}%", half * 20, half * 20 + 20), t.seat % 2, rows[0].win as f64));
                if r.muggins { wins.push((format!("win    points so far this round: {}", ["behind", "level", "ahead"][(lead + 1) as usize]), t.seat % 2, rows[0].win as f64)); }
                // Reading of the hands.
                let pos = &s.pos;
                if !s.solved() && !pos.history.is_empty() {
                    let (mut pool, mut n) = (Pool::default(), [[0f64; N]; 3]);
                    for _ in 0..1000 { let h = pool.pick(pos, 1, 0.6, &mut rng); for q in 0..seats - 1 { for x in tiles(h[q]) { n[q][x] += 1e-3; } } }
                    for q in 0..seats - 1 { for x in tiles(pos.unseen) {
                        let truth = t.hands[(t.seat + q + 1) % seats] >> x & 1;
                        let k = (n[q][x] * 5.).min(4.) as i32;
                        add(format!("tiles  {:>2}-{:>3}%", k * 20, k * 20 + 20), n[q][x], truth as f64);
                    } }
                }
                // The runner-up instead: gain of the chosen move, as shown and as it turns out.
                if !s.solved() && rng.below(3) == 0 {
                    let (x, y) = (&rows[0], &rows[1]);
                    let sign = if t.seat % 2 == 0 { 1. } else { -1. };
                    let end = |c: u8, rng: &mut Rng| { let mut u = t.clone(); u.play(c); u.play_out(sims / 4, greedy, rng) };
                    let (p, q) = (end(x.code, &mut rng), end(y.code, &mut rng));
                    let (shown, real) = ((x.win - y.win) as f64, sign * (p.0 - q.0));
                    let points = sign * (p.1 - q.1);
                    let tile = |c: u8| (c >> 2) as usize;
                    let pts = |c: u8| { let mut b = pos.board; b.place(tile(c), (c & 3) as usize, r.spin); (play_points(&b, &r), b.open()) };
                    let mut tag = |k: &str| { add(format!("moves  {k}"), shown, real); add(format!("points {k}"), (x.pts - y.pts) as f64, points); };
                    tag("all");
                    tag(match shown { d if d < 0.02 => "shown gap under 2%", d if d < 0.06 => "shown gap 2-6%", _ => "shown gap over 6%" });
                    let size = pos.hand.count_ones();
                    tag(if pos.board.first < 0 { "opening" } else if size > 4 { "5+ tiles" } else if size > 2 { "3-4 tiles" } else { "1-2 tiles" });
                    if tile(x.code) == tile(y.code) { tag("same tile, other side"); } else {
                        if is_double(tile(x.code)) != is_double(tile(y.code)) { tag(if is_double(tile(x.code)) { "double over single" } else { "single over double" }); }
                        let d = sum(tile(x.code)) - sum(tile(y.code));
                        if d.abs() > 2 { tag(if d > 0 { "heavy over light" } else { "light over heavy" }); }
                    }
                    let (px, py) = (pts(x.code), pts(y.code));
                    if px.0 != py.0 { tag(if px.0 > py.0 { "more points now over fewer" } else { "fewer points now over more" }); }
                    for (who, name) in [(1, "next player"), (2, "partner")] {
                        if who == 2 && seats != 4 { continue; }
                        let blocked = |o: u8| o & !pos.public.lacks[who] == 0;
                        if blocked(px.1) != blocked(py.1) { tag(&format!("{} {name}", if blocked(px.1) { "blocks" } else { "does not block" })); }
                    }
                }
            }
            t.play(code);
        }
        let win = t.end.unwrap().0;
        for (k, side, p) in wins { add(k, p, if side == 0 { win } else { 1. - win }); }
        all.lock().unwrap().push(out);
    }); });
    let all = all.into_inner().unwrap();
    let mut total = Sums::new();
    for x in &all { for (k, v) in x { let e = total.entry(k.clone()).or_default(); e.0 += v.0; e.1 += v.1; e.2 += v.2; } }
    println!("== {} rounds={rounds} sims={sims}{}", a[0], if greedy { " against shedders" } else { "" });
    for (k, (p, q, n)) in total {
        let err = |f: &dyn Fn(&(f64, f64, f64)) -> f64| all.iter().filter_map(|x| x.get(&k)).map(|v| f(v).powi(2)).sum::<f64>().sqrt() * 1.96 / n;
        let (p, q) = (p / n, q / n);
        let (scale, unit) = if k.starts_with("points") { (1., "") } else { (100., "%") };
        println!("{k:44} n={n:<6} shown {:6.1}{unit}  true {:6.1}{unit}  true-shown {:+5.1} ±{:.1}", p * scale, q * scale, (q - p) * scale, scale * err(&|v| v.1 - v.0 - (q - p) * v.2));
    }
}
