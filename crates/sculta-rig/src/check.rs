//! Does it move freely, does it stay out of the pilot's view, does it keep to width and budget.
use crate::{add, bvh::{bounds, ray, Bvh, Tri}, cross, dot, len, mul, parallel, rig::{flip, Part, Pose, Rig}, sub, V};
use std::collections::BTreeMap;

pub struct Report { pub bad: Vec<String>, pub notes: Vec<String> }

/// How deep two parts sit in each other, 0 when they are apart.
pub fn depth(a: &Bvh, b: &Bvh) -> f64 {
    let mut most: f64 = 0.0; let mut met = false;
    let edge = |t: &Tri, s: &Tri| { let mut d: f64 = -1.0; for k in 0..3 { let (p, q) = (t[k], t[(k + 1) % 3]); let e = sub(q, p); if let Some((w, _, _)) = ray(s, p, e) { if w <= 1.0 { let n = cross(sub(s[1], s[0]), sub(s[2], s[0])); let l = len(n); if l > 0.0 { d = d.max((dot(sub(p, s[0]), n) / l).abs().min((dot(sub(q, s[0]), n) / l).abs())); } } } } d };
    a.pairs(b, |t, s| { let d = edge(t, s).max(edge(s, t)); if d >= 0.0 { met = true; most = most.max(d); } false });
    // One wholly inside the other has no crossing edges
    if !met && !(a.tris.first().is_some_and(|t| inside(b, t[0])) || b.tris.first().is_some_and(|t| inside(a, t[0]))) { return 0.0; }
    for (x, y) in [(a, b), (b, a)] {
        let (lo, hi) = bounds(&y.tris);
        let mut p: Vec<V> = x.tris.iter().map(|t| t[0]).filter(|p| (0..3).all(|k| p[k] > lo[k] && p[k] < hi[k])).collect();
        let skip = p.len().div_ceil(400).max(1); p = p.into_iter().step_by(skip).collect();
        for q in p { if inside(y, q) { most = most.max(y.tris.iter().map(|t| near(t, q)).fold(f64::MAX, f64::min)); } }
    }
    most.max(1e-6)
}
fn inside(b: &Bvh, p: V) -> bool {
    // Two of three odd directions, so an open seam or a graze on an edge does not decide
    let odd = |d: V| { let (mut o, mut n) = (p, 0); while let Some((t, ..)) = b.hit(o, d, f64::MAX, false) { n += 1; if n > 200 { break; } o = add(o, mul(d, t + 1e-7)); } n % 2 == 1 };
    [[0.5773, 0.5771, 0.5777], [-0.8015, 0.2673, 0.5345], [0.1231, -0.9847, 0.1229]].into_iter().filter(|&d| odd(d)).count() >= 2
}
/// Distance from a point to a triangle.
pub fn near(t: &Tri, p: V) -> f64 {
    let (a, b, c) = (t[0], t[1], t[2]); let n = cross(sub(b, a), sub(c, a)); let l = dot(n, n);
    if l > 0.0 && (0..3).all(|k| dot(cross(sub(t[(k + 1) % 3], t[k]), sub(p, t[k])), n) >= 0.0) { return dot(sub(p, a), n).abs() / l.sqrt(); }
    (0..3).map(|k| { let e = sub(t[(k + 1) % 3], t[k]); let q = sub(p, t[k]); let u = (dot(q, e) / dot(e, e).max(1e-18)).clamp(0.0, 1.0); len(sub(q, mul(e, u))) }).fold(f64::MAX, f64::min)
}
fn name(p: &Part) -> String { match (&p.spec.slot, &p.spec.variant) { (Some(s), Some(v)) => format!("{s}/{v} {}", p.spec.id), _ => p.spec.id.clone() } }
fn is(p: &Part, n: &str) -> bool { n == "*" || p.spec.id == n || p.spec.slot.as_deref() == Some(n) || matches!((&p.spec.slot, &p.spec.variant), (Some(s), Some(v)) if n.split_once('/') == Some((s, v))) }

pub fn run(rig: &Rig, parts: &[Part]) -> Report {
    let mut r = Report { bad: vec![], notes: vec![] };
    let rest: Vec<Bvh> = parallel(parts.len(), |i| Bvh::new(&parts[i].tris));
    let other: Vec<Option<Bvh>> = parallel(parts.len(), |i| parts[i].spec.mirror.then(|| Bvh::new(&parts[i].tris.iter().map(flip).collect::<Vec<_>>())));
    let together = |a: &Part, b: &Part| a.spec.slot.is_none() || a.spec.slot != b.spec.slot || a.spec.variant == b.spec.variant;
    let allowed = |a: &Part, b: &Part| rig.may_touch.iter().any(|[x, y]| (is(a, x) && is(b, y)) || (is(a, y) && is(b, x)));
    for p in parts.iter().filter(|p| !p.closed) { r.notes.push(format!("open surface: {}", name(p))); }
    // Variants of different slots must fit together at rest
    let mut still = Vec::new();
    for i in 0..parts.len() { for j in i + 1..parts.len() { let (a, b) = (&parts[i], &parts[j]); if a.spec.variant.is_some() && b.spec.variant.is_some() && a.spec.slot != b.spec.slot && !allowed(a, b) { still.push((i, j)); } } }
    for (k, d) in parallel(still.len(), |k| depth(&rest[still[k].0], &rest[still[k].1])).into_iter().enumerate() { if d > rig.touch { r.bad.push(format!("at rest: {} in {} by {d:.1}", name(&parts[still[k].0]), name(&parts[still[k].1]))); } }
    // Movements
    let mut poses: Vec<Pose> = Vec::new();
    for s in &rig.sweeps { let mut l = vec![Pose::new()]; for (d, vals) in s { l = l.iter().flat_map(|p| vals.iter().map(move |v| { let mut q = p.clone(); q.insert(d.clone(), *v); q })).collect(); } poses.extend(l); }
    let mut worst: BTreeMap<(usize, usize), (f64, String)> = BTreeMap::new(); let mut asked = 0usize;
    for pose in &poses {
        let key: Vec<String> = parts.iter().map(|p| { let mut v = vec![]; let mut at = p.spec.joint.as_ref(); while let Some(n) = at { if !rig.steps(Some(n), pose).is_empty() { v.push(n.clone()); break; } at = rig.joints[n].on.as_ref(); } v.concat() }).collect();
        let moved: Vec<Option<(Bvh, Option<Bvh>)>> = parallel(parts.len(), |i| (!key[i].is_empty()).then(|| { let t = rig.posed(&parts[i], pose); let m = parts[i].spec.mirror.then(|| Bvh::new(&t.iter().map(flip).collect::<Vec<_>>())); (Bvh::new(&t), m) }));
        let mut jobs = Vec::new();
        for i in 0..parts.len() { if moved[i].is_none() { continue; } for j in 0..parts.len() { if (moved[j].is_some() && j < i) || !together(&parts[i], &parts[j]) || allowed(&parts[i], &parts[j]) { continue; } let own = key[i] == key[j]; if !own { jobs.push((i, j, false)); } if parts[j].spec.mirror && (!own || parts[i].spec.mirror) { jobs.push((i, j, true)); } } }
        asked += jobs.len();
        let found = parallel(jobs.len(), |k| { let (i, j, m) = jobs[k]; let a = &moved[i].as_ref().expect("moving part").0; let b = match (&moved[j], m) { (Some(x), false) => &x.0, (Some(x), true) => x.1.as_ref().expect("mirrored"), (None, false) => &rest[j], (None, true) => other[j].as_ref().expect("mirrored") }; let d = depth(a, b); if d <= rig.touch { return 0.0; } let was = depth(&rest[i], if m { other[j].as_ref().expect("mirrored") } else { &rest[j] }); if d > was + rig.touch { d } else { 0.0 } });
        for (k, d) in found.into_iter().enumerate() { if d > 0.0 { let e = worst.entry((jobs[k].0, jobs[k].1)).or_insert((0.0, String::new())); if d > e.0 { *e = (d, pose.iter().map(|(a, b)| format!("{a} {b}")).collect::<Vec<_>>().join(", ")); } } }
    }
    for ((i, j), (d, at)) in &worst { r.bad.push(format!("moving: {} into {} by {d:.1} at {at}", name(&parts[*i]), name(&parts[*j]))); }
    r.notes.push(format!("{} poses, {asked} pairs asked", poses.len()));
    // View and width, every control of a part at both ends
    let ends = |p: &Part| { let mut on = vec![]; let mut at = p.spec.joint.as_ref(); while let Some(n) = at { on.push(n.clone()); at = rig.joints[n].on.as_ref(); } let mut l = vec![Pose::new()]; for (d, m) in &rig.drivers { if on.iter().any(|j| m.contains_key(j)) { l = l.iter().flat_map(|q| [0.0, 1.0].map(|v| { let mut q = q.clone(); q.insert(d.clone(), v); q })).collect(); } } l };
    let seen = parallel(parts.len(), |i| { let p = &parts[i]; let (mut top, mut wide) = (f64::MIN, 0f64); for (n, pose) in ends(p).iter().enumerate() { for t in rig.posed(p, pose) { for k in 0..3 { if n == 0 { wide = wide.max(t[k][0].abs()); } if let Some(e) = &rig.eye { for s in 0..4 { let q = add(t[k], mul(sub(t[(k + 1) % 3], t[k]), s as f64 / 4.0)); let d = e.at[1] - q[1]; if d > e.near && (q[0] - e.at[0]).abs() < d * e.spread { top = top.max((q[2] - e.at[2]) / d); } } } } } } (top, wide) });
    if let Some(e) = &rig.eye { let mut high = (f64::MIN, String::new()); for (p, s) in parts.iter().zip(&seen) { if e.skip.iter().any(|n| is(p, n)) || p.spec.group.as_ref().is_some_and(|g| e.skip.contains(g)) { continue; } if s.0 > high.0 { high = (s.0, name(p)); } if s.0 > e.limit { r.bad.push(format!("in view: {} at {:.3}, limit {}", name(p), s.0, e.limit)); } } r.notes.push(format!("highest in view {:.3}: {}", high.0, high.1)); }
    if let Some(w) = rig.width { let m = seen.iter().map(|s| s.1).fold(0.0, f64::max) * 2.0; if m > w { r.bad.push(format!("{m:.0} wide, limit {w}")); } r.notes.push(format!("{m:.0} wide")); }
    // Triangles of the heaviest build
    for (g, max) in &rig.budget { let (mut sum, mut slots) = (0, BTreeMap::<(&str, &str), usize>::new()); for p in parts.iter().filter(|p| p.spec.group.as_deref().unwrap_or("body") == g) { match (&p.spec.slot, &p.spec.variant) { (Some(s), Some(v)) => *slots.entry((s, v)).or_default() += p.drawn, _ => sum += p.drawn } } let mut most = BTreeMap::<&str, usize>::new(); for ((s, _), n) in slots { let e = most.entry(s).or_default(); *e = (*e).max(n); } let all = sum + most.values().sum::<usize>(); r.notes.push(format!("{g}: {all} triangles at most, {sum} without variants, limit {max}")); if all > *max { r.bad.push(format!("{g}: {all} triangles, limit {max}")); } }
    r
}
