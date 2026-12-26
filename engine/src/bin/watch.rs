//! Follows a recording: `watch frames.raw width height`, raw grey frames one after another.
//! ffmpeg -i video.mp4 -vf fps=4,format=gray -f rawvideo frames.raw
use domino_engine::{follow::{Event, Follower}, rules::{tiles, HI, LO}, screen::Frame};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&a[1]).unwrap();
    let (w, h): (usize, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let (mut f, mut read, mut known, start) = (Follower::default(), 0, 0, std::time::Instant::now());
    let name = |t: usize| format!("{}|{}", HI[t], LO[t]);
    for (i, px) in data.chunks_exact(w * h).enumerate() {
        let t = Frame { w, h, px }.read();
        read += t.is_some() as usize;
        if !f.see(t) { continue; }
        let r = f.round.as_ref().unwrap();
        if r.events.len() < known || r.events.is_empty() {
            known = 0;
            println!("{:4} ROUND our turn {} hand {:?} table {:?}", i + 1, r.our_turn, tiles(r.hand).map(name).collect::<Vec<_>>(), r.chain);
        }
        for e in &r.events[known..] {
            let what = match e {
                Event::Play { ours, tile, right } => format!("{} {} {}", if *ours { "WE play  " } else { "they play" }, name(*tile), if *right { "right" } else { "left" }),
                Event::Draw(Some(t)) => format!("WE draw   {}", name(*t)),
                Event::Draw(None) => "they draw".into(),
            };
            println!("{:4}   {what}", i + 1);
        }
        known = r.events.len();
        println!("{:4}       hand {} opp {} yard {} next {}", i + 1, r.hand.count_ones(), r.opponent, r.yard(), if r.our_turn { "us" } else { "them" });
    }
    println!("read {read} of {} in {:?}", data.len() / w / h, start.elapsed());
}
