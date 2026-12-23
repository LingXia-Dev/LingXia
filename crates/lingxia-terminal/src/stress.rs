//! What no list of cases covers: output nobody wrote, and how fast ordinary output is read.

use crate::alacritty_vt::{FrameUpdate, VtScreen};

/// A fixed sequence, so that a failure can be repeated from its seed.
struct Random(u64);

impl Random {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % below as u64) as usize
    }
}

const PIECES: &[&[u8]] = &[
    b"hello world ",
    b"\r\n",
    b"\n\n\n",
    b"\t",
    b"\x08",
    "中文😀e\u{301}\u{200d}".as_bytes(),
    b"\x1b[31;1;4:3m",
    b"\x1b[38;2;1;2;3m",
    b"\x1b[0m",
    b"\x1b[H",
    b"\x1b[2J",
    b"\x1b[3J",
    b"\x1b[J",
    b"\x1b[K",
    b"\x1b[5;3r",
    b"\x1b[2;9r",
    b"\x1b[r",
    b"\x1b[99999;99999H",
    b"\x1b[65535A",
    b"\x1b[4L",
    b"\x1b[9M",
    b"\x1b[7P",
    b"\x1b[7@",
    b"\x1b[3S",
    b"\x1b[3T",
    b"\x1b[?1049h",
    b"\x1b[?1049l",
    b"\x1b[?2026h",
    b"\x1b[?2026l",
    b"\x1b[?1000;1006;1004;2004h",
    b"\x1b[>31u",
    b"\x1b[<9u",
    b"\x1b[=5;2u",
    b"\x1b[?u",
    b"\x1b[6n",
    b"\x1b[c",
    b"\x1b[14t",
    b"\x1b[!p",
    b"\x1bc",
    b"\x1b7\x1b8",
    b"\x1bM",
    b"\x1b]0;title\x07",
    b"\x1b]7;file:///tmp/a%20b\x07",
    b"\x1b]8;;https://example.com\x07link\x1b]8;;\x07",
    b"\x1b]10;?\x07",
    b"\x1b]4;1;rgb:ff/00/00\x07",
    b"\x1b]52;c;aGk=\x07",
    b"\x1b]9;4;1;40\x07",
    b"\x1b]133;A\x07$ \x1b]133;B\x07",
    b"\x1b]133;C;cmdline_url=ls%20-a\x07",
    b"\x1b]133;D;1\x07",
    b"\x1b]7501;state=working:id=a/b:progress=3\x07",
    b"\x1b]7501;state=clear\x1b\\",
    b"\x1b_Ga=T,f=24,s=1,v=1;AAAA\x1b\\",
    b"\x1b_Ga=T,f=32,s=9999,v=9999;AAAA\x1b\\",
    b"\x1b_Ga=d\x1b\\",
    b"\x1bP$qm\x1b\\",
    b"\x1b]unfinished",
    b"\x1b[1;2;3",
    b"\xff\xfe\xc3",
];

fn output(random: &mut Random, pieces: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for _ in 0..pieces {
        match random.next(8) {
            0 => out.extend((0..random.next(12)).map(|_| random.next(256) as u8)),
            _ => out.extend_from_slice(PIECES[random.next(PIECES.len())]),
        }
    }
    out
}

/// Asks for everything a host asks for.
fn read_all(screen: &VtScreen, random: &mut Random) {
    screen.scroll_viewport_delta(random.next(60) as isize - 30);
    screen.frame(random.next(3) as u64);
    let text = screen.screen_text();
    assert!(
        text.rows
            .iter()
            .all(|row| row.columns.len() == row.text.encode_utf16().count())
    );
    screen.text_view(None, 50);
    screen.scroll_to_command(random.next(2) == 0);
    screen.command_output(None);
}

#[test]
fn no_output_brings_the_engine_down() {
    for seed in 1..=300_u64 {
        let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let screen = VtScreen::new_with_options(80, 24, None, None, Some(200));
        for _ in 0..12 {
            let bytes = output(&mut random, 40);
            let mut rest = &bytes[..];
            while !rest.is_empty() {
                let (chunk, later) = rest.split_at((random.next(64) + 1).min(rest.len()));
                screen.feed(chunk);
                rest = later;
            }
            read_all(&screen, &mut random);
            let size = (random.next(120) as u16 + 1, random.next(40) as u16 + 1);
            screen.resize(size.0, size.1, 8, 16).expect("resize");
        }
    }
}

#[test]
fn where_the_output_is_cut_does_not_matter() {
    for seed in 1..=150_u64 {
        let bytes = output(&mut Random(seed.wrapping_mul(0x2545_f491_4f6c_dd1d)), 60);
        let whole = VtScreen::new_with_options(60, 20, None, None, None);
        whole.feed(&bytes);
        let cut = VtScreen::new_with_options(60, 20, None, None, None);
        for byte in &bytes {
            cut.feed(std::slice::from_ref(byte));
        }
        assert_eq!(whole.screen_text(), cut.screen_text(), "seed {seed}");
        assert_eq!(whole.keyboard_flags(), cut.keyboard_flags(), "seed {seed}");
    }
}

/// `cargo test --release -p lingxia-terminal -- --ignored --nocapture throughput`
#[test]
#[ignore = "a measurement"]
fn throughput() {
    let plain = b"the quick brown fox jumps over the lazy dog 0123456789\r\n".to_vec();
    let colour =
        b"\x1b[32mok\x1b[0m \x1b[1;38;5;208mwarn\x1b[0m \x1b[48;2;9;9;9mbg\x1b[0m\r\n".to_vec();
    let unicode = "编译完成 ✓ 用时 3 秒 🎉 café\r\n".as_bytes().to_vec();
    let screen_update = b"\x1b[?2026h\x1b[H\x1b[2Krow\x1b[10;5H\x1b[7mx\x1b[0m\x1b[?2026l".to_vec();
    for (name, line) in [
        ("plain", plain),
        ("colour", colour),
        ("unicode", unicode),
        ("screen updates", screen_update),
    ] {
        let bytes = line.repeat(32 * 1024 * 1024 / line.len());
        let screen = VtScreen::new_with_options(120, 40, None, None, Some(10_000));
        let started = std::time::Instant::now();
        let mut generation = 0;
        // A reader's chunks, and a frame after every megabyte.
        for (index, chunk) in bytes.chunks(64 * 1024).enumerate() {
            screen.feed(chunk);
            if index % 16 == 0 {
                generation = match std::hint::black_box(screen.frame(generation)) {
                    FrameUpdate::Unchanged { generation } => generation,
                    FrameUpdate::Changed(frame) => frame.generation,
                };
            }
        }
        let rate = bytes.len() as f64 / 1e6 / started.elapsed().as_secs_f64();
        println!("{name}: {rate:.0} MB/s");
    }
}
