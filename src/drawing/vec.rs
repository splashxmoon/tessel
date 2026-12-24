//! A little vector maths in double precision.
use super::P3;

pub fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn mul(a: P3, k: f64) -> P3 {
    a.map(|x| x * k)
}
pub fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn len(a: P3) -> f64 {
    dot(a, a).sqrt()
}
pub fn unit(a: P3) -> P3 {
    mul(a, 1.0 / len(a).max(1e-300))
}
/// The same direction, or its opposite, so that both ways round agree.
pub fn led(a: P3) -> P3 {
    let k = (0..3)
        .max_by(|i, j| {
            (a[*i].abs() + 1e-6 * *j as f64).total_cmp(&(a[*j].abs() + 1e-6 * *i as f64))
        })
        .unwrap_or(2);
    if a[k] < 0.0 { mul(a, -1.0) } else { a }
}
