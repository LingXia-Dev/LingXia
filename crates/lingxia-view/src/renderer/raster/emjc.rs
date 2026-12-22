//! `emjc` sbix images, the system emoji font's format on iOS: an `emj1` header, then an LZFSE
//! stream of alpha, one predictor per row, zigzagged colour residuals and a bias appendix.

/// The image's width, height and straight RGBA pixels.
pub(super) fn decode(data: &[u8]) -> Option<(u16, u16, Vec<[u8; 4]>)> {
    let field = |at: usize| Some(u16::from_le_bytes([*data.get(at)?, *data.get(at + 1)?]));
    if data.get(..4)? != b"emj1" {
        return None;
    }
    let (w, h, extra) = (field(8)?, field(10)?, usize::from(field(12)?));
    let (width, height) = (usize::from(w), usize::from(h));
    let pixels = width * height;
    if pixels == 0 || pixels > 1 << 22 {
        return None;
    }
    let colors = pixels * 3;
    let raw = lzfse(data.get(16..)?, pixels + height + colors + extra)?;
    let (alpha, rest) = raw.split_at(pixels);
    let (filters, rest) = rest.split_at(height);
    let (residuals, appendix) = rest.split_at(colors);

    // Each appendix byte skips `a / 4` channels and biases the next by `128 * (a % 4)`.
    let mut v = vec![0i32; colors];
    let mut at = 0;
    for a in appendix {
        at += usize::from(a / 4);
        let Some(slot) = v.get_mut(at) else { break };
        *slot = 128 * i32::from(a % 4);
        at += 1;
    }
    let mut out = Vec::with_capacity(pixels);
    for (y, &filter) in filters.iter().enumerate() {
        for x in 0..width {
            let i = y * width + x;
            for c in 0..3 {
                let r = i32::from(residuals[i * 3 + c]);
                let bias = v[i * 3 + c];
                v[i * 3 + c] = if r & 1 == 1 {
                    -(r >> 1) - bias
                } else {
                    (r >> 1) + bias
                };
            }
            let left = (x > 0).then(|| i - 1);
            let up = (y > 0).then(|| i - width);
            let at = |n: usize| [v[n * 3], v[n * 3 + 1], v[n * 3 + 2]];
            // Row predictors: none, the nearer-gradient neighbour, left, up, their mean.
            let predicted = match (filter, left, up) {
                (2, Some(l), _) | (1 | 4, Some(l), None) => at(l),
                (3, _, Some(u)) | (1 | 4, None, Some(u)) => at(u),
                (1, Some(l), Some(u)) => {
                    let corner = v[(u - 1) * 3];
                    at(if (v[l * 3] - corner).abs() < (v[u * 3] - corner).abs() {
                        u
                    } else {
                        l
                    })
                }
                (4, Some(l), Some(u)) => {
                    let (l, u) = (at(l), at(u));
                    [0, 1, 2].map(|c| (l[c] + u[c] + 1) / 2)
                }
                _ => [0; 3],
            };
            for (c, p) in predicted.into_iter().enumerate() {
                v[i * 3 + c] += p;
            }
            let [base, p, q] = [v[i * 3], v[i * 3 + 1], v[i * 3 + 2]];
            // The colour transform splits `p` and `q` into two halves by truncating division.
            let halves = |n: i32| {
                if n < 0 {
                    (n / 2, (n + 1) / 2)
                } else {
                    ((n + 1) / 2, n / 2)
                }
            };
            let ((pa, pb), (qa, qb)) = (halves(p), halves(q));
            let byte = |n: i32| n.rem_euclid(257) as u8;
            out.push([
                byte(base + pa - qb),
                byte(base + qa),
                byte(base - pb - qb),
                alpha[i],
            ]);
        }
    }
    Some((w, h, out))
}

/// Exactly `len` bytes inflated from LZFSE `data`. Only Apple's fonts carry `emjc`, and Apple
/// systems decode LZFSE natively.
#[cfg(target_vendor = "apple")]
fn lzfse(data: &[u8], len: usize) -> Option<Vec<u8>> {
    #[link(name = "compression")]
    unsafe extern "C" {
        fn compression_decode_buffer(
            dst: *mut u8,
            dst_size: usize,
            src: *const u8,
            src_size: usize,
            scratch: *mut std::ffi::c_void,
            algorithm: i32,
        ) -> usize;
    }
    const COMPRESSION_LZFSE: i32 = 0x801;
    // One spare byte tells a longer stream from an exact one.
    let mut out = vec![0u8; len + 1];
    // SAFETY: both buffers are valid for the sizes passed; a null scratch makes it allocate.
    let n = unsafe {
        compression_decode_buffer(
            out.as_mut_ptr(),
            out.len(),
            data.as_ptr(),
            data.len(),
            std::ptr::null_mut(),
            COMPRESSION_LZFSE,
        )
    };
    (n == len).then(|| {
        out.truncate(len);
        out
    })
}

#[cfg(not(target_vendor = "apple"))]
fn lzfse(_: &[u8], _: usize) -> Option<Vec<u8>> {
    None
}
