//! Replays rounds recorded from PlayDrift's own engine and checks that rules,
//! scores and hand evidence agree with it.
use domino_engine::{rules::*, search::{Cfg, Outcome, Search}, tracker::Tracker};

fn nums(s: &str) -> Vec<i32> { if s == "-" { vec![] } else { s.split(',').map(|x| x.parse().unwrap()).collect() } }

#[test]
fn matches_the_site_engine() {
    let (mut checks, mut rounds) = (0, 0);
    let (mut r, mut bones, mut view, mut scores): (Option<Rules>, usize, Option<Tracker>, Vec<i32>) = (None, 0, None, vec![]);
    let mut dealt: Vec<Option<i32>> = vec![];
    let mut name = "";
    let mut expect: Option<(Vec<i32>, usize)> = None; // scores after the pot, checked at the next deal
    for (i, line) in include_str!("engine_games.txt").lines().enumerate() {
        let f: Vec<&str> = line.split(' ').collect();
        let at = format!("{name} line {}", i + 1);
        match f[0] {
            "game" => {
                name = f[1];
                let v: Vec<i32> = f[2..9].iter().map(|x| x.parse().unwrap()).collect();
                let mut teams = [0; 4];
                for (k, t) in nums(f[10]).iter().enumerate() { teams[k] = *t as u8; }
                r = Some(Rules { seats: v[0] as usize, muggins: v[1] == 1, mult: v[2], spin: v[3] == 1, spanish: v[4] == 1,
                                 can_draw: v[5] == 1, limit: v[6], teams });
                bones = f[9].parse().unwrap();
                view = None; expect = None; dealt.clear();
            }
            "T" => {
                let r = r.unwrap();
                let (e, cur, sizes, s) = (nums(f[2]), f[3].parse::<i32>().unwrap(), nums(f[4]), nums(f[5]));
                if let Some((want, _)) = expect.take() { assert_eq!(s, want, "{at}"); rounds += 1; }
                scores = s;
                if view.is_none() {
                    // Only public information is used here: seat 0's own tiles are dealt as unknown.
                    view = Some(Tracker::new(9, r, 0, &vec![bones; r.seats], [0; 4], 12.));
                }
                let v = view.as_ref().unwrap();
                assert_eq!(v.board.ends.map(|x| x as i32).to_vec(), e, "{at}");
                assert_eq!(v.board.score(), f[1].parse::<i32>().unwrap(), "{at}");
                assert_eq!(v.sizes(), sizes.iter().map(|&x| x as usize).collect::<Vec<_>>(), "{at}");
                assert!((0..r.seats as i32).contains(&cur));
                checks += 1;
            }
            "move" => {
                let (seat, t, arm): (usize, usize, i32) = (f[1].parse().unwrap(), f[2].parse().unwrap(), f[3].parse().unwrap());
                let v = view.as_mut().unwrap();
                let r = r.unwrap();
                let arm = arm.max(0) as usize;
                assert!(v.board.fits() >> t & 1 == 1, "{at}");
                let mut b = v.board;
                b.place(t, arm, r.spin);
                let pts = play_points(&b, &r);
                v.play(seat, (t * 4 + arm) as u8, pts);
                for s in 0..r.seats { if r.same_team(s, seat) { scores[s] += pts; } }
            }
            "draw" => {
                let seat = f[1].parse().unwrap();
                // Draws right after a round are the next deal.
                if let Some(v) = view.as_mut() { v.draw(seat, None); } else { dealt.push(None); }
            }
            "stuck" => view.as_mut().unwrap().stuck(f[1].parse().unwrap()),
            "round" => {
                let r = r.unwrap();
                let v = view.take().unwrap();
                let hands: Vec<u32> = f[1].split('/').map(|h| nums(h).iter().fold(0, |m, t| m | 1 << t)).collect();
                for s in 0..r.seats { v.check_evidence(s, hands[s]).unwrap_or_else(|e| panic!("{at}: {e}")); }
                let base = [0; 4];
                let o = Outcome::finish([0; 4], &hands, &r, &base);
                let want = (0..r.seats).map(|s| scores[s] + o.gain[r.teams[s] as usize]).collect();
                expect = Some((want, 0));
            }
            x => panic!("{x}"),
        }
    }
    assert!(checks > 200 && rounds > 5, "{checks} {rounds}");
}

/// Takes the move that empties the hand.
#[test]
fn takes_the_winning_move() {
    let r = Rules { muggins: false, mult: 5, spin: false, spanish: false, can_draw: true, limit: 100, seats: 2, teams: [0, 1, 0, 0] };
    let mut v = Tracker::new(0, r, 1 << 1 | 1 << 27, &[2, 5], [0; 4], 12.);
    v.play(1, 0, 0); // 6|6
    let mut s = Search::new(v.pos(0), Cfg::default(), 1);
    for _ in 0..500 { s.simulate(); }
    assert_eq!(s.ranked()[0].code >> 2, 1);
    assert_eq!(s.sims(), 500);
}
