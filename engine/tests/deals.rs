//! Dealing the hidden tiles: every possible deal must be equally likely before play is read.
use domino_engine::{pos::Pool, rules::*, tracker::Tracker, Rng};

fn tile(a: u8, b: u8) -> usize { (0..N).find(|&t| (LO[t], HI[t]) == (a.min(b), a.max(b))).unwrap() }
fn rules(seats: usize, can_draw: bool) -> Rules {
    Rules { muggins: false, mult: 5, spin: false, spanish: false, can_draw, limit: 100, seats, teams: [0, 1, 0, 1] }
}

#[test]
fn passes_of_one_player_tell_about_the_others() {
    // Unseen: 6-6, 0-1, 0-2. Seat 2 has no 6, so 6-6 is with seat 1 in 2 of the 4 possible deals.
    let hidden = 1 << tile(6, 6) | 1 << tile(0, 1) | 1 << tile(0, 2);
    let mut v = Tracker::new(0, rules(4, false), ALL & !hidden, &[25, 1, 1, 0], [0; 4], 12.);
    v.board.first = tile(6, 5) as i8;
    v.board.ends[0] = 6;
    v.stuck(2);
    let (pos, mut pool, mut rng) = (v.pos(0), Pool::default(), Rng::new(1));
    let hits = (0..20_000).filter(|_| pool.pick(&pos, 1, 0.6, &mut rng)[0] == 1 << tile(6, 6)).count();
    assert!((9_300..10_700).contains(&hits), "{hits}");
}

#[test]
fn a_played_tile_may_have_been_drawn() {
    // Seat 1 is dealt one tile, cannot follow 6-6, draws two and plays 6-5, then plays 5-4.
    // 5-4 was the dealt tile or the first drawn one, and what is left never fits a 6.
    let mut v = Tracker::new(0, rules(2, true), 1 << tile(6, 6) | 1 << tile(6, 0), &[2, 1], [0; 4], 12.);
    v.play(0, tile(6, 6) as u8 * 4, 0);
    v.draw(1, None);
    v.draw(1, None);
    v.play(1, tile(6, 5) as u8 * 4, 0);
    v.play(0, tile(6, 0) as u8 * 4 + 2, 0);
    v.play(1, tile(5, 4) as u8 * 4, 0);
    let (pos, mut pool, mut rng) = (v.pos(0), Pool::default(), Rng::new(1));
    for _ in 0..2_000 {
        let h = pool.pick(&pos, 1, 0.6, &mut rng)[0];
        assert_eq!(h.count_ones(), 1);
        assert_eq!(h & PIP[6], 0);
    }
}

#[test]
fn a_forced_opening_rules_out_higher_tiles() {
    let mut v = Tracker::new(0, rules(2, true), 0b1111 << 1, &[4, 7], [0; 4], 12.);
    v.open_highest = true;
    v.play(1, tile(2, 2) as u8 * 4, 0);
    let (pos, mut pool, mut rng) = (v.pos(0), Pool::default(), Rng::new(1));
    let higher = tiles(ALL).filter(|&t| rank(t) > rank(tile(2, 2))).fold(0, |m, t| m | 1 << t);
    let wrong = (0..5_000).filter(|_| pool.pick(&pos, 4, 0.6, &mut rng)[0] & higher != 0).count();
    assert!(wrong < 50, "{wrong}");
}
