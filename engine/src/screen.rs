//! Reads the table of "Domino online" (App Store id 1542989864) in Draw mode from a grey
//! picture of the whole iPhone screen. Positions are fractions of the screen size.
use crate::rules::{HI, LO, N};

pub struct Frame<'a> { pub w: usize, pub h: usize, pub px: &'a [u8] }

/// What one picture shows. Everything in it has passed the checks in `read`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub hand: u32,
    /// The tiles on the table from one end to the other, as they touch.
    pub chain: Vec<(u8, u8)>,
    pub opponent: u8,
    /// None if a tile at the first end of `chain` is half hidden behind the yard counter.
    pub yard: Option<u8>,
    pub our_turn: bool,
}

/// Tile id of two pips.
pub fn tile(a: u8, b: u8) -> usize { (0..N).find(|&t| (LO[t], HI[t]) == (a.min(b), a.max(b))).unwrap() }

#[derive(Clone, Copy, Debug)]
struct Rect { x: usize, y: usize, w: usize, h: usize }

#[derive(Clone, Copy, Debug)]
struct Found { r: Rect, lying: bool, a: u8, b: u8 } // a: left or top half

impl Found {
    fn halves(&self) -> [(f32, f32, u8); 2] {
        let (x, y, w, h) = (self.r.x as f32, self.r.y as f32, self.r.w as f32, self.r.h as f32);
        if self.lying { [(x + w * 0.25, y + h / 2., self.a), (x + w * 0.75, y + h / 2., self.b)] }
        else { [(x + w / 2., y + h * 0.25, self.a), (x + w / 2., y + h * 0.75, self.b)] }
    }
    fn half(&self) -> f32 { self.r.w.max(self.r.h) as f32 / 2. }
}

impl Frame<'_> {
    fn area(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        let (w, h) = (self.w as f32, self.h as f32);
        let (x, y) = ((x0 * w) as usize, (y0 * h) as usize);
        Rect { x, y, w: (x1 * w) as usize - x, h: (y1 * h) as usize - y }
    }
    fn at(&self, x: usize, y: usize) -> u8 { self.px[y * self.w + x] }
    fn mean(&self, r: Rect) -> f32 {
        let mut sum = 0u32;
        for y in r.y..r.y + r.h { for x in r.x..r.x + r.w { sum += self.at(x, y) as u32; } }
        sum as f32 / (r.w * r.h).max(1) as f32
    }

    /// Bounding boxes and sizes of the connected areas brighter than `over`.
    fn blobs(&self, area: Rect, over: u8) -> Vec<(Rect, usize)> {
        let mut seen = vec![false; area.w * area.h];
        let (mut out, mut stack) = (vec![], vec![]);
        for start in 0..seen.len() {
            if seen[start] || self.at(area.x + start % area.w, area.y + start / area.w) <= over { continue; }
            seen[start] = true;
            stack.push(start);
            let (mut x0, mut y0, mut x1, mut y1, mut n) = (area.w, area.h, 0, 0, 0);
            while let Some(i) = stack.pop() {
                let (x, y) = (i % area.w, i / area.w);
                (x0, y0, x1, y1, n) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y), n + 1);
                let mut go = |j: usize| if !seen[j] && self.at(area.x + j % area.w, area.y + j / area.w) > over { seen[j] = true; stack.push(j); };
                if x > 0 { go(i - 1); }
                if x + 1 < area.w { go(i + 1); }
                if y > 0 { go(i - area.w); }
                if y + 1 < area.h { go(i + area.w); }
            }
            out.push((Rect { x: area.x + x0, y: area.y + y0, w: x1 - x0 + 1, h: y1 - y0 + 1 }, n));
        }
        out
    }

    /// The tile that fills this box, if it is one.
    fn tile_in(&self, r: Rect, filled: usize) -> Option<Found> {
        let lying = r.w > r.h;
        let (long, short) = (r.w.max(r.h) as f32, r.w.min(r.h) as f32);
        if !(1.8..2.25).contains(&(long / short)) || !(0.05..0.16).contains(&(short / self.w as f32)) { return None; }
        if (filled as f32) < 0.6 * long * short { return None; }
        let dot = ((short / 16.) as usize).max(1);
        // Brightness around a point given along and across the tile.
        let look = |along: f32, across: f32| {
            let (dx, dy) = if lying { (along * long, across * short) } else { (across * short, along * long) };
            self.mean(Rect { x: r.x + dx as usize - dot, y: r.y + dy as usize - dot, w: 2 * dot + 1, h: 2 * dot + 1 })
        };
        // Between the pips every tile is plain.
        let white = (look(0.125, 0.375) + look(0.875, 0.375) + look(0.125, 0.625) + look(0.875, 0.625)) / 4.;
        let mut pips = [0u8; 2];
        for (half, pip) in pips.iter_mut().enumerate() {
            let mut dark = 0u16;
            for i in 0..9 {
                let v = look((half as f32 + [0.25, 0.5, 0.75][i / 3]) / 2., [0.25, 0.5, 0.75][i % 3]) / white;
                if v < 0.62 { dark |= 1 << i; } else if v < 0.72 { return None; }
            }
            *pip = match dark {
                0 => 0,
                0b000_010_000 => 1,
                0b100_000_001 | 0b001_000_100 => 2,
                0b100_010_001 | 0b001_010_100 => 3,
                0b101_000_101 => 4,
                0b101_010_101 => 5,
                0b101_101_101 | 0b111_000_111 => 6,
                _ => return None,
            };
        }
        Some(Found { r, lying, a: pips[0], b: pips[1] })
    }

    /// Neighbours can melt together at one brightness and tiles can break at another: try several.
    fn tiles(&self, area: Rect, levels: &[u8]) -> Vec<Found> {
        let mut out: Vec<Found> = vec![];
        for &level in levels {
            for (r, n) in self.blobs(area, level) {
                let (cx, cy) = (r.x + r.w / 2, r.y + r.h / 2);
                let known = |f: &Found| (f.r.x..f.r.x + f.r.w).contains(&cx) && (f.r.y..f.r.y + f.r.h).contains(&cy);
                if out.iter().any(known) { continue; }
                if let Some(f) = self.tile_in(r, n) { out.push(f); }
            }
        }
        out
    }

    /// Splits areas where touching tiles have no visible gap: all tiles on the table have one
    /// size, and there is always one in a corner of such an area.
    fn split(&self, area: Rect, found: &mut Vec<Found>) {
        // The size at the level of the areas below: at brighter levels tiles look smaller.
        let sizes: Vec<_> = self.blobs(area, 190).into_iter().filter(|&(r, n)| self.tile_in(r, n).is_some()).map(|(r, _)| (r.w.max(r.h), r.w.min(r.h))).collect();
        let Some((long, short)) = sizes.into_iter().max() else { return };
        let slack = long / 12 + 1;
        for (r, n) in self.blobs(area, 190) {
            if n < long * short * 5 / 4 || r.w * r.h > 12 * long * short { continue; }
            let mut open = true;
            while open {
                open = false;
                for k in 0..8 {
                    let (w, h) = if k < 4 { (long, short) } else { (short, long) };
                    if w > r.w || h > r.h { continue; }
                    let at = Rect { x: if k & 1 == 0 { r.x } else { r.x + r.w - w }, y: if k & 2 == 0 { r.y } else { r.y + r.h - h }, w, h };
                    let overlaps = |f: &Found| f.r.x + slack < at.x + w && at.x + slack < f.r.x + f.r.w && f.r.y + slack < at.y + h && at.y + slack < f.r.y + f.r.h;
                    if found.iter().any(overlaps) { continue; }
                    let filled = (at.y..at.y + h).map(|y| (at.x..at.x + w).filter(|&x| self.at(x, y) > 190).count()).sum();
                    if let Some(f) = self.tile_in(at, filled) { found.push(f); open = true; }
                }
            }
        }
    }

    fn number(&self, area: Rect) -> Option<u8> {
        let mut digits: Vec<_> = self.blobs(area, 140).into_iter().map(|x| x.0)
            .filter(|r| r.h * 200 >= self.h * 2 && r.w * 2 >= r.h).collect();
        digits.sort_by_key(|r| r.x);
        if digits.is_empty() || digits.len() > 2 { return None; }
        digits.iter().try_fold(0, |n, &r| Some(n * 10 + self.digit(r)?))
    }
    fn digit(&self, r: Rect) -> Option<u8> {
        if r.w > r.h { return None; }
        let mut shape = [0f32; 140];
        for (i, s) in shape.iter_mut().enumerate() {
            // Area average, so that it works at any resolution.
            let (x, y) = (i % 10, i / 10);
            let (x0, x1) = (x as f32 * r.w as f32 / 10., (x + 1) as f32 * r.w as f32 / 10.);
            let (y0, y1) = (y as f32 * r.h as f32 / 14., (y + 1) as f32 * r.h as f32 / 14.);
            let (mut sum, mut weight) = (0., 0.);
            for py in y0 as usize..(y1.ceil() as usize).min(r.h) {
                for px in x0 as usize..(x1.ceil() as usize).min(r.w) {
                    let part = (x1.min(px as f32 + 1.) - x0.max(px as f32)) * (y1.min(py as f32 + 1.) - y0.max(py as f32));
                    sum += part * self.at(r.x + px, r.y + py) as f32;
                    weight += part;
                }
            }
            *s = sum / weight;
        }
        let mut off: Vec<(f32, u8)> = (0..10).map(|d| {
            (DIGITS[d].iter().zip(&shape).map(|(&a, b)| (a as f32 - b).abs()).sum::<f32>() / 140., d as u8)
        }).collect();
        off.sort_by(|a, b| a.0.total_cmp(&b.0));
        (off[0].0 < 45. && off[0].0 * 1.2 < off[1].0).then_some(off[0].1)
    }

    /// The table, or None when this picture is no Draw table or something is moving or covered.
    pub fn read(&self) -> Option<Table> {
        if self.w < 300 || self.h * 10 < self.w * 18 || self.px.len() != self.w * self.h { return None; }
        let mut hand = 0u32;
        let held = self.tiles(self.area(0., 0.835, 1., 0.98), &[60, 80, 150, 190]);
        for f in &held {
            let t = 1 << tile(f.a, f.b);
            if f.lying || hand & t != 0 { return None; }
            hand |= t;
        }
        let board = self.area(0.01, 0.235, 0.99, 0.79);
        let counter = self.area(0., 0.2, 0.125, 0.287); // the yard counter lies over the table
        let behind = |r: &Rect| r.x < counter.x + counter.w && r.y < counter.y + counter.h;
        let mut lain = self.tiles(board, &[225, 215, 205, 190, 175, 160, 145]);
        self.split(board, &mut lain);
        lain.retain(|f| !behind(&f.r));
        let mut covered = false;
        // Anything else that is white is a tile on the move, a message or a window.
        let one = lain.first().map_or(0.0043 * (self.w * self.w) as f32 * 2., |f| f.half() * f.half());
        for (r, n) in self.blobs(board, 190) {
            let (cx, cy) = (r.x + r.w / 2, r.y + r.h / 2);
            let inside = |f: &Found| (f.r.x..=f.r.x + f.r.w).contains(&cx) && (f.r.y..=f.r.y + f.r.h).contains(&cy);
            let covers = lain.iter().filter(|f| f.r.x + 3 >= r.x && f.r.y + 3 >= r.y && f.r.x + f.r.w <= r.x + r.w + 3 && f.r.y + f.r.h <= r.y + r.h + 3).count();
            let expected = 2.1 * one * covers as f32;
            if behind(&r) { covered |= r.y + r.h > counter.y + counter.h && n as f32 > 0.3 * one; continue; }
            if !lain.iter().any(inside) && n as f32 > expected + 0.3 * one { return None; }
        }
        let mut chain = path(&lain)?;
        if covered {
            // The hidden tile continues the end that is nearest to the counter.
            let near = |end: Option<&(u8, u8)>| end.and_then(|&(a, b)| lain.iter().find(|f| tile(f.a, f.b) == tile(a, b))).map_or(usize::MAX, |f| f.r.x + f.r.y);
            if near(chain.last()) < near(chain.first()) { chain = chain.into_iter().rev().map(|(a, b)| (b, a)).collect(); }
        }
        let on = lain.iter().fold(0u32, |m, f| m | 1 << tile(f.a, f.b));
        if on.count_ones() as usize != lain.len() || on & hand != 0 { return None; }
        let hidden = 28u8.checked_sub((lain.len() + held.len()) as u8)?;
        let opponent = self.number(self.area(0.512, 0.168, 0.585, 0.192));
        let yard = self.number(self.area(0.035, 0.256, 0.115, 0.285));
        // One counter may be covered; two have to agree with the tiles we see.
        let (opponent, yard) = match (opponent, yard) {
            (Some(o), _) if covered => (o, None),
            _ if covered => return None,
            (Some(o), Some(y)) if o + y == hidden => (o, Some(y)),
            (Some(o), None) if o <= hidden => (o, Some(hidden - o)),
            (None, Some(y)) if y <= hidden => (hidden - y, Some(y)),
            _ => return None,
        };
        if yard > Some(14) { return None; }
        Some(Table { hand, chain, opponent, yard, our_turn: self.mean(self.area(0.49, 0.816, 0.55, 0.819)) > 75. })
    }
}

/// Orders the tiles by who touches whom; None unless they form one line with matching pips.
fn path(tiles: &[Found]) -> Option<Vec<(u8, u8)>> {
    if tiles.is_empty() { return Some(vec![]); }
    let n = tiles.len();
    // Per tile: neighbour, and which of our halves touches it.
    let mut links: Vec<Vec<(usize, usize)>> = vec![vec![]; n];
    for i in 0..n {
        for j in i + 1..n {
            let reach = 1.3 * tiles[i].half().max(tiles[j].half());
            let mut best: Option<(f32, usize, usize)> = None;
            for (a, p) in tiles[i].halves().iter().enumerate() {
                for (b, q) in tiles[j].halves().iter().enumerate() {
                    let d = (p.0 - q.0).hypot(p.1 - q.1);
                    if d < reach && p.2 == q.2 && best.is_none_or(|x| d < x.0) { best = Some((d, a, b)); }
                }
            }
            if let Some((_, a, b)) = best { links[i].push((j, a)); links[j].push((i, b)); }
        }
    }
    let single = |i: usize| tiles[i].a != tiles[i].b;
    if (0..n).any(|i| links[i].len() > 2 || (links[i].len() == 2 && single(i) && links[i][0].1 == links[i][1].1)) { return None; }
    let mut at = (0..n).find(|&i| links[i].len() < 2)?;
    let (mut from, mut out) = (usize::MAX, vec![]);
    loop {
        let t = &tiles[at];
        let (a, b) = (t.a, t.b);
        let next = links[at].iter().find(|x| x.0 != from);
        // The half towards the next tile comes second; at the end, the half towards the last one first.
        let forward = match (next, links[at].iter().find(|x| x.0 == from)) {
            (Some(x), _) => x.1 == 1,
            (None, Some(x)) => x.1 == 0,
            (None, None) => true,
        };
        out.push(if forward { (a, b) } else { (b, a) });
        let Some(&(to, _)) = next else { break };
        from = at;
        at = to;
        if out.len() > n { return None; }
    }
    (out.len() == n && out.windows(2).all(|x| x[0].1 == x[1].0)).then_some(out)
}

/// For tests: what a digit looks like, 10 x 14.
pub fn digit_shape(d: u8) -> &'static [u8; 140] { &DIGITS[d as usize] }

/// Mean pictures of the counters' digits, 10 x 14.
static DIGITS: [[u8; 140]; 10] = [
    [30, 69, 135, 192, 210, 207, 188, 118, 56, 23, 64, 125, 190, 224, 231, 229, 222, 182, 113, 53, 113, 188, 241, 248, 242, 244, 250, 238, 177, 96, 168, 222, 240, 184, 117, 129, 192, 248, 218, 153, 192, 230, 238, 159, 75, 92, 174, 248, 228, 176, 214, 237, 235, 137, 48, 69, 158, 247, 236, 202, 222, 242, 234, 131, 44, 66, 156, 246, 241, 216, 222, 242, 233, 130, 43, 66, 154, 245, 242, 216, 219, 242, 234, 133, 44, 67, 156, 246, 238, 202, 208, 239, 237, 147, 62, 80, 164, 247, 232, 182, 184, 230, 239, 169, 101, 113, 178, 246, 220, 162, 120, 194, 243, 241, 225, 226, 240, 240, 182, 114, 72, 138, 208, 238, 237, 236, 232, 192, 122, 69, 44, 96, 167, 216, 226, 224, 208, 144, 84, 37],
    [22, 30, 56, 125, 181, 204, 158, 79, 38, 22, 70, 109, 150, 193, 222, 228, 181, 88, 39, 21, 142, 184, 224, 239, 249, 244, 198, 96, 41, 20, 203, 227, 246, 246, 251, 240, 194, 96, 43, 23, 151, 153, 165, 198, 242, 242, 195, 94, 44, 25, 78, 78, 98, 172, 241, 247, 197, 93, 44, 26, 30, 36, 68, 166, 240, 247, 198, 93, 44, 26, 26, 35, 68, 167, 240, 246, 196, 92, 44, 26, 24, 32, 68, 167, 240, 247, 197, 90, 39, 20, 42, 53, 88, 177, 241, 246, 201, 104, 54, 34, 103, 125, 158, 211, 247, 248, 221, 165, 124, 102, 207, 223, 240, 246, 252, 253, 248, 240, 225, 211, 219, 229, 238, 236, 236, 233, 233, 237, 228, 218, 188, 193, 197, 193, 194, 188, 190, 196, 190, 181],
    [27, 62, 107, 184, 206, 210, 204, 140, 84, 29, 64, 128, 181, 225, 234, 235, 234, 200, 151, 86, 115, 186, 234, 237, 230, 230, 248, 239, 197, 139, 166, 218, 239, 171, 118, 118, 206, 244, 223, 182, 107, 160, 181, 113, 66, 75, 189, 238, 222, 184, 52, 87, 101, 62, 56, 96, 199, 238, 214, 170, 25, 28, 29, 29, 86, 167, 243, 244, 200, 140, 30, 27, 40, 105, 180, 226, 246, 192, 136, 62, 38, 66, 108, 178, 225, 230, 197, 118, 68, 26, 73, 135, 189, 235, 239, 218, 150, 82, 57, 48, 158, 203, 234, 251, 246, 231, 191, 159, 138, 121, 205, 236, 254, 252, 250, 248, 246, 242, 218, 189, 188, 216, 232, 232, 230, 230, 232, 230, 206, 175, 145, 169, 184, 186, 182, 182, 183, 184, 162, 132],
    [38, 79, 136, 207, 212, 210, 203, 155, 101, 49, 83, 151, 200, 234, 235, 233, 231, 209, 164, 95, 137, 205, 243, 239, 231, 234, 247, 248, 212, 145, 167, 208, 216, 138, 99, 120, 200, 248, 229, 179, 102, 126, 131, 95, 95, 134, 214, 250, 222, 164, 50, 54, 63, 101, 143, 184, 239, 243, 199, 129, 33, 38, 74, 178, 224, 242, 252, 219, 155, 77, 39, 44, 69, 146, 195, 222, 245, 238, 200, 133, 87, 90, 87, 83, 106, 144, 207, 248, 231, 192, 173, 176, 161, 90, 77, 106, 181, 245, 242, 217, 212, 229, 224, 161, 131, 145, 202, 248, 241, 211, 164, 217, 246, 239, 226, 228, 246, 247, 216, 160, 104, 160, 199, 220, 221, 222, 222, 204, 164, 110, 62, 92, 127, 170, 185, 186, 173, 138, 101, 71],
    [30, 32, 34, 72, 155, 206, 223, 186, 96, 39, 28, 35, 46, 121, 197, 230, 238, 200, 106, 40, 31, 36, 72, 174, 234, 252, 252, 214, 116, 42, 37, 58, 124, 219, 244, 250, 253, 209, 114, 45, 44, 92, 172, 226, 228, 238, 254, 210, 113, 44, 54, 143, 212, 201, 186, 214, 255, 211, 113, 40, 118, 200, 216, 131, 130, 190, 255, 212, 114, 39, 165, 222, 209, 126, 140, 198, 254, 220, 141, 71, 208, 239, 228, 189, 204, 232, 252, 239, 199, 158, 216, 238, 246, 242, 245, 248, 252, 249, 236, 213, 182, 209, 217, 218, 231, 244, 252, 248, 224, 188, 78, 99, 99, 95, 152, 208, 254, 230, 163, 92, 40, 52, 51, 49, 116, 190, 250, 212, 127, 55, 21, 26, 26, 26, 89, 161, 226, 184, 101, 37],
    [121, 170, 203, 200, 196, 196, 196, 200, 172, 112, 154, 207, 237, 238, 237, 237, 237, 239, 210, 144, 177, 227, 251, 244, 230, 224, 224, 229, 206, 142, 192, 233, 238, 193, 146, 124, 124, 126, 106, 74, 199, 238, 237, 188, 145, 141, 142, 113, 72, 44, 207, 243, 244, 215, 201, 228, 224, 185, 124, 64, 217, 247, 252, 249, 248, 250, 250, 249, 216, 145, 156, 182, 191, 175, 158, 178, 221, 251, 240, 218, 88, 104, 114, 73, 46, 92, 167, 243, 246, 237, 152, 171, 163, 100, 59, 106, 173, 245, 246, 236, 205, 231, 225, 175, 142, 172, 209, 252, 240, 208, 179, 225, 248, 245, 240, 244, 248, 242, 206, 144, 111, 158, 208, 227, 232, 234, 223, 195, 143, 84, 62, 83, 131, 165, 177, 179, 157, 116, 70, 56],
    [35, 69, 120, 184, 199, 202, 194, 139, 78, 27, 62, 119, 179, 220, 224, 226, 224, 192, 138, 72, 104, 174, 230, 249, 238, 236, 244, 239, 190, 121, 164, 217, 244, 196, 121, 110, 164, 227, 193, 134, 191, 230, 243, 180, 113, 112, 161, 186, 145, 92, 210, 237, 240, 179, 142, 159, 186, 155, 105, 55, 218, 242, 248, 230, 226, 232, 238, 220, 179, 120, 219, 243, 250, 229, 204, 204, 228, 239, 210, 171, 212, 239, 245, 196, 126, 116, 175, 245, 237, 214, 200, 235, 242, 172, 85, 78, 148, 241, 239, 217, 180, 224, 242, 179, 106, 101, 162, 243, 235, 204, 131, 190, 236, 236, 218, 219, 240, 244, 207, 154, 79, 131, 190, 222, 226, 229, 230, 203, 151, 93, 44, 84, 136, 190, 210, 212, 199, 150, 94, 50],
    [149, 174, 188, 187, 186, 183, 187, 196, 173, 160, 187, 216, 230, 229, 228, 226, 229, 235, 213, 201, 197, 223, 236, 234, 235, 238, 245, 253, 230, 216, 121, 139, 150, 147, 145, 197, 221, 246, 209, 176, 69, 76, 85, 92, 93, 194, 220, 231, 175, 122, 31, 35, 43, 69, 87, 223, 229, 204, 126, 60, 18, 26, 35, 94, 146, 253, 234, 175, 89, 35, 21, 31, 54, 141, 210, 251, 220, 137, 61, 20, 24, 39, 91, 179, 244, 230, 188, 98, 48, 25, 29, 52, 125, 201, 253, 218, 164, 71, 39, 29, 33, 68, 156, 216, 254, 215, 152, 56, 32, 29, 44, 94, 198, 234, 254, 211, 145, 52, 30, 28, 42, 96, 193, 223, 233, 193, 134, 53, 30, 28, 39, 81, 154, 174, 179, 146, 105, 47, 31, 30],
    [41, 87, 144, 206, 213, 211, 200, 139, 80, 31, 92, 158, 202, 231, 231, 231, 230, 198, 144, 70, 144, 210, 244, 237, 221, 226, 246, 240, 196, 114, 189, 229, 236, 169, 104, 110, 184, 246, 226, 162, 187, 232, 244, 192, 134, 134, 196, 242, 209, 137, 162, 223, 249, 232, 202, 198, 226, 235, 177, 95, 103, 184, 237, 251, 246, 246, 250, 219, 145, 61, 125, 194, 236, 246, 249, 252, 254, 238, 193, 110, 177, 219, 230, 191, 186, 206, 245, 250, 222, 164, 216, 230, 214, 119, 96, 126, 207, 249, 231, 185, 224, 239, 225, 127, 94, 118, 201, 249, 230, 176, 186, 227, 243, 202, 176, 187, 234, 238, 198, 125, 125, 180, 216, 218, 209, 210, 221, 194, 144, 81, 73, 116, 162, 194, 193, 188, 176, 134, 88, 50],
    [37, 77, 137, 200, 216, 217, 201, 127, 63, 21, 77, 150, 198, 228, 232, 233, 230, 189, 127, 54, 128, 206, 245, 245, 233, 234, 247, 236, 189, 104, 180, 229, 242, 176, 113, 117, 184, 245, 226, 161, 191, 233, 242, 162, 83, 90, 176, 247, 232, 184, 190, 235, 242, 172, 94, 100, 188, 247, 237, 201, 150, 221, 249, 233, 221, 222, 236, 250, 240, 211, 106, 175, 226, 241, 237, 231, 230, 249, 240, 210, 34, 85, 152, 209, 190, 178, 189, 248, 239, 196, 31, 78, 127, 143, 109, 115, 166, 245, 233, 175, 50, 110, 142, 139, 108, 118, 171, 242, 220, 151, 123, 197, 237, 229, 216, 223, 248, 240, 181, 99, 79, 143, 205, 232, 232, 234, 238, 185, 115, 57, 57, 102, 159, 209, 218, 217, 204, 127, 73, 31],
];
