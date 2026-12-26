//! Random two-player Draw rounds, to check other versions of the rules (experiments/gpu/check.py).
//! trace [rounds=5000]   per line: deck | starter | per turn: seat:move:legal moves:pips the other seat lacks | winner net
use domino_engine::{rules::*, search::Outcome, tracker::Tracker, Rng};

fn main() {
    let rounds: usize = std::env::args().nth(1).map_or(5000, |x| x.parse().unwrap());
    let r = Rules { muggins: false, mult: 5, spin: false, spanish: false, can_draw: true, limit: 100, seats: 2, teams: [0, 1, 0, 0] };
    let mut rng = Rng::new(1);
    let list = |v: &[u8]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
    for _ in 0..rounds {
        let mut deck: Vec<u8> = (0..N as u8).collect();
        rng.shuffle(&mut deck);
        let starter = rng.below(2);
        print!("{}|{starter}|", list(&deck));
        let mut hands = [0, 7].map(|a| deck[a..a + 7].iter().fold(0u32, |m, t| m | 1 << t));
        let mut v = Tracker::new(0, r, hands[0], &[7, 7], [0; 4], 12.);
        let (mut yard, mut seat, mut passes) = (deck[14..].to_vec(), starter, 0);
        while passes < 2 {
            while hands[seat] & v.board.fits() == 0 && !yard.is_empty() {
                let t = yard.pop().unwrap() as usize;
                hands[seat] |= 1 << t;
                v.draw(seat, (seat == 0).then_some(t));
            }
            let (m, k) = v.board.moves(hands[seat], false);
            if k == 0 { v.stuck(seat); passes += 1; } else {
                passes = 0;
                let m: Vec<u8> = m[..k].iter().map(|c| (c >> 2) * 2 + (c & 3) / 2).collect();
                let c = m[rng.below(k)];
                print!("{seat}:{c}:{}:{} ", list(&m), v.public().lacks[1 - seat]);
                hands[seat] &= !(1 << (c / 2));
                v.play(seat, (c / 2) * 4 + (c % 2) * 2, 0);
                if hands[seat] == 0 { break; }
            }
            seat = 1 - seat;
        }
        let o = Outcome::finish([0; 4], &hands, &r, &[0; 4]);
        println!("|{} {}", o.limit_team.unwrap(), o.net(0, &r));
    }
}
