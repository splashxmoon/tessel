//! Keeping work: what a project is, where unsaved work lives, and how files
//! are written.
//!
//! Every model that is open has a folder of its own in the app's data, from
//! its first moment. What a person does goes there by itself, a moment after
//! they do it, so a crash or a power cut costs at most the last half second.
//! A `.tessel` file is that folder packed into one file. An older `.rhai` file
//! is the model's script alone, and opens and saves as it always did.
pub mod desk;
pub mod disk;
pub mod pack;
pub mod trouble;

/// The air of a wind tunnel run, back from the bytes the window is given.
pub(crate) fn app_field(b: &[u8]) -> Option<crate::cfd::Field> {
    let four = |i: usize| <[u8; 4]>::try_from(b.get(i * 4..i * 4 + 4)?).ok();
    let whole = |i| Some(u32::from_le_bytes(four(i)?) as usize);
    let part = |i| Some(f32::from_le_bytes(four(i)?));
    let dims = [whole(0)?, whole(1)?, whole(2)?];
    let n = dims[0].checked_mul(dims[1])?.checked_mul(dims[2])?;
    let body = b.get(28..)?;
    if n == 0 || Some(body.len()) != n.checked_mul(16) {
        return None;
    }
    let data = body
        .chunks_exact(16)
        .map(|c| [0, 4, 8, 12].map(|i| f32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]])));
    Some(crate::cfd::Field {
        origin: [part(3)?, part(4)?, part(5)?],
        cell: part(6)?,
        dims,
        data: data.collect(),
    })
}

pub(crate) fn base64(d: &[u8]) -> String {
    const C: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(d.len().div_ceil(3) * 4);
    for c in d.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - c.len()));
        for k in 0..4 {
            let at = (n >> (18 - 6 * k)) as usize & 63;
            out.push(if k <= c.len() { C[at] as char } else { '=' });
        }
    }
    out
}
