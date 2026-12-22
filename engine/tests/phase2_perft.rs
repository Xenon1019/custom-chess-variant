use vanguard::{divide, perft, Position};

#[test]
fn startpos_perft_oracle_verified() {
    let mut pos = Position::startpos();
    let expected = [(0, 1u64), (1, 8), (2, 64), (3, 728), (4, 8236)];
    let orig_hash = pos.hash();
    let orig_fen = pos.to_fen();

    for (depth, nodes) in expected {
        assert_eq!(perft(&mut pos, depth), nodes, "startpos depth {depth}");
        assert_eq!(pos.hash(), orig_hash);
        assert_eq!(pos.to_fen(), orig_fen);
    }

    let div = divide(&mut pos, 4);
    assert_eq!(div.len(), 8);
    assert_eq!(div.iter().map(|(_, c)| *c).sum::<u64>(), 8236);
    assert_eq!(pos.hash(), orig_hash);
    assert_eq!(pos.to_fen(), orig_fen);
}

#[test]
#[cfg(not(debug_assertions))]
fn startpos_perft_depth5_release() {
    let mut pos = Position::startpos();
    assert_eq!(perft(&mut pos, 5), 124_795);
}

#[test]
fn edge_case_perft_oracle_verified() {
    let cases = [
        (
            "open_knights",
            "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/2N5/PPPP1PPP/R1BKQBNR w - - 0 3",
            3,
            7655u64,
        ),
        (
            "knight_tangle",
            "4k3/3n4/4n3/2N5/3N4/8/8/4K3 w - - 0 1",
            3,
            5243,
        ),
        (
            "pawn_chain",
            "4k3/8/3p1p2/2P1P1p1/3P1P2/8/8/4K3 w - - 0 1",
            3,
            817,
        ),
        (
            "promo_race",
            "3n4/1PP1P1Pk/8/8/8/8/1p1p1p2/K2N4 w - - 0 1",
            3,
            338,
        ),
        (
            "pin_mand_cap",
            "4r2k/8/8/3n4/4P3/2N5/5P2/4K3 w - - 0 1",
            3,
            2547,
        ),
        (
            "middlegame",
            "r2qk2r/pp1n1ppp/2p1pn2/3p4/2PP4/2N2N2/PP2PPPP/R1BKQ2R w - - 0 1",
            3,
            13620,
        ),
        (
            "endgame",
            "6k1/5p2/6p1/8/3n4/8/5PPP/3R2K1 w - - 0 1",
            3,
            2616,
        ),
        (
            "w_promo_cap",
            "nnnnnnnn/PPPPPPPP/8/8/8/8/8/K6k w - - 0 1",
            2,
            77,
        ),
        (
            "b_promo_cap",
            "K6k/8/8/8/8/8/pppppppp/NNNNNNNN b - - 0 1",
            2,
            77,
        ),
        (
            "knight_asym",
            "7k/8/8/8/2p1n3/2N5/8/K7 w - - 0 1",
            3,
            585,
        ),
        (
            "knight_pin",
            "7k/8/8/8/8/8/5Rn1/4K3 w - - 0 1",
            3,
            386,
        ),
        (
            "knight_block",
            "7k/8/8/8/8/3n4/R7/4K3 w - - 0 1",
            3,
            743,
        ),
        (
            "pin_only_pawn",
            "4r2k/8/8/3n4/4P3/8/8/4K3 w - - 0 1",
            3,
            701,
        ),
        (
            "check_interpose_blocked",
            "7k/8/8/b7/8/1n6/2P5/4K3 w - - 0 1",
            3,
            325,
        ),
        ("kb_stalemate", "7k/8/4B1K1/8/8/8/8/8 b - - 0 1", 2, 0),
    ];

    for (name, fen, depth, expected) in cases {
        let mut pos = Position::from_fen(fen).unwrap();
        let orig_hash = pos.hash();
        let orig_fen = pos.to_fen();
        assert_eq!(perft(&mut pos, depth), expected, "{name} depth {depth}");
        assert_eq!(pos.hash(), orig_hash, "{name} hash mismatch");
        assert_eq!(pos.to_fen(), orig_fen, "{name} fen mismatch");
    }
}
