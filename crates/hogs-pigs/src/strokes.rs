//! Hairs: wide at the root, thin at the tip.

/// In fine points.
#[derive(Debug, Clone, Copy)]
pub struct Hair {
    pub at: [f32; 2],
    pub length: f32,
    pub width: f32,
    pub angle: f32,
    pub bend: f32,
    pub colour: [f32; 3],
    pub solid: f32,
    pub light: f32,
}

pub fn draw(picture: &mut [[f32; 3]], [wide, high]: [usize; 2], hair: &Hair) {
    let (long, half) = (hair.length * 0.5, hair.width * 0.5);
    let (sin, cos) = hair.angle.sin_cos();
    let reach = (long * long + (half + hair.bend.abs()).powi(2)).sqrt() + 2.0;
    if reach.is_nan() || reach >= 2000.0 {
        return;
    }
    let [x0, y0] = hair.at;
    let first = |at: f32| (at - reach).floor().max(0.0) as usize;
    let last = |at: f32, most: usize| ((at + reach).floor() + 1.0).clamp(0.0, most as f32) as usize;
    for y in first(y0)..last(y0, high) {
        let row = &mut picture[y * wide..][..wide];
        let dy = y as f32 + 0.5 - y0;
        for x in first(x0)..last(x0, wide) {
            let dx = x as f32 + 0.5 - x0;
            let u = (dx * cos + dy * sin) / long;
            if !(-1.2..=1.2).contains(&u) {
                continue;
            }
            let v = -dx * sin + dy * cos - hair.bend * (1.0 - u * u);
            let shape = (if u > -1.0 { (0.5 - 0.5 * u).max(0.0) } else { 0.0 }) + if u.abs() < 1.0 { 0.08 } else { 0.0 };
            let side = half * shape;
            let mut cover = (side - v.abs() + 0.5).clamp(0.0, 1.0);
            if side < 0.5 {
                cover *= side * 2.0;
            }
            if cover <= 0.0 {
                continue;
            }
            let lit = 1.0 + hair.light * (0.6 * u + if v > 0.0 { -0.15 } else { 0.15 });
            for (point, colour) in row[x].iter_mut().zip(hair.colour) {
                *point += (colour * lit - *point) * cover * hair.solid;
            }
        }
    }
}
