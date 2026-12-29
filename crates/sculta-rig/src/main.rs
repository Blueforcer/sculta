//! Usage: see `HELP`.
use sculta_rig::{check, rig::{Pick, Pose, Rig}, shot::{sheet, Cell}};
use std::path::Path;
use std::time::Instant;

const HELP: &str = "sculta-rig <command> <rig.json> [options]
  check                     movement, fit of the variants, view, width, triangles; ends with 1 if something is wrong
  shot --view <name>        a picture; every view or slot there is without --view
       --slot <slot>        every variant of a slot on one sheet (a view of the same name unless --view says another)
       --mixes              the builds under `mixes` on one sheet
       --pick a=b,c=d       variants to show      --pose brake=1,back=0.5   controls, 0 to 1
       --size 2800x1760     --rays 96             --out <file or folder>
  stl  --out <folder>       every part as STL, ready for a game or a printer, and parts.json with its triangles
  list                      parts, slots, controls and views";

fn main() { if let Err(e) = run() { eprintln!("ERR: {e}"); std::process::exit(1); } }
fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 || args.iter().any(|a| a == "--help") { println!("{HELP}"); return if args.len() < 2 && !args.iter().any(|a| a == "--help") { Err("a command and a rig.json".into()) } else { Ok(()) }; }
    let known = ["--view", "--slot", "--mixes", "--pick", "--pose", "--size", "--rays", "--out"];
    let mut i = 2; while i < args.len() { if !known.contains(&args[i].as_str()) { return Err(format!("unknown option {}\n{HELP}", args[i])); } i += if args[i] == "--mixes" { 1 } else { 2 }; }
    let opt = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    let pairs = |n: &str| opt(n).unwrap_or_default().split(',').filter(|s| !s.is_empty()).map(|s| s.split_once('=').map(|(a, b)| (a.to_string(), b.to_string())).ok_or(format!("{n}: {s}"))).collect::<Result<Vec<_>, _>>();
    // Work on the own machine: large meshes are welcome
    sculta_core::import::set_import_limits(Some(1 << 30), Some(8_000_000));
    let start = Instant::now(); let (rig, parts) = Rig::load(Path::new(&args[1]))?; let slots = rig.slots();
    println!("{} parts built in {:.1} s", parts.len(), start.elapsed().as_secs_f64());
    match args[0].as_str() {
        "check" => { let r = check::run(&rig, &parts); for n in &r.notes { println!("  {n}"); } for b in &r.bad { println!("BAD {b}"); } println!("{} in {:.1} s", if r.bad.is_empty() { "all fine".into() } else { format!("{} faults", r.bad.len()) }, start.elapsed().as_secs_f64()); if !r.bad.is_empty() { std::process::exit(1); } }
        "stl" => { let to = opt("--out").ok_or("--out <folder>")?; let to = Path::new(&to); std::fs::create_dir_all(to).map_err(|e| e.to_string())?; let mut list = vec![]; for p in &parts { let mut b = vec![0u8; 80]; b.extend((p.tris.len() as u32).to_le_bytes()); for t in &p.tris { b.extend([0u8; 12]); for v in t.iter().flatten() { b.extend((*v as f32).to_le_bytes()); } b.extend([0u8; 2]); } std::fs::write(to.join(format!("{}.stl", p.spec.id)), b).map_err(|e| e.to_string())?; list.push(serde_json::json!({ "id": p.spec.id, "role": p.spec.role, "slot": p.spec.slot, "variant": p.spec.variant, "mirror": p.spec.mirror, "joint": p.spec.joint, "triangles": p.tris.len() })); } std::fs::write(to.join("parts.json"), serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?; println!("{} files in {}", parts.len(), to.display()); }
        "list" => { for p in &parts { println!("  {:<34}{:<10}{:>7}{}", p.spec.id, p.spec.role, p.drawn, if p.closed { "" } else { "  open" }); } for (s, v) in &slots { println!("slot {s}: {}", v.join(", ")); } println!("controls: {}\nviews: {}\nmixes: {}", rig.drivers.keys().cloned().collect::<Vec<_>>().join(", "), rig.views.keys().cloned().collect::<Vec<_>>().join(", "), rig.mixes.keys().cloned().collect::<Vec<_>>().join(", ")); }
        "shot" => {
            let size = opt("--size").unwrap_or("2800x1760".into()); let (w, h) = size.split_once('x').and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?))).filter(|s| s.0 >= 64 && s.1 >= 64 && s.0 <= 16384 && s.1 <= 16384).ok_or(format!("size {size}"))?;
            let rays: usize = opt("--rays").map_or(Ok(96), |r| r.parse().map_err(|_| format!("rays {r}")))?.max(1);
            let pick: Pick = pairs("--pick")?.into_iter().collect(); for (s, v) in &pick { if !slots.get(s).is_some_and(|l| l.contains(v)) { return Err(format!("no {s}={v}")); } }
            let mut pose = Pose::new(); for (a, b) in pairs("--pose")? { if !rig.drivers.contains_key(&a) { return Err(format!("no control {a}")); } pose.insert(a.clone(), b.parse().map_err(|_| format!("{a}={b}"))?); }
            let shoot = |name: &str, view: &str, cells: Vec<Cell>| -> Result<(), String> { let v = rig.views.get(view).ok_or(format!("no view {view}"))?; let t = Instant::now(); let png = sheet(&rig, &parts, v, &cells, w, h, rays)?; let o = opt("--out").unwrap_or(".".into()); let file = if o.ends_with(".png") { o.into() } else { std::fs::create_dir_all(&o).map_err(|e| e.to_string())?; Path::new(&o).join(format!("{name}.png")) }; std::fs::write(&file, png).map_err(|e| e.to_string())?; println!("{} in {:.1} s", file.display(), t.elapsed().as_secs_f64()); Ok(()) };
            let row = |s: &str| -> Result<Vec<Cell>, String> { Ok(slots.get(s).ok_or(format!("no slot {s}"))?.iter().map(|v| { let mut p = pick.clone(); p.insert(s.into(), v.clone()); Cell { name: v.clone(), pick: p, pose: pose.clone() } }).collect()) };
            let view = opt("--view");
            if let Some(s) = opt("--slot") { shoot(&s, view.as_deref().unwrap_or(&s), row(&s)?)?; }
            else if args.iter().any(|a| a == "--mixes") { shoot("mixes", view.as_deref().ok_or("--view for the mixes")?, rig.mixes.iter().map(|(n, m)| Cell { name: n.clone(), pick: m.clone(), pose: pose.clone() }).collect())?; }
            else if let Some(v) = view { shoot(&v, &v, vec![Cell { name: String::new(), pick, pose }])?; }
            else { for v in rig.views.keys() { let cells = if slots.contains_key(v) { row(v)? } else { vec![Cell { name: String::new(), pick: pick.clone(), pose: pose.clone() }] }; shoot(v, v, cells)?; } }
        }
        c => return Err(format!("unknown command {c}\n{HELP}")),
    }
    Ok(())
}
