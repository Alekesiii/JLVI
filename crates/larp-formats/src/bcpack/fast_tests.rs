//! (JLVI, from larp-amd PR #855 by SergeAx.) The fast-bcpack crate against
//! this file's decoder, bit for bit, and against the console's decoder (GDK
//! `BCPackDecompress`) on the streams the PR took from larpcity #1855 and
//! from Darner's BCPack regressions.

use fast_bcpack::encode;
use fast_bcpack::format::Mode;

use super::tests::{bc_params, build_stream};
use super::*;

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn fast(t: &Tables) -> &fast_bcpack::Tables {
    t.fast.as_ref().expect("the crate reads the built-in tables")
}

fn mode(bc: u8) -> Mode {
    match bc {
        1 => Mode::Bc1,
        3 => Mode::Bc3,
        4 => Mode::Bc4,
        5 => Mode::Bc5,
        6 => Mode::Bc6h,
        _ => Mode::Bc7,
    }
}

const FORMATS: [u8; 6] = [1, 3, 4, 5, 6, 7];

/// xorshift64, for the fuzz below.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[test]
fn fast_bcpack_is_on_unless_larp_fast_bcpack_is_0_or_the_old_bc7_reading_is_asked() {
    use std::ffi::OsStr;
    assert!(fast_wanted(None, false), "on by default");
    assert!(fast_wanted(Some(OsStr::new("1")), false));
    assert!(fast_wanted(Some(OsStr::new("")), false));
    assert!(!fast_wanted(Some(OsStr::new("0")), false), "LARP_FAST_BCPACK=0");
    assert!(!fast_wanted(None, true), "LARP_BCPACK_OLD_BC7=1 is an A/B of this file's decoder");
    assert!(!fast_wanted(Some(OsStr::new("1")), true));
}

const ISSUE_1855_BC1: &str = "101010101010101003030303030303030101204020204020010104100404100400000000000000000202051105051105101010100303030301010101010101010000000002020202";
const ISSUE_1855_BC4: &str = "101010101010101003030303030303030101010140404040010101011010101000000000000000000202020211111111101010100303030340404040101010100000000011111111";

/// larpcity #1855's streams: the crate decodes them to GDK
/// `BCPackDecompress`'s output, and `decode` takes the crate by default.
/// (JLVI 0.6.1) Until vodka v0.7.1 this file's decoder refused them; v0.7.1
/// lets a lane end with one or two trailing zero bytes left out (`legal_end`,
/// the same streams, vodka #470), so it now gives the same output, read as
/// vodka's `check_gdk_block` reads it (12 bytes of padding after the stream).
#[test]
fn decode_takes_the_bc1_and_bc4_streams_of_issue_1855_by_default() {
    assert!(fast_decoder(), "LARP_FAST_BCPACK=0 or LARP_BCPACK_OLD_BC7=1 is set for the tests");
    let t = Tables::builtin().unwrap();
    for (bc, packed, expected) in [(1, ISSUE_1855_BC1, "00000000aaaaaaaa"), (4, ISSUE_1855_BC4, "8080499224499224")] {
        let packed = unhex(packed);
        let mut out = [0; 8];
        decode(bc, &packed, &mut out, &t).unwrap();
        assert_eq!(out[..], unhex(expected)[..], "BC{bc}");
        let mut padded = packed.clone();
        padded.extend([0xff; 12]);
        let mut old = [0; 8];
        decode_impl(bc, &padded, &mut old, &t, true).unwrap();
        assert_eq!(old[..], unhex(expected)[..], "BC{bc}: this file's decoder");
    }
}

struct Case {
    bc: u8,
    name: &'static str,
    size: usize,
    hash: u64,
    packed: &'static str,
}

/// Synthetic streams from Darner's BCPack regressions (GPL-3.0-or-later,
/// https://git.gtahub.st/TrustNo1/Darner, `docs/bcpack.md`), each with the
/// length and FNV-1a hash of GDK `BCPackDecompress` output, as larp-amd
/// PR #855 carries them.
const GDK_CASES: &[Case] = &[
    Case {
        bc: 3,
        name: "bc3-ep1-ix92",
        size: 16,
        hash: 0x6959c6af874abaa5,
        packed: concat!(
            "101010101010101004040404040404040101011010101004000002080808080170e0000000000000",
            "c0200309090909020000021111111105101010100404040410040101080102020000000009020303",
            "11050202",
        ),
    },
    Case {
        bc: 3,
        name: "bc3-gdk-roundtrip-4",
        size: 4112,
        hash: 0x6de54e5a044a2261,
        packed: concat!(
            "dbdbdedddddddddc0303030303030303010101010101010104044810101010080c0ceb8d8d8d8d26",
            "2626a2e2e2e2e2aedddcdede0303030301010101100848488d26ebebe2aea2a2",
        ),
    },
    Case {
        bc: 3,
        name: "bc3-request",
        size: 1024,
        hash: 0x5de0ab2efdefac25,
        packed: concat!(
            "1f1f1f1f1f1f1f1f03830303030303030101010101010101083fa622222222101dff2e0a0a0a0a7c",
            "20f180c0c0c0c060131f1f1f1fe203030303010101012210a6a60a7c2e2ec060808013d213c213b2",
            "13a2139213821372136213521342133213221312130212f212e212d212c212b212a2129212821272",
            "126212521242123212221212120211f211e211d211c211b211a21192118211721162115211421132",
            "11221112110210f210e210d210c210b210a210921082107210621052104210321022101210021001",
        ),
    },
    Case {
        bc: 5,
        name: "bc5-ep1-ix92",
        size: 16,
        hash: 0x6d9df9ccaf4ea152,
        packed: concat!(
            "101010101010101004040404040404040101010110101010000002020808080870e0000000000000",
            "c0200303090909090000020211111111101010100404040410101010080808080000000009090909",
            "11111111",
        ),
    },
    Case {
        bc: 5,
        name: "bc5-gdk-roundtrip-1",
        size: 1024,
        hash: 0x8dd45b4f75066d25,
        packed: concat!(
            "90dbdededddddddd03030303030303030401010101010101000110100404040480007c7c06060606",
            "00826060a0a0a0a0ddddddddd003030303120101010180040404042d0606060601a0a0a0a0cfa1a1",
            "a1a1a1a1a1a1a1a1a1a01ff31e",
        ),
    },
    Case {
        bc: 5,
        name: "bc5-request",
        size: 1024,
        hash: 0x2d402e6ba5d6aea5,
        packed: concat!(
            "1f1f1f1f1f1f1f1f03830303030303030101010101010101083fa6a6222222221dff2e2e0a0a0a0a",
            "20f18080c0c0c0c0131f1f1f1fe20303030301010101222222220a0a0a0ac0c0c0c013d213c213b2",
            "13a2139213821372136213521342133213221312130212f212e212d212c212b212a2129212821272",
            "126212521242123212221212120211f211e211d211c211b211a21192118211721162115211421132",
            "11221112110210f210e210d210c210b210a210921082107210621052104210321022101210021001",
        ),
    },
    Case {
        bc: 6,
        name: "bc6-ep1-ix92",
        size: 16,
        hash: 0x0ea79b2452348c89,
        packed: concat!(
            "101010101010101004040404040404040101010101040404000002020201010170e0000000000000",
            "c0200303030202020000020202050505101010101010101004040404040404041010100101010104",
            "0808080202020201000000000000000009090903030303021111110202020205",
        ),
    },
    Case {
        bc: 6,
        name: "bc6-gdk-roundtrip-0",
        size: 512,
        hash: 0x5f48fa889a752ea5,
        packed: concat!(
            "1c11dedededcdcdc060303030303030344fe010101010101232e080808010101ffdb1d1d1d000000",
            "f835404040444444ffdddddddede9fdeec030303030305030101010101010111020202080810082a",
            "0101011d1dff1d165050504040ea40bb39187fb297276fd00a402c84237eaa2098847e5e8afad82f",
            "7e0c355329f27a82e4d89df1ba68702b5da49f5025d596e92060acc67e6c6f231a",
        ),
    },
    Case {
        bc: 6,
        name: "bc6-request",
        size: 1024,
        hash: 0x1f1924f92f74a325,
        packed: concat!(
            "1f1f1f1f1f1f1f1f03830303030303030101010101010101083fa6a6a61010101dff2e2e2e7c7c7c",
            "20f1808080606060131f1f1f1f1f1f1fe203030303030303010101010101011f222222a6a6a6a603",
            "0a0a0a2e2e2e2e01c0c0c080808080107c6013d213c213b213a21392138213721362135213421332",
            "13221312130212f212e212d212c212b212a2129212821272126212521242123212221212120211f2",
            "11e211d211c211b211a2119211821172116211521142113211221112110210f210e210d210c210b2",
            "10a210921082107210621052104210321022101210021001",
        ),
    },
    Case {
        bc: 6,
        name: "bc6-mode1-partition1",
        size: 16,
        hash: 0xdb8765aac1b58ce8,
        packed: concat!(
            "101010101010101004040404040404040101010101040404000002020201010102e0000000000000",
            "01200303030202020200020202050505101010101010101004040404040404041010100101010104",
            "0808080202020200000000000000000409090903030303091111110202020200",
        ),
    },
    Case {
        bc: 6,
        name: "bc6-mode11-partition0",
        size: 16,
        hash: 0x7f13062333c576ce,
        packed: concat!(
            "1010101010101010040404040404040401010101010404040000020202010101c050000000000000",
            "50100303030202020000020202050505101010101010101004040404040404041010100101010104",
            "0808080202020200000000000000005409090903030303001111110202020205",
        ),
    },
    Case {
        bc: 7,
        name: "bc7-ep1-ix92",
        size: 16,
        hash: 0x294124880dfc9244,
        packed: concat!(
            "101010101010101004040404040404040101010101010140000002020202024070e0000000000000",
            "c0200303030303410000020202020241101010101010101004040404040404044004100101010104",
            "4001080202020201000000000000000041020903030303024105110202020205",
        ),
    },
    Case {
        bc: 7,
        name: "bc7-gdk-roundtrip-0",
        size: 512,
        hash: 0xf645543ef6cbd325,
        packed: concat!(
            "1c10dededededede060303030303030301100101010101010c00080808080804ffc01d1d1d1d1d06",
            "f900404040404080fcdedcdddededede50d00303030303030a010101010101038004010208080801",
            "590600011d1d1d08848044504040401d23405023010077a7a7277ea7a7a7a77ea7a7a7a77ea7a7a7",
            "a77aa7a7a7a7baa7a7a7a79fa7a7a7a720a7a7a7a7a0a000",
        ),
    },
    Case {
        bc: 7,
        name: "bc7-request",
        size: 1024,
        hash: 0x774fba5eb1b54b25,
        packed: concat!(
            "1e1e1e1e1e1e1e1e03830a0a0a0a0a040101101010101070083f67676767671e1dff222222222248",
            "20f10e0e0e0e0ea2130202020202051ee2041e1e1e1e1e1e7003030a0a0a0a1e1e01021010101003",
            "4810256767676701a27c0322222222100560840e0e0e0e7c020202026013d213c213b213a2e3e3e3",
            "e3e3e3e313e3e3921382137213621352134213321322134d4d4d4d4d4d4d4d124d130212f212e212",
            "d212c212b212a2129229292929292929122929821272126212521242123212221212121f1f1f1f1f",
            "1f1f1f021f11f211e211d211c211b211a211921182a4a4a4a4a4a4a411a4a4721162115211421132",
            "112211121102109d9d9d9d9d9d9d9df29d10e210d210c210b210a210921082107210621052104210",
            "321022101210021001",
        ),
    },
    Case {
        bc: 7,
        name: "bc7-control100",
        size: 16,
        hash: 0x4d52b523c970c4f6,
        packed: concat!(
            "1010101010101010040404040404040401010101010101400000020202020240e070000000000000",
            "40900303030303410000020202020241101010101010101004040404040404044004100101010104",
            "4001080202020200000000000000002041020903030303184105110202020200",
        ),
    },
];

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}


/// The console's output: the crate gives GDK's bytes for each case, and so
/// does this file's decoder, with or without bytes after the stream.
#[test]
fn both_decoders_match_gdk_output_for_bc3_bc5_bc6h_and_bc7() {
    let t = Tables::builtin().unwrap();
    for case in GDK_CASES {
        let packed = unhex(case.packed);
        for suffix in [&[][..], &[0u8; 16][..], &[0xffu8; 16][..]] {
            let src = [&packed[..], suffix].concat();
            let mut out = vec![0; case.size];
            decode_fast(case.bc, &src, &mut out, fast(&t)).expect(case.name);
            assert_eq!(fnv(&out), case.hash, "{}: the crate, {} bytes after", case.name, suffix.len());
            let mut old = vec![0; case.size];
            decode_impl(case.bc, &src, &mut old, &t, true).expect(case.name);
            assert_eq!(fnv(&old), case.hash, "{}: this file's decoder, {} bytes after", case.name, suffix.len());
        }
    }
}

/// As this file's decoder: bytes after the stream are ignored; a stream one
/// byte short is refused, and the crate leaves the output untouched.
#[test]
fn fast_bcpack_ignores_the_bytes_after_the_stream_and_refuses_a_short_one() {
    let t = Tables::builtin().unwrap();
    for bc in FORMATS {
        let (size, _, _) = bc_params(bc);
        for blocks in [255, 256, 257] {
            let (packed, _) = encode::synthetic(mode(bc), blocks as u64, blocks, 64, fast(&t));
            let mut want = vec![0; blocks * size];
            decode_fast(bc, &packed, &mut want, fast(&t)).unwrap();
            for (len, byte) in [1, 31, 257].into_iter().flat_map(|n| [(n, 0u8), (n, 1), (n, 0xff)]) {
                let followed = [&packed[..], &vec![byte; len]].concat();
                let mut out = vec![7; want.len()];
                decode_fast(bc, &followed, &mut out, fast(&t)).unwrap();
                assert!(out == want, "BC{bc}, {blocks} blocks, then {len} x {byte:#04x}");
            }
            let mut kept = vec![7; want.len()];
            assert!(decode_fast(bc, &packed[..packed.len() - 1], &mut kept, fast(&t)).is_err());
            assert!(kept.iter().all(|&b| b == 7), "BC{bc}, {blocks} blocks: a refusal wrote");
        }
    }
}

/// What a proof found.
#[derive(Default, Debug)]
struct Tally {
    /// Streams both decoders took, as given, and their blocks: the same
    /// bytes (anything else fails the proof).
    same: u64,
    blocks: u64,
    /// Streams only the crate took as given: this file's decoder asked for
    /// bytes past their end (larpcity #1855's case).
    crate_only: u64,
    /// Of those, followed by other bytes (a suffix): this file's decoder
    /// read the suffix and took them, with other bytes in the last blocks
    /// than the crate's (which are the encoder's); it took them and gave
    /// the same bytes; it still refused them.
    suffix_read_differs: u64,
    suffix_read_same: u64,
    suffix_refused: u64,
    /// Streams only this file's decoder took, and that neither took.
    in_tree_only: u64,
    neither: u64,
}

/// Decodes `src` with both decoders and counts the outcome in `tally`;
/// panics where both take it and the bytes differ. Returns the crate's
/// bytes, if it took the stream, and whether this file's decoder took it.
fn compare(
    t: &Tables,
    bc: u8,
    src: &[u8],
    blocks: usize,
    tally: &mut Tally,
    label: &dyn Fn() -> String,
) -> (Option<Vec<u8>>, bool) {
    let (size, _, _) = bc_params(bc);
    let mut old = vec![0x5a; blocks * size];
    let mut new = vec![0xa5; blocks * size];
    let in_tree = decode_impl(bc, src, &mut old, t, true).is_ok();
    let crate_ = decode_fast(bc, src, &mut new, fast(t)).is_ok();
    match (in_tree, crate_) {
        (true, true) => {
            if old != new {
                let at = old.iter().zip(&new).position(|(a, b)| a != b).unwrap();
                panic!("{}: the decoders differ in block {} of {blocks}", label(), at / size);
            }
            tally.same += 1;
            tally.blocks += blocks as u64;
        }
        (false, true) => tally.crate_only += 1,
        (true, false) => tally.in_tree_only += 1,
        (false, false) => tally.neither += 1,
    }
    (crate_.then_some(new), in_tree)
}

/// The block counts and fragment lengths of the valid streams.
const SHAPES: [(usize, usize); 12] = [
    (1, 1),
    (1, 1024),
    (7, 3),
    (64, 9),
    (255, 64),
    (256, 17),
    (257, 1024),
    (1000, 100),
    (4096, 1024),
    (4096, 512),
    (16384, 1024),
    (16384, 333),
];

/// Valid streams, from the crate's encoder (`encode::synthetic`: every
/// lane's symbols drawn from its models, random fragment models and
/// narrowings, BC6H and BC7 control codes over the whole set, lanes ended
/// in the format's legal states with the trailing zero bytes trimmed, as
/// the console's encoder leaves them), `rounds` times over [`SHAPES`] for
/// each format; each one also followed by zero, 0xff and random bytes.
fn prove_valid(rounds: u64) -> Tally {
    let t = Tables::builtin().unwrap();
    let mut tally = Tally::default();
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    for round in 0..rounds {
        for bc in FORMATS {
            let (size, _, _) = bc_params(bc);
            for (k, &(blocks, frag)) in SHAPES.iter().enumerate() {
                let seed = 0x9e37_79b9_7f4a_7c15 ^ (round << 24) ^ (u64::from(bc) << 16) ^ k as u64;
                let (src, _) = encode::synthetic(mode(bc), seed, blocks, frag, fast(&t));
                let label = || format!("BC{bc} blocks {blocks} frag {frag} seed {seed:#x}");
                let (want, exact) = compare(&t, bc, &src, blocks, &mut tally, &label);
                let want = want.unwrap_or_else(|| panic!("{}: the crate refused its own stream", label()));
                for suffix in [vec![0u8; 1 + rng.below(64)], vec![0xff; 1 + rng.below(64)], {
                    let n = 1 + rng.below(64);
                    (0..n).map(|_| rng.next() as u8).collect()
                }] {
                    let followed = [&src[..], &suffix[..]].concat();
                    let mut new = vec![0xa5; blocks * size];
                    decode_fast(bc, &followed, &mut new, fast(&t)).unwrap();
                    assert!(new == want, "{}: the crate read the suffix", label());
                    let mut old = vec![0x5a; blocks * size];
                    let took = decode_impl(bc, &followed, &mut old, &t, true).is_ok();
                    if exact {
                        assert!(took && old == want, "{}: this file's decoder read the suffix", label());
                    } else if !took {
                        tally.suffix_refused += 1;
                    } else if old == want {
                        tally.suffix_read_same += 1;
                    } else {
                        tally.suffix_read_differs += 1;
                    }
                }
            }
        }
    }
    tally
}

/// Every valid stream this file's decoder takes as given decodes to the
/// same bytes with the crate, whatever bytes follow; the crate refuses no
/// valid stream. (Half a million blocks here;
/// `fast_bcpack_matches_bit_for_bit_on_millions_of_blocks` runs millions
/// in a release build.)
#[test]
fn fast_bcpack_decodes_every_valid_stream_to_the_same_bytes() {
    let tally = prove_valid(2);
    println!("valid streams: {tally:?}");
    assert_eq!(tally.in_tree_only + tally.neither, 0, "the crate refused valid streams");
    assert!(tally.blocks >= 400_000, "{} blocks compared", tally.blocks);
}

/// Streams of this file's test encoder (`build_stream`): wherever the crate
/// refuses one, `decode` decodes it with this file's decoder, as before.
/// Nothing this file's decoder took is lost. (JLVI 0.6.1) Until vodka v0.7.1
/// the encoder ended each lane with a pad symbol, which the console's format
/// does not allow, and the crate refused those streams; v0.7.1's encoder no
/// longer pads, so the crate may take them all: the bytes must still be the
/// same either way.
#[test]
fn a_stream_the_crate_refuses_is_decoded_as_before() {
    let t = Tables::builtin().unwrap();
    let mut refused = 0;
    for bc in FORMATS {
        let (size, _, _) = bc_params(bc);
        for (k, &(blocks, frag)) in SHAPES[..10].iter().enumerate() {
            for realistic in [true, false] {
                let (src, _) = build_stream(&t, bc, blocks, 0x51ed_270b ^ k as u64, frag, realistic);
                let mut old = vec![0x5a; blocks * size];
                decode_impl(bc, &src, &mut old, &t, true).unwrap();
                let mut new = vec![0xa5; blocks * size];
                if decode_fast(bc, &src, &mut new.clone(), fast(&t)).is_err() {
                    refused += 1;
                }
                decode_with(true, bc, &src, &mut new, &t).unwrap();
                assert!(new == old, "BC{bc} blocks {blocks} frag {frag} realistic {realistic}");
            }
        }
    }
    println!("streams the crate refused: {refused}");
}

/// Damaged streams (a bit flipped, a byte changed, the stream cut short)
/// and streams of random bytes: wherever both decoders take one, the bytes
/// are the same.
fn prove_damaged(rounds: u64) -> Tally {
    let t = Tables::builtin().unwrap();
    let mut tally = Tally::default();
    let mut rng = Rng(0xd1b5_4a32_d192_ed03);
    for _ in 0..rounds {
        for bc in FORMATS {
            let blocks = [1, 16, 255, 300, 2048][rng.below(5)];
            let seed = rng.next();
            let (valid, _) = encode::synthetic(mode(bc), seed, blocks, 1 + rng.below(512), fast(&t));
            for _ in 0..8 {
                let mut src = valid.clone();
                let what = match rng.below(3) {
                    0 => {
                        let at = rng.below(src.len());
                        src[at] ^= 1 << rng.below(8);
                        format!("bit flipped at {at}")
                    }
                    1 => {
                        let at = rng.below(src.len());
                        src[at] = rng.next() as u8;
                        format!("byte changed at {at}")
                    }
                    _ => {
                        let n = rng.below(src.len());
                        src.truncate(n);
                        format!("cut to {n}")
                    }
                };
                compare(&t, bc, &src, blocks, &mut tally, &|| format!("BC{bc} blocks {blocks} seed {seed:#x}: {what}"));
            }
            let random: Vec<u8> = (0..rng.below(4096)).map(|_| rng.next() as u8).collect();
            compare(&t, bc, &random, blocks, &mut tally, &|| format!("random BC{bc} blocks {blocks}"));
        }
    }
    tally
}

#[test]
fn where_both_decoders_take_a_damaged_stream_they_give_the_same_bytes() {
    let tally = prove_damaged(60);
    println!("damaged and random streams: {tally:?}");
    assert!(tally.same > 0, "no damaged stream decoded: this test proves nothing");
}

/// The proof at scale, in a release build (`cargo test --release -p
/// larp-formats -- --ignored --nocapture fast_bcpack_matches_bit_for_bit`):
/// over ten million valid blocks, each stream also with three suffixes, and
/// twenty thousand damaged or random streams.
#[test]
#[ignore = "long: run in a release build"]
fn fast_bcpack_matches_bit_for_bit_on_millions_of_blocks() {
    let started = std::time::Instant::now();
    let valid = prove_valid(48);
    println!("valid streams: {valid:?}");
    assert_eq!(valid.in_tree_only + valid.neither, 0);
    assert!(valid.blocks >= 10_000_000, "{} blocks", valid.blocks);
    let damaged = prove_damaged(400);
    println!("damaged and random streams: {damaged:?}");
    println!("{:.1} s", started.elapsed().as_secs_f64());
}

/// A valid stream of `blocks` blocks with compressible symbols, as real
/// textures have: the symbols of this file's test encoder's compressible
/// streams (`build_stream`, mostly 0 and small values), coded by the crate's
/// encoder, which ends lanes in the format's legal states, each fragment of
/// `frag` symbols with the model that codes it shortest.
fn compressible(t: &Tables, bc: u8, blocks: usize, seed: u64, frag: usize) -> Vec<u8> {
    let (_, widths, per) = bc_params(bc);
    let stride = widths.len() * per;
    let (_, mut records) = build_stream(t, bc, blocks, seed, 4096, true);
    if bc == 6 {
        // BC6H modes 10 to 13 have one partition.
        for rec in records.chunks_exact_mut(stride) {
            if rec[30] >= 10 {
                rec[31] = 0;
            }
        }
    }
    let lanes: Vec<Vec<encode::Fragment>> = (0..widths.len())
        .map(|j| {
            let symbols: Vec<u16> = records
                .chunks_exact(stride)
                .flat_map(|rec| (0..per).map(move |p| u16::from(rec[j * per + p])))
                .collect();
            symbols
                .chunks(frag)
                .map(|chunk| {
                    (0..16u8)
                        .filter_map(|q| {
                            let f = encode::Fragment { symbols: chunk.to_vec(), q, z: 0 };
                            encode::encode_fragment(widths[j], &f).ok().map(|bytes| (bytes.len(), f))
                        })
                        .min_by_key(|(len, _)| *len)
                        .expect("a model codes the fragment")
                        .1
                })
                .collect()
        })
        .collect();
    encode::encode_lanes(widths, &lanes).expect("the crate encodes the lanes")
}

/// The micro-benchmark (`cargo test --release -p larp-formats -- --ignored
/// --nocapture bcpack_fast_against_in_tree`): MB/s of output on one warm
/// thread, median of 9 trials of 8 decodes of 65,536 blocks, the two
/// decoders' trials taken in turn, for this file's decoder (AVX2 lanes where
/// the CPU has them) and the crate's, on the same streams (ones this file's
/// decoder takes as given): compressible ones, as real textures are, and
/// the crate's model-drawn ones.
#[test]
#[ignore = "benchmark: run in a release build"]
fn bcpack_fast_against_in_tree_throughput() {
    let t = Tables::builtin().unwrap();
    #[cfg(target_arch = "x86_64")]
    println!("CPU: avx2={}", std::arch::is_x86_feature_detected!("avx2"));
    for (name, kind, frag) in [
        ("compressible, fragments of 4096 symbols", 0, 4096usize),
        ("compressible, fragments of 256 symbols", 0, 256),
        ("model-drawn (encode::synthetic), fragments of 1024 symbols", 1, 1024),
        ("model-drawn (encode::synthetic), fragments of 64 symbols", 1, 64),
    ] {
        println!("\n{name}: MB/s of output, 1 thread");
        println!("{:<5} {:>7} {:>10} {:>10} {:>8}", "fmt", "ratio", "in-tree", "fast", "x");
        let mut per_mb = [0.0f64; 2];
        for bc in FORMATS {
            let (size, _, _) = bc_params(bc);
            let blocks = 65536;
            // A stream this file's decoder takes as given.
            let src = (0..64u64)
                .map(|s| {
                    let seed = 0xabcd_0000 + (u64::from(bc) << 8) + s;
                    if kind == 0 {
                        compressible(&t, bc, blocks, seed, frag)
                    } else {
                        encode::synthetic(mode(bc), seed, blocks, frag, fast(&t)).0
                    }
                })
                .find(|src| decode_impl(bc, src, &mut vec![0; blocks * size], &t, true).is_ok())
                .expect("a stream this file's decoder takes");
            let mut dst = vec![0u8; blocks * size];
            decode_impl(bc, &src, &mut dst, &t, true).unwrap();
            let want = dst.clone();
            decode_fast(bc, &src, &mut dst, fast(&t)).unwrap();
            assert!(dst == want, "BC{bc}: the decoders differ");
            let iters = 8;
            let mb = (dst.len() * iters) as f64 / (1 << 20) as f64;
            let mut runs = [Vec::new(), Vec::new()];
            for _ in 0..9 {
                for (k, run) in runs.iter_mut().enumerate() {
                    let t0 = std::time::Instant::now();
                    for _ in 0..iters {
                        if k == 0 {
                            decode_impl(bc, &src, &mut dst, &t, true).unwrap();
                        } else {
                            decode_fast(bc, &src, &mut dst, fast(&t)).unwrap();
                        }
                        std::hint::black_box(&dst);
                    }
                    run.push(mb / t0.elapsed().as_secs_f64());
                }
            }
            let [old, new] = runs.map(|mut v| {
                v.sort_by(f64::total_cmp);
                v[v.len() / 2]
            });
            per_mb[0] += 1e3 / old;
            per_mb[1] += 1e3 / new;
            let ratio = 100.0 * src.len() as f64 / dst.len() as f64;
            println!("BC{bc:<3} {ratio:>6.1}% {old:>10.1} {new:>10.1} {:>7.2}x", new / old);
        }
        println!(
            "one MB of each of the six formats: in-tree {:.2} ms, fast {:.2} ms ({:.2}x)",
            per_mb[0],
            per_mb[1],
            per_mb[0] / per_mb[1]
        );
    }
}
