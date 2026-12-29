mod corpus;
use bvh::{
    aabb::{Aabb, Bounded, IntersectsAabb},
    bounding_hierarchy::{BHShape, BoundingHierarchy},
    bvh::Bvh,
    ray::Ray,
};
use corpus::{BATCH, RANGES, SIZES};
use nalgebra::{Point3, Vector3};
use std::{
    cell::Cell,
    env,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    time::Instant,
};

type Bounds = Aabb<f32, 3>;
type Beam = Ray<f32, 3>;
type Tree = Bvh<f32, 3>;
type Hit = (u32, f32);
const MISS: Hit = (u32::MAX, 0.0);

struct Item {
    id: u32,
    bounds: Bounds,
    node: usize,
}

impl Bounded<f32, 3> for Item {
    fn aabb(&self) -> Bounds {
        self.bounds
    }
}

impl BHShape<f32, 3> for Item {
    fn set_bh_node_index(&mut self, idx: usize) {
        self.node = idx;
    }
    fn bh_node_index(&self) -> usize {
        self.node
    }
}

fn read(dir: &Path, file: &str, count: usize) -> Vec<[f32; 6]> {
    let bytes = fs::read(dir.join(file)).unwrap();
    assert_eq!(bytes.len(), count * 24);
    bytes
        .chunks_exact(24)
        .map(|p| {
            std::array::from_fn(|i| f32::from_le_bytes(p[4 * i..4 * i + 4].try_into().unwrap()))
        })
        .collect()
}

fn bounds(p: &[f32; 6]) -> Bounds {
    Aabb::with_bounds(Point3::from_slice(&p[..3]), Point3::from_slice(&p[3..]))
}

fn ray(p: &[f32; 6]) -> Beam {
    let direction = Vector3::from_row_slice(&p[3..]);
    Ray {
        origin: Point3::from_slice(&p[..3]),
        direction,
        inv_direction: direction.map(|x| 1.0 / x),
    }
}

struct Pruned<'a> {
    ray: &'a Beam,
    until: Cell<f32>,
}

impl IntersectsAabb<f32, 3> for Pruned<'_> {
    fn intersects_aabb(&self, b: &Bounds) -> bool {
        self.ray
            .intersection_slice_for_aabb(b)
            .is_some_and(|(t, _)| t <= self.until.get())
    }
}

fn closest(tree: &Tree, items: &[Item], r: &Beam) -> Hit {
    let q = Pruned {
        ray: r,
        until: Cell::new(f32::INFINITY),
    };
    let mut best = MISS;
    for item in tree.traverse_iterator(&q, items) {
        let t = r.intersection_slice_for_aabb(&item.bounds).unwrap().0;
        if t < q.until.get() || t == q.until.get() && item.id < best.0 {
            best = (item.id, t);
            q.until.set(t);
        }
    }
    best
}

fn sorted(hits: &[&Item]) -> Vec<u32> {
    let mut ids: Vec<_> = hits.iter().map(|item| item.id).collect();
    ids.sort_unstable();
    assert!(ids.windows(2).all(|p| p[0] < p[1]));
    ids
}

fn record(out: &mut Vec<u8>, ids: &[u32]) {
    out.extend((ids.len() as u32).to_le_bytes());
    for id in ids {
        out.extend(id.to_le_bytes());
    }
}

fn negatives(dir: &Path) {
    for (i, p) in read(dir, "negative.bin", 256).chunks_exact(2).enumerate() {
        let mut items = vec![];
        if i % 4 != 0 {
            items.push(Item {
                id: 0,
                bounds: bounds(&p[0]),
                node: 0,
            });
        }
        let tree = Bvh::build(&mut items);
        let r = ray(&p[1]);
        assert_eq!(closest(&tree, &items, &r), MISS);
        assert!(tree.traverse(&r, &items).is_empty());
    }
}
fn control(dir: Option<&Path>, cmd: &[u8]) {
    if let Some(dir) = dir {
        OpenOptions::new()
            .write(true)
            .open(dir.join("perf.ctl"))
            .unwrap()
            .write_all(cmd)
            .unwrap();
        let mut ack = [0; 5];
        File::open(dir.join("perf.ack"))
            .unwrap()
            .read_exact(&mut ack)
            .unwrap();
        assert_eq!(&ack, b"ack\n\0");
    }
}

fn sha(data: &[u8]) -> String {
    let mut child = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()[..64].to_string()
}

fn main() {
    let args: Vec<_> = env::args().collect();
    let dir = Path::new(&args[1]);
    let op = args[2].as_str();
    if op == "generate" {
        return corpus::generate(dir);
    }
    let fifo = args
        .get(3)
        .map(Path::new)
        .filter(|p| p.join("perf.ctl").exists());
    let verify = op == "verify";
    if verify {
        negatives(dir);
    }
    let raw = read(dir, "scenes.bin", SIZES.iter().sum());
    let rays: Vec<_> = read(dir, "rays.bin", BATCH * 2).iter().map(ray).collect();
    let ranges: Vec<_> = read(dir, "ranges.bin", RANGES).iter().map(bounds).collect();
    let mut offset = 0;
    let mut out = vec![];
    let mut distances = vec![];
    let mut ns = 0;
    for n in SIZES {
        let mut items: Vec<_> = raw[offset..offset + n]
            .iter()
            .enumerate()
            .map(|(i, p)| Item {
                id: i as u32,
                bounds: bounds(p),
                node: 0,
            })
            .collect();
        offset += n;
        let mut timed = |job: &mut dyn FnMut()| {
            control(fifo, b"enable\n");
            let start = Instant::now();
            job();
            ns += start.elapsed().as_nanos();
            control(fifo, b"disable\n");
        };
        let tree = if op == "build" {
            let mut built = None;
            timed(&mut || built = Some(Bvh::build(&mut items)));
            built.unwrap()
        } else {
            Bvh::build(&mut items)
        };
        let flat = verify.then(|| tree.flatten());
        if verify || op == "build" {
            let world = Bounds::with_bounds(Point3::from([-11.0; 3]), Point3::from([11.0; 3]));
            let ids = sorted(&tree.traverse(&world, &items));
            assert!(ids.iter().copied().eq(0..n as u32));
            record(&mut out, &ids);
        }
        let mut nearest = Vec::with_capacity(2 * BATCH);
        if verify || op == "coherent" || op == "incoherent" {
            let batch = match op {
                "coherent" => &rays[..BATCH],
                "incoherent" => &rays[BATCH..],
                _ => &rays[..],
            };
            timed(&mut || {
                for r in batch {
                    nearest.push(closest(&tree, &items, r));
                }
            });
            for (id, t) in &nearest {
                out.extend(id.to_le_bytes());
                out.extend(t.to_le_bytes());
                if verify {
                    distances.extend(t.to_le_bytes());
                }
            }
        }
        if verify || op == "all" || op == "range" {
            let mut ray_hits = Vec::with_capacity(rays.len());
            let mut overlaps = Vec::with_capacity(ranges.len());
            if verify || op == "all" {
                timed(&mut || {
                    for r in &rays {
                        ray_hits.push(tree.traverse(r, &items));
                    }
                });
            }
            if verify || op == "range" {
                timed(&mut || {
                    for b in &ranges {
                        overlaps.push(tree.traverse(b, &items));
                    }
                });
            }
            for (i, hits) in ray_hits.iter().enumerate() {
                let ids = sorted(hits);
                if let Some(flat) = &flat {
                    assert_eq!(ids, sorted(&flat.traverse(&rays[i], &items)));
                    let mut ts: Vec<_> = hits
                        .iter()
                        .map(|item| {
                            let (lo, hi) =
                                rays[i].intersection_slice_for_aabb(&item.bounds).unwrap();
                            assert!(lo < hi, "grazing {n} {i}");
                            (lo, item.id)
                        })
                        .collect();
                    ts.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
                    assert!(ts.len() < 2 || ts[0].0 < ts[1].0, "tie {n} {i}");
                    assert_eq!(nearest[i], ts.first().map_or(MISS, |&(t, id)| (id, t)));
                }
                record(&mut out, &ids);
            }
            for (i, hits) in overlaps.iter().enumerate() {
                let ids = sorted(hits);
                if let Some(flat) = &flat {
                    assert_eq!(ids, sorted(&flat.traverse(&ranges[i], &items)));
                }
                record(&mut out, &ids);
            }
            if verify {
                eprintln!(
                    "items={n} closest={} all={} range={} nodes={} node_bytes={}",
                    nearest.iter().filter(|h| **h != MISS).count(),
                    ray_hits.iter().map(Vec::len).sum::<usize>(),
                    overlaps.iter().map(Vec::len).sum::<usize>(),
                    tree.nodes.len(),
                    std::mem::size_of_val(&tree.nodes[..])
                );
            }
        }
    }
    let units = match op {
        "build" => offset,
        "coherent" | "incoherent" => BATCH * 4,
        "all" => BATCH * 8,
        "range" => RANGES * 4,
        "verify" => {
            fs::write(dir.join("peer.bin"), &out).unwrap();
            fs::write(dir.join("distances.bin"), distances).unwrap();
            out.len()
        }
        _ => panic!("invalid op"),
    };
    let digest = sha(&out);
    println!(r#"{{"op":"{op}","units":{units},"digest":"{digest}","kernel_ns":{ns}}}"#);
}
