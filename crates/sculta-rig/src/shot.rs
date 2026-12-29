//! Pictures: free camera, sun with soft shadow, reflecting paint, light bounced off the floor. Paths traced on the processor.
use crate::{add, bvh::{Bvh, Tri}, cross, dot, mul, parallel, rig::{flip, Look, Part, Pick, Pose, Rig, View}, sub, unit, V};
use std::collections::HashMap;

struct Skin { color: V, metal: f64, rough: f64, coat: f64, glow: f64 }
pub struct Stage { bvh: Bvh, normals: Vec<[[f32; 3]; 3]>, skin: Vec<u16>, skins: Vec<Skin>, floor: Option<f64> }

fn linear(c: f64) -> f64 { if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }
fn skin(l: &Look) -> Result<Skin, String> { let n = u32::from_str_radix(l.color.trim_start_matches('#'), 16).map_err(|_| format!("colour {}", l.color))?; Ok(Skin { color: [16, 8, 0].map(|s| linear(((n >> s) & 255) as f64 / 255.0)), metal: l.metal, rough: l.rough, coat: l.coat, glow: l.glow }) }

/// Round where faces meet flatly, sharp where they meet at more than `deg`.
pub fn normals(t: &[Tri], deg: f64) -> Vec<[[f32; 3]; 3]> {
    let raw: Vec<V> = t.iter().map(|t| cross(sub(t[1], t[0]), sub(t[2], t[0]))).collect(); let one: Vec<V> = raw.iter().map(|&n| unit(n)).collect(); let c = deg.to_radians().cos();
    let key = |p: V| p.map(|v| (v * 50.0).round() as i64); let mut at: HashMap<_, Vec<u32>> = HashMap::with_capacity(t.len());
    for (i, t) in t.iter().enumerate() { for p in t { at.entry(key(*p)).or_default().push(i as u32); } }
    t.iter().enumerate().map(|(i, t)| t.map(|p| { let mut n = [0.0; 3]; for &j in &at[&key(p)] { if dot(one[i], one[j as usize]) > c { n = add(n, raw[j as usize]); } } unit(if dot(n, n) > 0.0 { n } else { one[i] }).map(|v| v as f32) })).collect()
}

impl Stage {
    pub fn new(rig: &Rig, parts: &[Part], pick: &Pick, pose: &Pose) -> Result<Self, String> {
        let slots = rig.slots(); let mut names: Vec<&String> = vec![]; let mut skins = vec![]; let shown: Vec<&Part> = parts.iter().filter(|p| rig.shows(&slots, &p.spec, pick)).collect();
        let mut of = vec![]; for p in &shown { let r = &p.spec.role; of.push(match names.iter().position(|n| *n == r) { Some(i) => i, None => { names.push(r); skins.push(skin(rig.materials.get(r).ok_or(format!("{}: no material {r}", p.spec.id))?)?); names.len() - 1 } } as u16); }
        let made = parallel(shown.len(), |i| { let mut t = rig.posed(shown[i], pose); let mut n = normals(&t, 35.0); if shown[i].spec.mirror { let m: Vec<Tri> = t.iter().map(flip).collect(); n.extend(n.clone().iter().map(|q| [q[0], q[2], q[1]].map(|v| [-v[0], v[1], v[2]]))); t.extend(m); } (t, n) });
        let (mut tris, mut norm, mut skin) = (vec![], vec![], vec![]); for (i, (t, n)) in made.into_iter().enumerate() { skin.extend(std::iter::repeat_n(of[i], t.len())); tris.extend(t); norm.extend(n); }
        Ok(Stage { bvh: Bvh::new(&tris), normals: norm, skin, skins, floor: rig.floor })
    }
}
struct Dice(u64);
impl Dice { fn roll(&mut self) -> f64 { self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15); let mut z = self.0; z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9); z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB); ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64 } }
fn frame(n: V) -> (V, V) { let a = unit(cross(if n[0].abs() > 0.8 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] }, n)); (a, cross(n, a)) }
fn around(n: V, x: f64, y: f64, z: f64) -> V { let (a, b) = frame(n); add(add(mul(a, x), mul(b, y)), mul(n, z)) }
/// Overcast studio: pale horizon, long soft light overhead.
fn sky(d: V) -> V { let h = d[2].max(0.0); let base = [0.62 + 0.10 * h, 0.67 + 0.12 * h, 0.72 + 0.18 * h]; let (x, y) = (d[0] / d[2].max(0.05), d[1] / d[2].max(0.05)); let bar = if d[2] > 0.2 { let s = |a: f64, b: f64, v: f64| { let t = ((v - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }; (1.0 - s(0.25, 0.5, (x.abs() - 0.7).abs())) * (1.0 - s(1.6, 2.2, y.abs())) } else { 0.0 }; [0, 1, 2].map(|k| base[k] * if d[2] < 0.0 { 0.3 } else { 0.46 } + bar * 1.5) }

impl Stage {
    fn light(&self, mut o: V, mut d: V, sun: V, r: &mut Dice) -> V {
        let (mut out, mut w) = ([0.0; 3], [1.0; 3]);
        for bounce in 0..4 {
            let hit = self.bvh.hit(o, d, 1e12, false); let ground = self.floor.filter(|_| d[2] < -1e-9).map(|z| (z - o[2]) / d[2]).filter(|&t| t > 1e-6);
            let on_floor = match (&hit, ground) { (Some(h), Some(g)) => g < h.0, (None, Some(_)) => true, _ => false };
            let grey = Skin { color: [0.27, 0.285, 0.30], metal: 0.0, rough: 0.95, coat: 0.0, glow: 0.0 };
            let (t, mut n, geo, s) = if on_floor { (ground.unwrap_or(0.0), [0.0, 0.0, 1.0], [0.0, 0.0, 1.0], &grey) } else if let Some((t, i, u, v)) = hit {
                let q = &self.normals[i]; let n = unit([0, 1, 2].map(|k| q[0][k] as f64 * (1.0 - u - v) + q[1][k] as f64 * u + q[2][k] as f64 * v)); let g = self.flat(i); (t, n, g, &self.skins[self.skin[i] as usize])
            } else { let c = sky(d); for k in 0..3 { out[k] += w[k] * c[k]; } break; };
            let geo = if dot(geo, d) > 0.0 { mul(geo, -1.0) } else { geo }; if dot(n, geo) < 0.0 { n = mul(n, -1.0); } if dot(n, d) > -0.02 { n = unit(add(n, mul(d, -(dot(n, d) + 0.02)))); }
            // The far floor melts into the horizon
            if on_floor && bounce == 0 { let f = 1.0 - (-(t / 42_000.0).powi(2)).exp(); let c = sky([d[0], d[1], 0.0]); for k in 0..3 { out[k] += w[k] * c[k] * f; w[k] *= 1.0 - f; } }
            for k in 0..3 { out[k] += w[k] * s.color[k] * s.glow; }
            let at = add(o, mul(d, t)); let p = add(at, mul(geo, 0.05)); let c = -dot(n, d); let schlick = (1.0 - c).powi(5);
            let (a, b) = (r.roll().sqrt() * 0.035, r.roll() * std::f64::consts::TAU); let l = unit(around(sun, a * b.cos(), a * b.sin(), 1.0)); let nl = dot(n, l);
            let f0 = [0, 1, 2].map(|k| 0.04 + (s.color[k] - 0.04) * s.metal);
            if nl > 0.0 && dot(geo, l) > 0.0 && self.bvh.hit(p, l, 1e12, true).is_none() {
                let h = unit(sub(l, d)); let nh = dot(n, h).max(0.0); let vh = (1.0 - dot(h, l).max(0.0)).powi(5);
                let lobe = |rough: f64| { let a = (rough * rough).max(0.004); let a2 = a * a; let q = nh * nh * (a2 - 1.0) + 1.0; let k = a / 2.0; a2 / (std::f64::consts::PI * q * q) / (4.0 * (c * (1.0 - k) + k) * (nl * (1.0 - k) + k)) };
                let coat = lobe(0.14) * s.coat * (0.04 + 0.96 * vh); let gloss = lobe(s.rough);
                for k in 0..3 { let f = f0[k] + (1.0 - f0[k]) * vh; let v = (s.color[k] * (1.0 - s.metal) * (1.0 - f) / std::f64::consts::PI + gloss * f) * (1.0 - s.coat * 0.04) + coat; out[k] += w[k] * (v * nl * 3.4 * [1.0, 0.95, 0.87][k]).min(6.0); }
            }
            // On to one of coat, gloss and colour, by weight
            let fc = s.coat * (0.04 + 0.96 * schlick); let fs = (f0[0] + f0[1] + f0[2]) / 3.0; let fs = fs + (1.0 - fs) * schlick * (1.0 - s.rough); let dull = (1.0 - s.metal) * (s.color[0] + s.color[1] + s.color[2]) / 3.0;
            let sum = fc + fs + dull; if sum <= 0.0 { break; } let x = r.roll() * sum;
            let (u, v) = (r.roll(), r.roll() * std::f64::consts::TAU);
            let next = if x < fc + fs { let coat = x < fc; let a = if coat { 0.004 } else { (s.rough * s.rough).max(0.004) }; let z = ((1.0 - u) / (1.0 + (a * a - 1.0) * u)).sqrt(); let q = (1.0 - z * z).max(0.0).sqrt(); let h = around(n, q * v.cos(), q * v.sin(), z); if !coat { for k in 0..3 { w[k] *= f0[k] + (1.0 - f0[k]) * schlick * (1.0 - s.rough); } let m = sum / fs; w = mul(w, m); } else { w = mul(w, sum); } sub(d, mul(h, 2.0 * dot(d, h))) }
            else { for k in 0..3 { w[k] *= s.color[k] * (1.0 - s.metal) * sum / dull; } let q = u.sqrt(); around(n, q * v.cos(), q * v.sin(), (1.0 - u).sqrt()) };
            if dot(next, geo) <= 0.0 { break; }
            o = p; d = unit(next); if bounce > 0 { for v in &mut w { *v = v.min(1.5); } }
        }
        out.map(|v| v.min(8.0))
    }
    fn flat(&self, i: usize) -> V { let n = &self.normals[i]; unit([0, 1, 2].map(|k| (n[0][k] + n[1][k] + n[2][k]) as f64)) }
    pub fn picture(&self, v: &View, w: usize, h: usize, rays: usize) -> Vec<u8> {
        let f = unit(sub(v.to, v.eye)); let right = unit(cross(f, [0.0, 0.0, 1.0])); let up = cross(right, f); let k = (v.fov.to_radians() / 2.0).tan(); let sun = unit(v.sun);
        let film = |x: f64| { let x = x * 0.56; ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0) }; let code = |x: f64| ((if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }) * 255.0 + 0.5) as u8;
        parallel(h, |y| { let mut row = Vec::with_capacity(w * 3); for x in 0..w { let mut r = Dice((y * w + x) as u64 * 0x2545_F491_4F6C_DD1D); let mut c = [0.0; 3]; for _ in 0..rays { let sx = ((x as f64 + r.roll()) / w as f64 * 2.0 - 1.0) * k * w as f64 / h as f64; let sy = (1.0 - (y as f64 + r.roll()) / h as f64 * 2.0) * k; c = add(c, self.light(v.eye, unit(add(f, add(mul(right, sx), mul(up, sy)))), sun, &mut r)); } row.extend(c.map(|v| code(film(v / rays as f64)))); } row }).concat()
    }
}

/// Letters five wide and seven high, by columns, lowest bit on top. From space to Z.
const LETTERS: [[u8; 5]; 59] = [[0, 0, 0, 0, 0], [0, 0, 95, 0, 0], [0, 7, 0, 7, 0], [20, 127, 20, 127, 20], [36, 42, 127, 42, 18], [35, 19, 8, 100, 98], [54, 73, 85, 34, 80], [0, 5, 3, 0, 0], [0, 28, 34, 65, 0], [0, 65, 34, 28, 0], [20, 8, 62, 8, 20], [8, 8, 62, 8, 8], [0, 80, 48, 0, 0], [8, 8, 8, 8, 8], [0, 96, 96, 0, 0], [32, 16, 8, 4, 2], [62, 81, 73, 69, 62], [0, 66, 127, 64, 0], [66, 97, 81, 73, 70], [33, 65, 69, 75, 49], [24, 20, 18, 127, 16], [39, 69, 69, 69, 57], [60, 74, 73, 73, 48], [1, 113, 9, 5, 3], [54, 73, 73, 73, 54], [6, 73, 73, 41, 30], [0, 54, 54, 0, 0], [0, 86, 54, 0, 0], [8, 20, 34, 65, 0], [20, 20, 20, 20, 20], [0, 65, 34, 20, 8], [2, 1, 81, 9, 6], [50, 73, 121, 65, 62], [126, 17, 17, 17, 126], [127, 73, 73, 73, 54], [62, 65, 65, 65, 34], [127, 65, 65, 34, 28], [127, 73, 73, 73, 65], [127, 9, 9, 9, 1], [62, 65, 73, 73, 122], [127, 8, 8, 8, 127], [0, 65, 127, 65, 0], [32, 64, 65, 63, 1], [127, 8, 20, 34, 65], [127, 64, 64, 64, 64], [127, 2, 12, 2, 127], [127, 4, 8, 16, 127], [62, 65, 65, 65, 62], [127, 9, 9, 9, 6], [62, 65, 81, 33, 94], [127, 9, 25, 41, 70], [70, 73, 73, 73, 49], [1, 1, 127, 1, 1], [63, 64, 64, 64, 63], [31, 32, 64, 32, 31], [63, 64, 56, 64, 63], [99, 20, 8, 20, 99], [7, 8, 112, 8, 7], [97, 81, 73, 69, 67]];
pub struct Cell { pub name: String, pub pick: Pick, pub pose: Pose }
pub fn sheet(rig: &Rig, parts: &[Part], v: &View, cells: &[Cell], w: usize, h: usize, rays: usize) -> Result<Vec<u8>, String> {
    let cols = match cells.len() { 0 => return Err("nothing to show".into()), 1 => 1, 2..=4 => 2, _ => 3 }; let rows = cells.len().div_ceil(cols); let (cw, ch) = (w / cols, h / rows); let mut out = vec![0x9f; w * h * 3];
    for (i, c) in cells.iter().enumerate() {
        let p = Stage::new(rig, parts, &c.pick, &c.pose)?.picture(v, cw, ch, rays); let (x0, y0) = (i % cols * cw, i / cols * ch);
        for y in 0..ch { let a = ((y0 + y) * w + x0) * 3; out[a..a + cw * 3].copy_from_slice(&p[y * cw * 3..(y + 1) * cw * 3]); }
        let k = (cw / 260).max(2); let mut dot = |x: usize, y: usize, v: u8| if x < w && y < h { let a = (y * w + x) * 3; out[a..a + 3].fill(v); };
        if !c.name.is_empty() { for y in 0..11 * k { for x in 0..(c.name.len() * 6 + 3) * k { dot(x0 + 3 * k + x, y0 + 3 * k + y, 236); } } }
        for (n, l) in c.name.to_uppercase().bytes().enumerate() { let g = LETTERS[if (32..91).contains(&l) { l as usize - 32 } else { 0 }]; for (cx, col) in g.iter().enumerate() { for cy in 0..7 { if col >> cy & 1 == 1 { for a in 0..k { for b in 0..k { dot(x0 + 5 * k + (n * 6 + cx) * k + a, y0 + 5 * k + cy * k + b, 18); } } } } } }
        for t in 0..3 { for x in 0..cw { dot(x0 + x, y0 + t, 245); dot(x0 + x, y0 + ch - 1 - t, 245); } for y in 0..ch { dot(x0 + t, y0 + y, 245); dot(x0 + cw - 1 - t, y0 + y, 245); } }
    }
    sculta_core::render::encode_rgb_png(w, h, out)
}
