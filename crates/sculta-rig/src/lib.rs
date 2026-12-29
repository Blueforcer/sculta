//! Whole machines out of Sculta parts: joints that move, slots with variants, pictures and checks.
//! The kernel stays as upstream has it, so new versions merge without trouble.
// Lines are long and dense on purpose, these three only object to that
#![allow(clippy::possible_missing_else, clippy::needless_range_loop, clippy::nonminimal_bool)]
pub mod bvh;
pub mod check;
pub mod rig;
pub mod shot;

pub type V = [f64; 3];
#[inline]
pub fn sub(a: V, b: V) -> V { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
#[inline]
pub fn add(a: V, b: V) -> V { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
#[inline]
pub fn mul(a: V, k: f64) -> V { [a[0] * k, a[1] * k, a[2] * k] }
#[inline]
pub fn dot(a: V, b: V) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
#[inline]
pub fn cross(a: V, b: V) -> V { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
#[inline]
pub fn len(a: V) -> f64 { dot(a, a).sqrt() }
#[inline]
pub fn unit(a: V) -> V { let l = len(a); if l > 0.0 { mul(a, 1.0 / l) } else { a } }

/// Run `f` over `0..n` on all cores but one, results in order.
pub fn parallel<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let next = AtomicUsize::new(0);
    let cores = std::thread::available_parallelism().map_or(1, |c| c.get().saturating_sub(1).max(1)).min(n.max(1));
    let mut all: Vec<(usize, T)> = std::thread::scope(|s| {
        let hands: Vec<_> = (0..cores).map(|_| s.spawn(|| { let mut out = Vec::new(); loop { let i = next.fetch_add(1, Ordering::Relaxed); if i >= n { return out; } out.push((i, f(i))); } })).collect();
        hands.into_iter().flat_map(|h| h.join().expect("worker thread")).collect()
    });
    all.sort_by_key(|a| a.0);
    all.into_iter().map(|a| a.1).collect()
}
