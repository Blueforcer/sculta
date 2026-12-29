//! Tree over triangles, for rays and for asking which triangles touch.
use crate::{cross, dot, sub, V};

pub type Tri = [V; 3];
#[derive(Clone, Copy)]
struct Node { lo: [f32; 3], hi: [f32; 3], a: u32, n: u32 }
pub struct Bvh { nodes: Vec<Node>, pub order: Vec<u32>, pub tris: Vec<Tri> }

pub fn bounds(t: &[Tri]) -> (V, V) {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in t.iter().flatten() { for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]); } }
    (lo, hi)
}

impl Bvh {
    pub fn new(src: &[Tri]) -> Self {
        let mut order: Vec<u32> = (0..src.len() as u32).collect();
        let mid: Vec<V> = src.iter().map(|t| [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0)).collect();
        let bb: Vec<([f32; 3], [f32; 3])> = src.iter().map(|t| { let (lo, hi) = bounds(std::slice::from_ref(t)); ([0, 1, 2].map(|k| (lo[k] as f32).next_down()), [0, 1, 2].map(|k| (hi[k] as f32).next_up())) }).collect();
        let mut nodes = Vec::with_capacity(src.len());
        let mut todo = Vec::new();
        if !src.is_empty() { nodes.push(Node { lo: [0.0; 3], hi: [0.0; 3], a: 0, n: src.len() as u32 }); todo.push(0usize); }
        while let Some(i) = todo.pop() {
            let (a, n) = (nodes[i].a as usize, nodes[i].n as usize);
            let (mut lo, mut hi, mut cl, mut ch) = ([f32::MAX; 3], [f32::MIN; 3], [f64::MAX; 3], [f64::MIN; 3]);
            for &t in &order[a..a + n] { let (l, h) = &bb[t as usize]; let m = mid[t as usize]; for k in 0..3 { lo[k] = lo[k].min(l[k]); hi[k] = hi[k].max(h[k]); cl[k] = cl[k].min(m[k]); ch[k] = ch[k].max(m[k]); } }
            nodes[i].lo = lo; nodes[i].hi = hi;
            if n <= 4 { continue; }
            const B: usize = 12;
            let mut best = (f32::MAX, 0usize, 0usize);
            for k in 0..3 {
                let w = ch[k] - cl[k]; if w <= 0.0 { continue; }
                let mut bins = [([f32::MAX; 3], [f32::MIN; 3], 0u32); B];
                for &t in &order[a..a + n] { let b = (((mid[t as usize][k] - cl[k]) / w * B as f64) as usize).min(B - 1); let (l, h) = &bb[t as usize]; for q in 0..3 { bins[b].0[q] = bins[b].0[q].min(l[q]); bins[b].1[q] = bins[b].1[q].max(h[q]); } bins[b].2 += 1; }
                let area = |l: &[f32; 3], h: &[f32; 3]| { let d = [h[0] - l[0], h[1] - l[1], h[2] - l[2]]; d[0] * d[1] + d[1] * d[2] + d[2] * d[0] };
                let mut right = [0f32; B];
                let (mut l, mut h, mut c) = ([f32::MAX; 3], [f32::MIN; 3], 0);
                for b in (1..B).rev() { for q in 0..3 { l[q] = l[q].min(bins[b].0[q]); h[q] = h[q].max(bins[b].1[q]); } c += bins[b].2; right[b] = if c > 0 { area(&l, &h) * c as f32 } else { f32::MAX }; }
                let (mut l, mut h, mut c) = ([f32::MAX; 3], [f32::MIN; 3], 0);
                for b in 0..B - 1 { for q in 0..3 { l[q] = l[q].min(bins[b].0[q]); h[q] = h[q].max(bins[b].1[q]); } c += bins[b].2; if c > 0 && right[b + 1] < f32::MAX { let cost = area(&l, &h) * c as f32 + right[b + 1]; if cost < best.0 { best = (cost, k, b); } } }
            }
            let part = &mut order[a..a + n];
            let cut = if best.0 < f32::MAX { let (_, k, b) = best; let w = ch[k] - cl[k]; let mut j = 0; for i in 0..n { if (((mid[part[i] as usize][k] - cl[k]) / w * B as f64) as usize).min(B - 1) <= b { part.swap(i, j); j += 1; } } j } else { n / 2 };
            let cut = if cut == 0 || cut == n { n / 2 } else { cut };
            let c = nodes.len();
            nodes.push(Node { lo, hi, a: a as u32, n: cut as u32 });
            nodes.push(Node { lo, hi, a: (a + cut) as u32, n: (n - cut) as u32 });
            nodes[i].a = c as u32; nodes[i].n = 0;
            todo.push(c); todo.push(c + 1);
        }
        let tris = order.iter().map(|&i| src[i as usize]).collect();
        Bvh { nodes, order, tris }
    }

    /// Nearest hit: distance, triangle of the source, weights of its second and third corner.
    pub fn hit(&self, o: V, d: V, max: f64, any: bool) -> Option<(f64, usize, f64, f64)> {
        if self.nodes.is_empty() { return None; }
        let of = o.map(|v| v as f32); let inv = d.map(|v| 1.0 / (if v.abs() < 1e-12 { 1e-12 } else { v }) as f32);
        let slab = |n: &Node, far: f32| { let (mut a, mut b) = (0f32, far); for k in 0..3 { let p = (n.lo[k] - of[k]) * inv[k]; let q = (n.hi[k] - of[k]) * inv[k]; a = a.max(p.min(q)); b = b.min(p.max(q) * 1.000_001); } if a <= b { a } else { f32::INFINITY } };
        let mut stack = [0u32; 64]; let mut top = 1; let mut best = max; let mut out = None;
        while top > 0 {
            top -= 1; let n = &self.nodes[stack[top] as usize];
            if n.n > 0 {
                for i in n.a as usize..(n.a + n.n) as usize { if let Some((t, u, v)) = ray(&self.tris[i], o, d) { if t < best { best = t; out = Some((t, self.order[i] as usize, u, v)); if any { return out; } } } }
            } else {
                let far = best.min(1e30) as f32; let (l, r) = (slab(&self.nodes[n.a as usize], far), slab(&self.nodes[n.a as usize + 1], far));
                let (near, off, nl, nr) = if l <= r { (n.a, n.a + 1, l, r) } else { (n.a + 1, n.a, r, l) };
                if nr < f32::INFINITY && top < 63 { stack[top] = off; top += 1; }
                if nl < f32::INFINITY && top < 63 { stack[top] = near; top += 1; }
            }
        }
        out
    }

    /// Every pair of triangles of both trees whose boxes meet; `f` returns true to stop.
    pub fn pairs(&self, other: &Bvh, mut f: impl FnMut(&Tri, &Tri) -> bool) {
        if self.nodes.is_empty() || other.nodes.is_empty() { return; }
        let apart = |a: &Node, b: &Node| (0..3).any(|k| a.lo[k] > b.hi[k] || b.lo[k] > a.hi[k]);
        let mut todo = vec![(0u32, 0u32)];
        while let Some((i, j)) = todo.pop() {
            let (a, b) = (&self.nodes[i as usize], &other.nodes[j as usize]);
            if apart(a, b) { continue; }
            match (a.n > 0, b.n > 0) {
                (true, true) => for x in a.a..a.a + a.n { for y in b.a..b.a + b.n { if f(&self.tris[x as usize], &other.tris[y as usize]) { return; } } },
                (false, true) => { todo.push((a.a, j)); todo.push((a.a + 1, j)); }
                (true, false) => { todo.push((i, b.a)); todo.push((i, b.a + 1)); }
                _ => for x in 0..2 { for y in 0..2 { todo.push((a.a + x, b.a + y)); } },
            }
        }
    }
}

/// Ray through a triangle, from either side.
#[inline]
pub fn ray(t: &Tri, o: V, d: V) -> Option<(f64, f64, f64)> {
    let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0])); let p = cross(d, e2); let det = dot(e1, p);
    if det.abs() < 1e-14 { return None; }
    let s = sub(o, t[0]); let u = dot(s, p) / det; if !(0.0..=1.0).contains(&u) { return None; }
    let q = cross(s, e1); let v = dot(d, q) / det; if v < 0.0 || u + v > 1.0 { return None; }
    let w = dot(e2, q) / det; (w > 1e-9).then_some((w, u, v))
}
