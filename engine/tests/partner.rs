use domino_engine::{pos::Pos, rules::*, search::{Cfg, Search}, tracker::Tracker};

fn tile(a: u8, b: u8) -> usize { (0..N).find(|&t| (LO[t], HI[t]) == (a.min(b), a.max(b))).unwrap() }

/// Block game, ends 3 (left) and 2 (right). We hold 2|3 and can leave 2-2 or 3-3 with the same hand.
/// The partner (seat 2) passed on 2-2, so 2-2 makes them pass again.
fn position(hand: &[(u8, u8)], partner: usize) -> Pos {
    let r = Rules { muggins: false, mult: 5, spin: false, spanish: false, can_draw: false, limit: 100, seats: 4, teams: [0, 1, 0, 1] };
    let mask = hand.iter().fold(0, |h, &(a, b)| h | 1 << tile(a, b));
    let mut v = Tracker::new(0, r, mask, &[hand.len(), 4, partner, 5], [0; 4], 12.);
    let play = |v: &mut Tracker, seat, a, b| v.play(seat, (tile(a, b) * 4) as u8, 0);
    play(&mut v, 3, 2, 2);
    v.stuck(2);
    play(&mut v, 1, 2, 5);
    play(&mut v, 3, 5, 3);
    assert_eq!((v.board.ends[0], v.board.ends[2]), (3, 2));
    v.pos(0)
}

/// The engine's choice, and the team's win chance after leaving 2-2 and after leaving 3-3.
fn judge(pos: &Pos) -> (u8, f32, f32) {
    let mut s = Search::new(pos.clone(), Cfg::default(), 1);
    for _ in 0..40_000 { s.simulate(); }
    let rows = s.ranked();
    let win = |arm| rows.iter().find(|x| x.code as usize == tile(2, 3) * 4 + arm).unwrap().win;
    (rows[0].code, win(0), win(2))
}
fn leaves(twos: bool) -> u8 { (tile(2, 3) * 4 + if twos { 0 } else { 2 }) as u8 }

/// Our other tiles are heavy and stuck, so the partner has to go out: 3-3 lets them.
/// Without the evidence 2-2 is better, as it blocks the opponents.
#[test]
fn opens_for_the_partner() {
    let pos = position(&[(2, 3), (6, 6), (5, 6)], 1);
    let mut unaware = pos.clone();
    unaware.bans[1].fill(0);
    unaware.public.lacks[2] = 0;
    let (a, b) = (judge(&pos), judge(&unaware));
    println!("partner lacks 2s: 2-2 wins {:.3}, 3-3 wins {:.3}; not known: {:.3}, {:.3}", a.1, a.2, b.1, b.2);
    assert_eq!((a.0, b.0), (leaves(false), leaves(true)));
}

/// After 2-2 we go out with 2|6 unless both opponents cover a 2: worth making the partner pass.
#[test]
fn plays_for_itself_when_that_wins() {
    let (code, twos, threes) = judge(&position(&[(2, 3), (2, 6)], 4));
    println!("strong hand: 2-2 wins {twos:.3}, 3-3 wins {threes:.3}");
    assert_eq!(code, leaves(true));
    assert!(twos > threes + 0.1);
}
