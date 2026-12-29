# sculta-rig

Whole machines out of Sculta parts: joints that move, slots with variants, checks and pictures. It is an addition to this fork; the kernel differs from upstream in one function only (`render::encode_rgb_png`), so new versions of Sculta merge without trouble.

What it adds to Sculta:

- meshes of any size (up to 8 million faces, 1 GB a file), open surfaces included
- joints that hang on each other, controls that move several of them at once, mirrored sides, copies about an axis
- **check**: does anything run into anything in any position, do all variants of all slots fit together, does a part rise into the view of the pilot, width, triangles of the heaviest build
- **shot**: free camera with perspective, sun with soft shadows, lacquer, metal and light, bounced light; no graphics card, no window. The same input gives the same picture

```powershell
cargo build --release -p sculta-rig
sculta-rig check rig.json
sculta-rig shot rig.json --slot jets --out pics
sculta-rig shot rig.json --mixes --view rear --pose brake=1 --out pics/rear.png
sculta-rig stl rig.json --out stl
```

`check` ends with 1 when something is wrong. `sculta-rig --help` lists every option.

## rig.json

Files are named from the folder of `rig.json`. Lengths are in the units of the scripts, Z is up, the nose looks to -Y.

| Key | Meaning |
| --- | --- |
| `parts` | `id`, `file` (`.sculta` or `.stl`), `role` (its material); optional `slot` and `variant`, `mirror` (drawn at +X, made again at -X), `around` (`at`, `axis`, `n`), `joint`, `group`, `tris` (thin the mesh to about this many) |
| `materials` | per role `color`, `metal`, `rough`, `coat` (lacquer), `glow` |
| `joints` | `at`, `axis`, `slide` (else it turns, in degrees), `on` (the joint it hangs on) |
| `drivers` | controls: per joint the value at 0 and at 1 |
| `sweeps` | movements to check: values per control, every combination |
| `touch` | how deep parts may dip into each other before it counts |
| `may_touch` | pairs that are left out, by part, slot, `slot/variant` or `*` |
| `eye` | `at`, `limit` (tangent of the height nothing in front may pass, down is negative), `spread` (tangent to either side), `near`, `skip` |
| `width`, `budget`, `floor` | greatest width, triangles per `group` (`body` without one), height of the floor |
| `views`, `mixes` | cameras (`fov`, `eye`, `to`, `sun`) and whole builds (slot to variant) |

The first variant of a slot is the one shown when nothing else is picked. Parts that overlap at rest are only reported between variants of different slots; a movement counts when it brings parts deeper into each other than they are at rest.
