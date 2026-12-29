//! The description of a machine (`rig.json`) and its parts, built by Sculta itself.
use crate::{add, bvh::Tri, cross, dot, mul, parallel, sub, unit, V};
use sculta_core::{PolyMesh, Scene};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Deserialize)]
pub struct Rig {
    pub parts: Vec<PartSpec>,
    #[serde(default)] pub materials: BTreeMap<String, Look>,
    #[serde(default)] pub joints: BTreeMap<String, Joint>,
    /// What one control does: joint -> value at 0 and at 1.
    #[serde(default)] pub drivers: BTreeMap<String, BTreeMap<String, [f64; 2]>>,
    /// Movements to check: every control with its values, all combinations.
    #[serde(default)] pub sweeps: Vec<BTreeMap<String, Vec<f64>>>,
    /// Pairs that may touch, by part, slot or `slot/variant`; `*` stands for any.
    #[serde(default)] pub may_touch: Vec<[String; 2]>,
    /// How deep parts may dip into each other before it counts, in model units.
    #[serde(default)] pub touch: f64,
    #[serde(default)] pub views: BTreeMap<String, View>,
    #[serde(default)] pub mixes: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)] pub eye: Option<Eye>,
    #[serde(default)] pub width: Option<f64>,
    /// Triangles allowed per group.
    #[serde(default)] pub budget: BTreeMap<String, usize>,
    #[serde(default)] pub floor: Option<f64>,
}
#[derive(Deserialize, Clone)]
pub struct PartSpec {
    pub id: String,
    /// A script (`.sculta`) or a mesh Sculta can load.
    pub file: String,
    pub role: String,
    #[serde(default)] pub slot: Option<String>,
    #[serde(default)] pub variant: Option<String>,
    /// Drawn on the +X side, made again on the other.
    #[serde(default)] pub mirror: bool,
    /// Copies about an axis.
    #[serde(default)] pub around: Option<Around>,
    #[serde(default)] pub joint: Option<String>,
    #[serde(default)] pub group: Option<String>,
    /// Thin the mesh to about this many triangles.
    #[serde(default)] pub tris: Option<usize>,
}
#[derive(Deserialize, Clone)]
pub struct Around { pub at: V, pub axis: V, pub n: usize }
#[derive(Deserialize, Clone)]
pub struct Look { pub color: String, #[serde(default)] pub metal: f64, #[serde(default = "half")] pub rough: f64, #[serde(default)] pub coat: f64, #[serde(default)] pub glow: f64 }
fn half() -> f64 { 0.5 }
#[derive(Deserialize, Clone)]
pub struct Joint { pub at: V, pub axis: V, #[serde(default)] pub slide: bool, #[serde(default)] pub on: Option<String> }
#[derive(Deserialize, Clone)]
pub struct View { pub fov: f64, pub eye: V, pub to: V, pub sun: V }
/// Nothing in front may rise above `limit` (tangent, down is negative), `spread` is the tangent to either side.
#[derive(Deserialize, Clone)]
pub struct Eye { pub at: V, pub limit: f64, pub spread: f64, #[serde(default = "near")] pub near: f64, #[serde(default)] pub skip: Vec<String> }
fn near() -> f64 { 200.0 }

pub struct Part { pub spec: PartSpec, pub tris: Vec<Tri>, pub closed: bool, pub drawn: usize }

/// A move: turn about a line or slide along it.
#[derive(Clone, Copy)]
pub struct Step { at: V, axis: V, slide: bool, by: f64 }
impl Step { pub fn go(&self, p: V) -> V { if self.slide { return add(p, mul(self.axis, self.by)); } let (s, c) = self.by.to_radians().sin_cos(); let q = sub(p, self.at); add(self.at, add(add(mul(q, c), mul(cross(self.axis, q), s)), mul(self.axis, dot(self.axis, q) * (1.0 - c)))) } }

pub type Pose = BTreeMap<String, f64>;
pub type Pick = BTreeMap<String, String>;

pub fn triangles(m: &PolyMesh) -> Vec<Tri> {
    let mut out = Vec::new();
    for (i, f) in m.faces.iter().enumerate() { for t in m.triangulate_face_corners(i) { out.push(t.map(|c| { let v = m.verts[f.verts[c]]; [v.x, v.y, v.z] })); } }
    out
}
pub fn flip(t: &Tri) -> Tri { [t[0], t[2], t[1]].map(|p| [-p[0], p[1], p[2]]) }

fn build(dir: &Path, s: &PartSpec) -> Result<Part, String> {
    let err = |e: String| format!("{}: {e}", s.id); let path = dir.join(&s.file);
    let script = path.extension().is_some_and(|e| e == "sculta");
    let mut scene = Scene::new();
    if script {
        let src = std::fs::read_to_string(&path).map_err(|e| err(e.to_string()))?;
        sculta_lang::eval_script(&mut scene, sculta_lang::Dialect::Pipe, &src).map_err(err)?;
    } else {
        let bytes = std::fs::read(&path).map_err(|e| err(e.to_string()))?;
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("stl")) { return Err(err("only .sculta and .stl".into())); }
        // Open surfaces are welcome here: they can be drawn and checked, only thinning needs a closed one
        let m = sculta_core::import::read_stl_bytes(&bytes).map_err(err)?;
        if let Some(want) = s.tris.filter(|&w| w < m.faces.len()) {
            let src = format!("units(\"mm\")\npart = load({:?}) | decimate({:.5})\n", path.to_string_lossy().replace('\\', "/"), want as f64 / m.faces.len() as f64);
            sculta_lang::eval_script(&mut scene, sculta_lang::Dialect::Pipe, &src).map_err(err)?;
        } else { return finish(s, vec![triangles(&m)]); }
    }
    let names: Vec<String> = scene.part_names();
    let meshes = names.iter().map(|n| scene.get_part(n).map(|m| triangles(m)).map_err(|e| err(e.to_string()))).collect::<Result<Vec<_>, _>>()?;
    finish(s, meshes)
}
fn finish(s: &PartSpec, meshes: Vec<Vec<Tri>>) -> Result<Part, String> {
    let one: Vec<Tri> = meshes.into_iter().flatten().collect();
    if one.is_empty() { return Err(format!("{}: nothing in it", s.id)); }
    let closed = closed(&one);
    let tris = copies(one, s.around.as_ref());
    let drawn = tris.len() * if s.mirror { 2 } else { 1 };
    Ok(Part { spec: s.clone(), tris, closed, drawn })
}
fn copies(one: Vec<Tri>, a: Option<&Around>) -> Vec<Tri> {
    let Some(a) = a else { return one }; let axis = unit(a.axis); let mut all = one.clone();
    for i in 1..a.n { let st = Step { at: a.at, axis, slide: false, by: 360.0 * i as f64 / a.n as f64 }; all.extend(one.iter().map(|t| t.map(|p| st.go(p)))); }
    all
}
/// Every edge is walked once each way.
pub fn closed(t: &[Tri]) -> bool {
    let key = |p: V| p.map(|v| (v * 1e3).round() as i64); let mut e: std::collections::HashMap<_, i32> = Default::default();
    for t in t { for k in 0..3 { let (a, b) = (key(t[k]), key(t[(k + 1) % 3])); if a < b { *e.entry((a, b)).or_default() += 1; } else if b < a { *e.entry((b, a)).or_default() -= 1; } } }
    e.values().all(|&n| n == 0)
}

impl Rig {
    pub fn load(path: &Path) -> Result<(Rig, Vec<Part>), String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut rig: Rig = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        for j in rig.joints.values_mut() { j.axis = unit(j.axis); }
        rig.proof()?;
        let dir = path.parent().unwrap_or(Path::new("."));
        let mut parts = Vec::new(); let mut bad = Vec::new();
        for p in parallel(rig.parts.len(), |i| build(dir, &rig.parts[i])) { match p { Ok(p) => parts.push(p), Err(e) => bad.push(e) } }
        if bad.is_empty() { Ok((rig, parts)) } else { Err(bad.join("\n")) }
    }
    fn proof(&self) -> Result<(), String> {
        for p in &self.parts { if let Some(j) = &p.joint { if !self.joints.contains_key(j) { return Err(format!("{}: no joint {j}", p.id)); } } if p.variant.is_some() && p.slot.is_none() { return Err(format!("{}: variant without a slot", p.id)); } }
        for (n, j) in &self.joints { let (mut at, mut k) = (j, 0); while let Some(o) = &at.on { at = self.joints.get(o).ok_or(format!("joint {n}: no joint {o}"))?; k += 1; if k > self.joints.len() { return Err(format!("joint {n} hangs on itself")); } } }
        for (n, d) in &self.drivers { for j in d.keys() { if !self.joints.contains_key(j) { return Err(format!("control {n}: no joint {j}")); } } }
        for s in &self.sweeps { for d in s.keys() { if !self.drivers.contains_key(d) { return Err(format!("sweep: no control {d}")); } } }
        Ok(())
    }
    /// How a part on `joint` moves, innermost first.
    pub fn steps(&self, joint: Option<&String>, pose: &Pose) -> Vec<Step> {
        let mut out = Vec::new(); let mut at = joint;
        while let Some(n) = at { let j = &self.joints[n]; let by = self.drivers.iter().filter_map(|(d, m)| m.get(n).map(|r| r[0] + (r[1] - r[0]) * pose.get(d).copied().unwrap_or(0.0))).sum::<f64>(); if by != 0.0 { out.push(Step { at: j.at, axis: j.axis, slide: j.slide, by }); } at = j.on.as_ref(); }
        out
    }
    /// The part where the pose puts it. Copies about an axis each move in their own place.
    pub fn posed(&self, p: &Part, pose: &Pose) -> Vec<Tri> { let s = self.steps(p.spec.joint.as_ref(), pose); if s.is_empty() { return p.tris.clone(); } let n = p.spec.around.as_ref().map_or(1, |a| a.n.max(1)); let one: Vec<Tri> = p.tris[..p.tris.len() / n].iter().map(|t| t.map(|q| s.iter().fold(q, |q, s| s.go(q)))).collect(); copies(one, p.spec.around.as_ref()) }
    pub fn slots(&self) -> BTreeMap<String, Vec<String>> { let mut m: BTreeMap<String, Vec<String>> = BTreeMap::new(); for p in &self.parts { if let (Some(s), Some(v)) = (&p.slot, &p.variant) { let l = m.entry(s.clone()).or_default(); if !l.contains(v) { l.push(v.clone()); } } } m }
    /// A slot nobody picked shows its first variant.
    pub fn shows(&self, slots: &BTreeMap<String, Vec<String>>, p: &PartSpec, pick: &Pick) -> bool { match (&p.slot, &p.variant) { (Some(s), Some(v)) => pick.get(s).unwrap_or(&slots[s][0]) == v, _ => true } }
}
