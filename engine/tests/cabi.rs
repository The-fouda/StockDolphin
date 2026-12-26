//! The C interface (src/wasm.rs) as the iPhone app uses it: two-player Draw.
//! One test function, because the interface holds one global search.
use domino_engine::{rules::*, wasm::*, Rng};

fn send(bytes: &[u8], seed: u32) -> i32 {
    unsafe { std::slice::from_raw_parts_mut(input(), 1024)[..bytes.len()].copy_from_slice(bytes) };
    load(bytes.len(), seed)
}
fn rows() -> Vec<f64> {
    let r = results();
    unsafe { let n = *r as usize; std::slice::from_raw_parts(r, 5 + 5 * n).to_vec() }
}
fn encode(hand: u32, unseen: u32, events: &[u8]) -> Vec<u8> {
    let mut b = vec![2, 2, 0, 8, 5, (events.len() / 2) as u8, 100, 0, 0, 1, 0, 0];
    b.extend([0; 16]);
    b.extend(hand.to_le_bytes());
    b.extend(unseen.to_le_bytes());
    b.extend([255; 5]);
    b.extend([0; 8]);
    b.extend([7, 0, 0]);
    b.extend([0; 7]);
    b.extend(events);
    b
}

/// Plays a random round and returns every position in which we had a choice.
fn round(rng: &mut Rng) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut deck: Vec<u8> = (0..N as u8).collect();
    rng.shuffle(&mut deck);
    let mask = |v: &[u8]| v.iter().fold(0u32, |m, &t| m | 1 << t);
    let mut hands = [mask(&deck[..7]), mask(&deck[7..14])];
    let mut yard = deck[14..].to_vec();
    let (mut b, mut seat, mut passes) = (Board::default(), rng.below(2), 0);
    let (mut events, mut out) = (vec![], vec![]);
    while hands[0] != 0 && hands[1] != 0 && passes < 2 {
        let (m, n) = b.moves(hands[seat], false);
        if n > 0 {
            if seat == 0 { out.push((encode(hands[0], hands[1] | mask(&yard), &events), m[..n].to_vec())); }
            let code = m[rng.below(n)];
            b.place((code >> 2) as usize, (code & 3) as usize, false);
            hands[seat] &= !(1 << (code >> 2));
            events.extend([seat as u8, code]);
            (seat, passes) = (1 - seat, 0);
        } else if let Some(t) = yard.pop() {
            hands[seat] |= 1 << t;
            events.extend([4 + seat as u8, if seat == 0 { t } else { 0 }]);
        } else {
            events.extend([8 + seat as u8, 0]);
            (seat, passes) = (1 - seat, passes + 1);
        }
    }
    out
}

#[test]
fn c_interface() {
    let mut rng = Rng::new(7);
    let positions: Vec<_> = (0..40).flat_map(|_| round(&mut rng)).collect();
    let mut exact = 0;
    for (i, (bytes, legal)) in positions.iter().enumerate() {
        assert_eq!(send(bytes, i as u32), 0);
        exact += (rows()[1] > 0.) as usize; // solved before any simulation
        think(200);
        let r = rows();
        assert!(r[1] >= 200. && (0. ..=r[1]).contains(&r[2]));
        let mut codes: Vec<u8> = r[5..].chunks(5).map(|x| x[0] as u8).collect();
        assert!(r[5..].chunks(5).all(|x| x[1] > 0. && (0. ..=x[1]).contains(&x[2])));
        let mut legal = legal.clone();
        codes.sort();
        legal.sort();
        assert_eq!(codes, legal);
    }
    assert!(exact > 0);

    // Damaged input is rejected or searched, never a crash.
    let mut rejected = 0;
    for i in 0..30_000 {
        let mut b = positions[rng.below(positions.len())].0.clone();
        for _ in 0..1 + rng.below(3) {
            let at = rng.below(b.len());
            b[at] = if rng.below(2) == 0 { rng.next() as u8 } else { b[at] ^ 1 << rng.below(8) };
        }
        if rng.below(10) == 0 { b.truncate(rng.below(b.len())); }
        if send(&b, i) != 0 { rejected += 1; assert_eq!(rows()[..5], [0.; 5]); }
        think(3);
        results();
    }
    assert!(rejected > 1000 && rejected < 30_000);
    assert_eq!(load(5000, 0), 1);
    assert_eq!(load(0, 0), 1);
    think(10);
    assert_eq!(rows(), [0.; 5]);
}
