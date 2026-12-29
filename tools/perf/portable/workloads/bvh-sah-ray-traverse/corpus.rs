use super::{Beam, Bounds, Item, Tree};
use bvh::ray::Ray;
use nalgebra::{Point3, Vector3};
use std::{fs, path::Path};

pub const SIZES: [usize; 4] = [32768, 32768, 131072, 131072];
pub const BATCH: usize = 65536;
pub const RANGES: usize = 16384;

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 * (1.0 / 16777216.0)
    }

    fn vec(&mut self, extent: f32) -> Vector3<f32> {
        Vector3::from_fn(|_, _| (self.unit() * 2.0 - 1.0) * extent)
    }
}

fn pair(out: &mut Vec<u8>, a: Vector3<f32>, b: Vector3<f32>) {
    for x in a.iter().chain(b.iter()) {
        out.extend(x.to_le_bytes());
    }
}

struct Guard {
    tree: Tree,
    padded: Vec<Item>,
    boxes: Vec<Bounds>,
}

impl Guard {
    fn new(boxes: Vec<Bounds>) -> Self {
        let pad = Vector3::repeat(0.0001);
        let mut padded: Vec<_> = boxes
            .iter()
            .enumerate()
            .map(|(i, b)| Item {
                id: i as u32,
                node: 0,
                bounds: Bounds::with_bounds(b.min - pad, b.max + pad),
            })
            .collect();
        Self {
            tree: Tree::build(&mut padded),
            padded,
            boxes,
        }
    }

    fn clear(&self, ray: &Beam) -> bool {
        let mut first = f64::INFINITY;
        for item in self.tree.traverse_iterator(ray, &self.padded) {
            let b = &self.boxes[item.id as usize];
            let mut lo = 0.0f64;
            let mut hi = f64::INFINITY;
            for k in 0..3 {
                let t = |x: f32| {
                    (f64::from(x) - f64::from(ray.origin[k])) / f64::from(ray.direction[k])
                };
                let a = t(b.min[k]);
                let z = t(b.max[k]);
                lo = lo.max(a.min(z));
                hi = hi.min(a.max(z));
            }
            if (hi - lo).abs() <= 0.00002 {
                return false;
            }
            if hi > lo {
                if (lo - first).abs() <= 0.00002 {
                    return false;
                }
                first = first.min(lo);
            }
        }
        true
    }

    fn clear_range(&self, q: &Bounds) -> bool {
        self.tree.traverse_iterator(q, &self.padded).all(|item| {
            let b = &self.boxes[item.id as usize];
            (0..3).all(|k| b.min[k] != q.max[k] && b.max[k] != q.min[k])
        })
    }
}

pub fn generate(dir: &Path) {
    let mut rng = SplitMix64(0x42564833);
    let mut scenes = vec![];
    let mut guards = vec![];
    for (i, n) in SIZES.into_iter().enumerate() {
        let centers: [_; 32] = std::array::from_fn(|_| rng.vec(7.5));
        let mut boxes = Vec::with_capacity(n);
        for j in 0..n {
            let c = if i % 2 == 0 {
                rng.vec(10.0)
            } else {
                centers[j % 32] + rng.vec(1.7)
            };
            let half = Vector3::repeat(0.035) + rng.vec(0.02);
            pair(&mut scenes, c - half, c + half);
            boxes.push(Bounds::with_bounds(
                Point3::from(c - half),
                Point3::from(c + half),
            ));
        }
        guards.push(Guard::new(boxes));
    }
    fs::write(dir.join("scenes.bin"), scenes).unwrap();
    let mut rays = vec![];
    for i in 0..BATCH {
        let x = (i % 256) as f32 - 127.5;
        let y = (i / 256) as f32 - 127.5;
        let origin = Point3::new(0.0, 0.0, -26.0);
        let direction = Vector3::new(x, y, 296.0);
        let mut ray = Ray::new(origin, direction);
        while !guards.iter().all(|g| g.clear(&ray)) {
            ray = Ray::new(origin, direction + rng.vec(0.125));
        }
        pair(&mut rays, ray.origin.coords, ray.direction);
    }
    while rays.len() < 2 * BATCH * 24 {
        let mut origin = rng.vec(12.0);
        let face = rng.next() % 6;
        origin[face as usize / 2] = if face % 2 == 0 { 12.0 } else { -12.0 };
        let ray = Ray::new(Point3::from(origin), rng.vec(13.0) - origin);
        if ray.direction.as_slice().contains(&0.0) || !guards.iter().all(|g| g.clear(&ray)) {
            continue;
        }
        pair(&mut rays, origin, ray.direction);
    }
    fs::write(dir.join("rays.bin"), rays).unwrap();
    let mut queries = vec![];
    while queries.len() < RANGES * 24 {
        let c = rng.vec(10.0);
        let half = Vector3::repeat(0.32) + rng.vec(0.23);
        let q = Bounds::with_bounds(Point3::from(c - half), Point3::from(c + half));
        if guards.iter().all(|g| g.clear_range(&q)) {
            pair(&mut queries, c - half, c + half);
        }
    }
    fs::write(dir.join("ranges.bin"), queries).unwrap();
    let mut negative = vec![];
    for i in 0..128 {
        let c = rng.vec(8.0);
        let half = Vector3::repeat(if i % 4 == 1 { 0.0 } else { 1.0 });
        pair(&mut negative, c - half, c + half);
        let mut o = c - Vector3::repeat(4.0);
        let mut v = Vector3::repeat(1.0);
        match i % 4 {
            1 => v[0] = -1.0,
            2 => o[i % 3] = f32::NAN,
            3 => v[i % 3] = f32::NAN,
            _ => (),
        }
        pair(&mut negative, o, v);
    }
    fs::write(dir.join("negative.bin"), negative).unwrap();
}
