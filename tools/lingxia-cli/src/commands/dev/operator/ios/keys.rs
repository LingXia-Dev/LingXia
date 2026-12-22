//! The key of one iOS start. The runner's environment ends up in Xcode's
//! result bundle, so only public keys go through it.

use crate::commands::dev::operator::frame::hex;
use lingxia_control_protocol::system_dialog::IOS_OPERATOR_PROTOCOL;
use sha2::Sha256;
use x25519_dalek::{PublicKey, StaticSecret};

/// `DialogOperator.swift` prints it once, after it listens.
const READY: &str = "LINGXIA-DIALOG-OPERATOR";
const SALT: &[u8] = b"lingxia dialog operator ios";

pub(super) struct StartKey {
    secret: StaticSecret,
    pub port: u16,
    /// Tags this start's ready line.
    pub nonce: String,
}

impl StartKey {
    pub(super) fn new(secret: [u8; 32], port: u16) -> Self {
        let mut nonce = [0u8; 16];
        rand::Rng::fill_bytes(&mut rand::rng(), &mut nonce);
        Self {
            secret: StaticSecret::from(secret),
            port,
            nonce: hex(&nonce),
        }
    }

    pub(super) fn public(&self) -> [u8; 32] {
        PublicKey::from(&self.secret).to_bytes()
    }

    /// The frames' key, or `None` for a peer key that gives no secret.
    pub(super) fn frame_key(&self, peer: [u8; 32], build: &str) -> Option<[u8; 32]> {
        let shared = self.secret.diffie_hellman(&PublicKey::from(peer));
        if !shared.was_contributory() {
            return None;
        }
        let info = [
            &self.public()[..],
            &peer,
            &self.port.to_be_bytes(),
            build.as_bytes(),
            &IOS_OPERATOR_PROTOCOL.to_be_bytes(),
        ]
        .concat();
        let mut key = [0u8; 32];
        hkdf::Hkdf::<Sha256>::new(Some(SALT), shared.as_bytes())
            .expand(&info, &mut key)
            .expect("32 bytes is a valid length");
        Some(key)
    }

    /// The runner's public key, when `line` is this start's ready line.
    pub(super) fn ready_line(&self, line: &str) -> Option<[u8; 32]> {
        let rest = &line[line.find(READY)? + READY.len()..];
        let mut words = rest.split_whitespace();
        if words.next()? != self.nonce {
            return None;
        }
        let digits = words.next().filter(|word| word.len() == 64)?;
        let mut key = [0u8; 32];
        for (byte, at) in key.iter_mut().zip((0..64).step_by(2)) {
            *byte = u8::from_str_radix(digits.get(at..at + 2)?, 16).ok()?;
        }
        words.next().is_none().then_some(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ends_derive_one_key_and_nothing_else_does() {
        let cli = StartKey::new([7; 32], 50000);
        let runner = StaticSecret::from([9; 32]);
        let peer = PublicKey::from(&runner).to_bytes();
        let key = cli.frame_key(peer, "b1").unwrap();
        // As the runner derives it: its own exchange, the CLI's public key first.
        let shared = runner.diffie_hellman(&PublicKey::from(cli.public()));
        let mut info = cli.public().to_vec();
        info.extend(peer);
        info.extend(50000u16.to_be_bytes());
        info.extend(b"b1");
        info.extend(1u32.to_be_bytes());
        let mut theirs = [0u8; 32];
        hkdf::Hkdf::<Sha256>::new(Some(b"lingxia dialog operator ios"), shared.as_bytes())
            .expand(&info, &mut theirs)
            .unwrap();
        assert_eq!(key, theirs);

        assert_ne!(cli.frame_key(peer, "b2").unwrap(), key, "another build");
        let port = StartKey::new([7; 32], 50001);
        assert_ne!(port.frame_key(peer, "b1").unwrap(), key, "another port");
        let other = PublicKey::from(&StaticSecret::from([8; 32])).to_bytes();
        assert_ne!(cli.frame_key(other, "b1").unwrap(), key, "another runner");
    }

    #[test]
    fn a_peer_key_that_gives_no_secret_is_refused() {
        let cli = StartKey::new([7; 32], 50000);
        assert_eq!(cli.frame_key([0; 32], "b1"), None);
        let mut one = [0; 32];
        one[0] = 1;
        assert_eq!(cli.frame_key(one, "b1"), None);
    }

    #[test]
    fn only_this_starts_ready_line_is_read() {
        let cli = StartKey::new([7; 32], 50000);
        let digits = hex(&[0xab; 32]);
        let line = format!("{READY} {} {digits}", cli.nonce);
        assert_eq!(cli.ready_line(&line), Some([0xab; 32]));
        assert_eq!(
            cli.ready_line(&format!("t = 1s {line}\r")),
            Some([0xab; 32])
        );
        for bad in [
            format!("{READY} {} {digits}", "0".repeat(32)),
            format!("{READY} {} {}", cli.nonce, &digits[2..]),
            format!("{READY} {} {}zz", cli.nonce, &digits[2..]),
            format!("{line} more"),
            digits,
        ] {
            assert_eq!(cli.ready_line(&bad), None, "{bad}");
        }
    }
}
