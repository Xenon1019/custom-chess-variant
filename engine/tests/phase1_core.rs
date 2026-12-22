use vanguard::attacks;
use vanguard::board::Position;
use vanguard::moves::{parse_uci_move_syntax, Move};
use vanguard::types::{Color, File, Piece, Square};
use vanguard::variant::{promotion_piece_for_file, resolve_uci_promotion, STARTPOS_FEN};
use vanguard::zobrist;

fn sq(s: &str) -> Square {
    Square::from_algebraic(s).expect("valid square")
}

#[test]
fn startpos_modified_king_queen() {
    let pos = Position::startpos();
    assert_eq!(pos.to_fen(), STARTPOS_FEN);
    assert_eq!(pos.piece_at(sq("d1")), Some((Color::White, Piece::King)));
    assert_eq!(pos.piece_at(sq("e1")), Some((Color::White, Piece::Queen)));
    assert_eq!(pos.piece_at(sq("d8")), Some((Color::Black, Piece::Queen)));
    assert_eq!(pos.piece_at(sq("e8")), Some((Color::Black, Piece::King)));
    assert_eq!(pos.side_to_move(), Color::White);
    assert_eq!(pos.hash(), zobrist::compute_hash(&pos));
    assert!(!pos.is_in_check(Color::White));
    assert!(!pos.is_in_check(Color::Black));
}

#[test]
fn knight_asymmetry_a1_c2() {
    let cases = [
        ("7k/8/8/8/8/8/2n5/N6K w - - 0 1", true, true),
        ("7k/8/8/8/8/8/2n5/NR5K w - - 0 1", false, true),
        ("7k/8/8/8/8/8/2n5/N1B4K w - - 0 1", false, true),
        ("7k/8/8/8/8/8/2n5/NRB4K w - - 0 1", false, true),
        ("7k/8/8/8/8/8/1Pn5/N6K w - - 0 1", true, false),
        ("7k/8/8/8/8/8/P1n5/N6K w - - 0 1", true, false),
        ("7k/8/8/8/8/8/PPn5/N6K w - - 0 1", true, false),
    ];
    for (fen, a1_to_c2, c2_to_a1) in cases {
        let pos = Position::from_fen(fen).expect(fen);
        let occ = pos.occupancy();
        assert_eq!(
            attacks::knight_attacks(sq("a1"), occ).contains(sq("c2")),
            a1_to_c2,
            "a1->c2 mismatch for {fen}"
        );
        assert_eq!(
            attacks::knight_attacks(sq("c2"), occ).contains(sq("a1")),
            c2_to_a1,
            "c2->a1 mismatch for {fen}"
        );
        assert_eq!(
            attacks::knight_attackers_to(sq("c2"), occ).contains(sq("a1")),
            a1_to_c2,
            "attackers_to(c2) mismatch for {fen}"
        );
        assert_eq!(
            attacks::knight_attackers_to(sq("a1"), occ).contains(sq("c2")),
            c2_to_a1,
            "attackers_to(a1) mismatch for {fen}"
        );
        assert_eq!(
            pos.is_square_attacked_by(sq("a1"), Color::Black),
            c2_to_a1,
            "is_square_attacked_by(a1) mismatch for {fen}"
        );
        assert_eq!(
            pos.is_square_attacked_by(sq("c2"), Color::White),
            a1_to_c2,
            "is_square_attacked_by(c2) mismatch for {fen}"
        );
    }
}

#[test]
fn center_knight_single_square_obstructions() {
    let cases = [
        ("7k/8/8/8/2PN4/8/8/7K w - - 0 1", ["b3", "b5"]),
        ("7k/8/8/8/1P1N4/8/8/7K w - - 0 1", ["b3", "b5"]),
        ("7k/8/8/8/3NP3/8/8/7K w - - 0 1", ["f3", "f5"]),
        ("7k/8/8/8/3N1P2/8/8/7K w - - 0 1", ["f3", "f5"]),
        ("7k/8/8/8/3N4/3P4/8/7K w - - 0 1", ["c2", "e2"]),
        ("7k/8/8/8/3N4/8/3P4/7K w - - 0 1", ["c2", "e2"]),
        ("7k/8/8/3P4/3N4/8/8/7K w - - 0 1", ["c6", "e6"]),
        ("7k/8/3P4/8/3N4/8/8/7K w - - 0 1", ["c6", "e6"]),
    ];
    for (fen, blocked) in cases {
        let pos = Position::from_fen(fen).expect(fen);
        let atk = attacks::knight_attacks(sq("d4"), pos.occupancy());
        assert_eq!(atk.count(), 6, "expected 6 targets for {fen}");
        for b in blocked {
            assert!(!atk.contains(sq(b)), "{b} should be blocked in {fen}");
        }
    }
}

#[test]
fn knight_edges_and_blocked_checks() {
    let n3a = Position::from_fen("7k/8/8/8/8/8/8/N6K w - - 0 1").unwrap();
    let atk_a1 = attacks::knight_attacks(sq("a1"), n3a.occupancy());
    assert_eq!(atk_a1.count(), 2);
    assert!(atk_a1.contains(sq("b3")) && atk_a1.contains(sq("c2")));

    let n3b = Position::from_fen("7k/8/8/8/7N/8/8/7K w - - 0 1").unwrap();
    let atk_h4 = attacks::knight_attacks(sq("h4"), n3b.occupancy());
    assert_eq!(atk_h4.count(), 4);
    for t in ["f3", "f5", "g2", "g6"] {
        assert!(atk_h4.contains(sq(t)));
    }

    let n3c = Position::from_fen("7k/8/8/7P/7N/8/8/7K w - - 0 1").unwrap();
    let atk_h4_blk = attacks::knight_attacks(sq("h4"), n3c.occupancy());
    assert_eq!(atk_h4_blk.count(), 3);
    assert!(!atk_h4_blk.contains(sq("g6")));

    // Check asymmetry: nc2->Ka1 checks {b2, a2}, NOT b1.
    let n4a = Position::from_fen("7k/8/8/8/8/8/2n5/K7 w - - 0 1").unwrap();
    assert!(n4a.is_in_check(Color::White));
    let n4b = Position::from_fen("7k/8/8/8/8/8/1Pn5/K7 w - - 0 1").unwrap();
    assert!(!n4b.is_in_check(Color::White));
    let n4c = Position::from_fen("7k/8/8/8/8/8/P1n5/K7 w - - 0 1").unwrap();
    assert!(!n4c.is_in_check(Color::White));
    let n4d = Position::from_fen("7k/8/8/8/8/8/2n5/KB6 w - - 0 1").unwrap();
    assert!(n4d.is_in_check(Color::White));
}

#[test]
fn fen_normalization_and_validation() {
    let f1 = Position::from_fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w KQkq - 0 1").unwrap();
    assert_eq!(f1.to_fen(), STARTPOS_FEN);

    let f2 = Position::from_fen("7k/8/8/8/8/8/8/7K b - e3 0 1").unwrap();
    assert_eq!(f2.to_fen(), "7k/8/8/8/8/8/8/7K b - - 0 1");

    let f3 = Position::from_fen("7k/8/8/8/8/8/8/7K w Qk a6 4 12").unwrap();
    assert_eq!(f3.to_fen(), "7k/8/8/8/8/8/8/7K w - - 4 12");

    // Valid counterpart to F12: pb2 blocks Nc2->ka1.
    assert!(Position::from_fen("7K/8/8/8/8/8/1pN5/k7 w - - 0 1").is_ok());

    let invalid = [
        "7k/8/8/8/8/8/7K w - - 0 1",          // 7 ranks
        "7k/9/8/8/8/8/8/7K w - - 0 1",        // rank sums to 9
        "7k/7/8/8/8/8/8/7K w - - 0 1",        // rank sums to 7
        "P6k/8/8/8/8/8/8/7K w - - 0 1",       // white pawn on rank 8
        "7k/8/8/8/8/8/8/p6K w - - 0 1",       // black pawn on rank 1
        "7k/8/8/8/8/8/8/8 w - - 0 1",         // missing white king
        "6kk/8/8/8/8/8/8/7K w - - 0 1",       // duplicate black king
        "4k3/4R3/8/8/8/8/8/7K w - - 0 1",     // opponent in check by rook
        "7K/8/8/8/8/8/2N5/kb6 w - - 0 1",     // opponent in check by knight (asymmetry)
        "7k/8/8/8/8/8/8/7K w KK - 0 1",       // duplicate castling char
        "7k/8/8/8/8/8/8/7K w X - 0 1",        // invalid castling char
        "7k/8/8/8/8/8/8/7K w - e4 0 1",       // invalid ep rank
        "7k/8/8/8/8/8/8/7K w - i3 0 1",       // invalid ep file
        "7k/8/8/8/8/8/8/7K w - - -1 1",       // negative halfmove
        "7k/8/8/8/8/8/8/7K w - - 0 0",        // zero fullmove
        "7k/8/8/8/8/8/8/7K x - - 0 1",        // invalid side to move
    ];
    for fen in invalid {
        assert!(Position::from_fen(fen).is_err(), "expected Err for {fen}");
    }
}

#[test]
fn fide_insufficient_material_boundaries() {
    let cases = [
        ("7k/8/8/8/8/8/8/7K w - - 0 1", true),
        ("7k/8/8/8/8/8/8/2B4K w - - 0 1", true),
        ("7k/8/8/8/8/8/8/1N5K w - - 0 1", true),
        ("5b1k/8/8/8/8/8/8/2B4K w - - 0 1", true),
        ("2b4k/8/8/8/8/8/8/2B4K w - - 0 1", false),
        ("7k/8/8/8/8/8/8/1NN4K w - - 0 1", false),
        ("7k/8/8/8/8/8/4P3/7K w - - 0 1", false),
    ];
    for (fen, expected) in cases {
        let pos = Position::from_fen(fen).expect(fen);
        assert_eq!(pos.is_insufficient_material(), expected, "mismatch for {fen}");
    }
}

#[test]
fn promotion_rules_and_uci_resolution() {
    let expected = [
        (File::A, Piece::Rook),
        (File::B, Piece::Knight),
        (File::C, Piece::Bishop),
        (File::D, Piece::Queen),
        (File::E, Piece::Queen),
        (File::F, Piece::Bishop),
        (File::G, Piece::Knight),
        (File::H, Piece::Rook),
    ];
    for (file, piece) in expected {
        assert_eq!(promotion_piece_for_file(file), piece);
        assert_eq!(resolve_uci_promotion(file, None), Ok(piece));
        assert_eq!(resolve_uci_promotion(file, Some(piece)), Ok(piece));
        assert!(resolve_uci_promotion(file, Some(Piece::King)).is_err());
        assert!(resolve_uci_promotion(file, Some(Piece::Pawn)).is_err());
        let wrong = if piece == Piece::Queen {
            Piece::Rook
        } else {
            Piece::Queen
        };
        assert!(resolve_uci_promotion(file, Some(wrong)).is_err());
    }

    let parsed_bare = parse_uci_move_syntax("a7a8").unwrap();
    assert_eq!(parsed_bare.promotion, None);
    let parsed_explicit = parse_uci_move_syntax("a7a8r").unwrap();
    assert_eq!(parsed_explicit.promotion, Some(Piece::Rook));
    assert!(parse_uci_move_syntax("a7a8k").is_err());
    assert!(parse_uci_move_syntax("aé1").is_err());
}

#[test]
fn make_unmake_restores_exact_state() {
    let cases = [
        (
            "7k/8/8/8/8/8/4P3/1N5K w - - 0 1",
            Move::new_quiet(sq("e2"), sq("e3")),
            "e2e3",
        ),
        (
            "7k/8/8/8/8/8/4P3/1N5K w - - 3 5",
            Move::new_quiet(sq("b1"), sq("c3")),
            "b1c3",
        ),
        (
            "7k/8/8/8/3p4/4P3/8/7K w - - 4 7",
            Move::new_capture(sq("e3"), sq("d4")),
            "e3d4",
        ),
        (
            "7k/P3P3/8/8/8/8/8/7K w - - 2 9",
            Move::new_promotion(sq("a7"), sq("a8"), Piece::Rook),
            "a7a8r",
        ),
        (
            "7k/P3P3/8/8/8/8/8/7K w - - 2 9",
            Move::new_promotion(sq("e7"), sq("e8"), Piece::Queen),
            "e7e8q",
        ),
        (
            "2n1k2r/1P4P1/8/8/8/8/8/3K4 w - - 5 11",
            Move::new_capture_promotion(sq("b7"), sq("c8"), Piece::Bishop),
            "b7c8b",
        ),
        (
            "2n1k2r/1P4P1/8/8/8/8/8/3K4 w - - 5 11",
            Move::new_capture_promotion(sq("g7"), sq("h8"), Piece::Rook),
            "g7h8r",
        ),
    ];

    for (fen, mv, expected_uci) in cases {
        assert_eq!(mv.to_uci(), expected_uci);
        let mut pos = Position::from_fen(fen).expect(fen);
        let orig_fen = pos.to_fen();
        let orig_hash = pos.hash();
        let orig_halfmove = pos.halfmove_clock();
        let orig_fullmove = pos.fullmove_number();

        let undo = pos.make_move(mv);
        assert_eq!(pos.hash(), zobrist::compute_hash(&pos));
        if expected_uci == "g7h8r" {
            assert!(pos.is_in_check(Color::Black));
        }

        pos.unmake_move(mv, undo);
        assert_eq!(pos.to_fen(), orig_fen);
        assert_eq!(pos.hash(), orig_hash);
        assert_eq!(pos.halfmove_clock(), orig_halfmove);
        assert_eq!(pos.fullmove_number(), orig_fullmove);
        assert!(pos.history().is_empty());
    }
}

#[test]
fn repetition_and_fifty_move_rule() {
    let mut pos = Position::from_fen("7k/8/8/8/8/8/8/6RK w - - 98 50").unwrap();
    assert!(!pos.is_fifty_move_draw());
    let u1 = pos.make_move(Move::new_quiet(sq("g1"), sq("f1")));
    assert!(!pos.is_fifty_move_draw());
    let u2 = pos.make_move(Move::new_quiet(sq("h8"), sq("g8")));
    assert!(pos.is_fifty_move_draw());
    pos.unmake_move(Move::new_quiet(sq("h8"), sq("g8")), u2);
    pos.unmake_move(Move::new_quiet(sq("g1"), sq("f1")), u1);

    // Threefold repetition via shuffling king & rook back twice.
    let mut rep = Position::from_fen("7k/8/8/8/8/8/8/6RK w - - 0 1").unwrap();
    assert_eq!(rep.repetition_count(), 1);
    assert!(!rep.is_threefold_repetition());
    let cycle = [
        Move::new_quiet(sq("g1"), sq("f1")),
        Move::new_quiet(sq("h8"), sq("g8")),
        Move::new_quiet(sq("f1"), sq("g1")),
        Move::new_quiet(sq("g8"), sq("h8")),
    ];
    for mv in cycle {
        rep.make_move(mv);
    }
    assert_eq!(rep.repetition_count(), 2);
    assert!(!rep.is_threefold_repetition());
    for mv in cycle {
        rep.make_move(mv);
    }
    assert_eq!(rep.repetition_count(), 3);
    assert!(rep.is_threefold_repetition());
}
