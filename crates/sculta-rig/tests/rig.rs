//! A small machine: a post, a lever that turns into it, two variants of a cap.
use sculta_rig::{bvh::Bvh, check, rig::{closed, Part, Rig}, shot::{sheet, Cell}};
use std::path::PathBuf;

fn machine(name: &str, tweak: impl Fn(&mut serde_json::Value)) -> Result<(Rig, Vec<Part>), String> {
    let dir: PathBuf = std::env::temp_dir().join(format!("sculta-rig-{name}-{}", std::process::id())); std::fs::create_dir_all(&dir).unwrap();
    for (f, s) in [("post", "p = box(10,10,100,at=(100,0,50))"), ("lever", "l = box(60,10,10,at=(150,0,120))"), ("low", "c = cyl(8,10,at=(0,0,5))"), ("tall", "c = cyl(8,200,at=(0,0,100))")] { std::fs::write(dir.join(format!("{f}.sculta")), format!("units(\"mm\")\n{s}\n")).unwrap(); }
    let mut v = serde_json::json!({
        "parts": [{ "id": "post", "file": "post.sculta", "role": "a", "mirror": true }, { "id": "lever", "file": "lever.sculta", "role": "a", "joint": "turn" }, { "id": "low", "file": "low.sculta", "role": "a", "slot": "cap", "variant": "Low" }, { "id": "tall", "file": "tall.sculta", "role": "a", "slot": "cap", "variant": "Tall" }],
        "materials": { "a": { "color": "#808080" } }, "joints": { "turn": { "at": [100, 0, 120], "axis": [0, 2, 0] } }, "drivers": { "press": { "turn": [0, 90] } }, "sweeps": [{ "press": [0.05, 0.1] }],
        "touch": 0.5, "width": 230, "budget": { "body": 1000 }, "floor": 0, "views": { "v": { "fov": 30, "eye": [300, -500, 300], "to": [50, 0, 50], "sun": [1, -1, 2] } } });
    tweak(&mut v); let f = dir.join("rig.json"); std::fs::write(&f, v.to_string()).unwrap(); let r = Rig::load(&f); std::fs::remove_dir_all(&dir).unwrap(); r
}
#[test]
fn free_movement_passes_and_a_blow_is_found() {
    let (r, p) = machine("ok", |v| v["width"] = 370.into()).unwrap(); let c = check::run(&r, &p); assert!(c.bad.is_empty(), "{:?}", c.bad);
    let (r, p) = machine("blow", |v| { v["width"] = 370.into(); v["sweeps"][0]["press"] = serde_json::json!([1.0]); v["joints"]["turn"]["at"] = serde_json::json!([125, 0, 100]); v["drivers"]["press"]["turn"] = serde_json::json!([0, -90]); }).unwrap(); let c = check::run(&r, &p); assert!(c.bad.iter().any(|b| b.contains("lever into post")), "{:?}", c.bad);
}
#[test]
fn mirrored_side_counts_too() {
    let (r, p) = machine("mirror", |v| { v["width"] = 370.into(); v["joints"]["turn"] = serde_json::json!({ "at": [0, 0, 0], "axis": [-1, 0, 0], "slide": true }); v["drivers"]["press"]["turn"] = serde_json::json!([0, 250]); v["parts"][1]["joint"] = "down".into(); v["joints"]["down"] = serde_json::json!({ "at": [0, 0, 0], "axis": [0, 0, -1], "slide": true, "on": "turn" }); v["drivers"]["press"]["down"] = serde_json::json!([0, 60]); v["sweeps"][0]["press"] = serde_json::json!([1]); }).unwrap();
    let c = check::run(&r, &p); assert!(c.bad.iter().any(|b| b.contains("lever into post")), "{:?}", c.bad);
}
#[test]
fn width_view_and_triangles() {
    let (r, p) = machine("limits", |v| { v["budget"]["body"] = 20.into(); v["eye"] = serde_json::json!({ "at": [0, 400, 150], "limit": -0.1, "spread": 1 }); }).unwrap(); let c = check::run(&r, &p);
    for w in ["wide", "in view: cap/Tall", "triangles, limit 20"] { assert!(c.bad.iter().any(|b| b.contains(w)), "{w}: {:?}", c.bad); }
}
#[test]
fn one_part_inside_another_is_deep() {
    let (_, p) = machine("deep", |_| {}).unwrap(); let small: Vec<_> = p[0].tris.iter().map(|t| t.map(|q| [100.0 + (q[0] - 100.0) * 0.2, q[1] * 0.2, 50.0 + (q[2] - 50.0) * 0.2])).collect();
    let d = check::depth(&Bvh::new(&small), &Bvh::new(&p[0].tris)); assert!((d - 4.0).abs() < 0.01, "{d}");
}
#[test]
fn faults_in_the_description_are_named() {
    assert!(machine("joint", |v| v["parts"][1]["joint"] = "none".into()).err().unwrap().contains("no joint none"));
    assert!(machine("loop", |v| v["joints"]["turn"]["on"] = "turn".into()).err().unwrap().contains("hangs on itself"));
    assert!(machine("file", |v| v["parts"][0]["file"] = "gone.sculta".into()).err().unwrap().starts_with("post:"));
}
#[test]
fn pictures_are_the_same_every_time() {
    let (r, p) = machine("shot", |_| {}).unwrap(); assert!(p.iter().all(|p| p.closed) && closed(&p[0].tris));
    let cells = || vec![Cell { name: "Low".into(), pick: Default::default(), pose: Default::default() }, Cell { name: "Tall".into(), pick: [("cap".to_string(), "Tall".to_string())].into(), pose: Default::default() }];
    let shot = || sheet(&r, &p, &r.views["v"], &cells(), 240, 160, 4).unwrap(); let a = shot(); assert_eq!(&a[..8], b"\x89PNG\r\n\x1a\n"); assert!(a == shot());
}
