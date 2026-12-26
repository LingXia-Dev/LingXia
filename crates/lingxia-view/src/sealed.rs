//! Cache files that carry a hash of their body, so that a damaged one is never used. Against
//! damage only: whoever can change the body can change the hash as well.
use sha2::{Digest, Sha256};

const HASH: usize = 32;

/// `head`, the hash of `body` and `body`.
pub(crate) fn seal(head: &[&[u8]], body: &[u8]) -> Vec<u8> {
    let head = head.concat();
    let mut data = Vec::with_capacity(head.len() + HASH + body.len());
    data.extend_from_slice(&head);
    data.extend_from_slice(&Sha256::digest(body));
    data.extend_from_slice(body);
    data
}

/// The body of what [`seal`] wrote under the same `head`; `None` when a byte differs.
pub(crate) fn unseal<'a>(head: &[&[u8]], data: &'a [u8]) -> Option<&'a [u8]> {
    let mut rest = data;
    for part in head {
        rest = rest.strip_prefix(*part)?;
    }
    let (hash, body) = rest.split_at_checked(HASH)?;
    (hash == &Sha256::digest(body)[..]).then_some(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_whole_file_under_its_own_head_opens() {
        let data = seal(&[b"MAGIC", b"key"], b"body");
        assert_eq!(unseal(&[b"MAGIC", b"key"], &data), Some(&b"body"[..]));
        assert_eq!(unseal(&[b"MAGIC", b"kez"], &data), None);
        for at in 0..data.len() {
            assert_eq!(
                unseal(&[b"MAGIC", b"key"], &data[..at]),
                None,
                "cut at {at}"
            );
            let mut damaged = data.clone();
            damaged[at] ^= 1;
            assert_eq!(
                unseal(&[b"MAGIC", b"key"], &damaged),
                None,
                "changed at {at}"
            );
        }
    }
}
