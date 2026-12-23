use vanguard::{
    format_san, parse_san, Color, DrawReason, GameStatus, Piece, Position, SanError, Square,
};

fn uci_moves(pos: &Position) -> Vec<String> {
    let mut out: Vec<String> = pos.legal_moves().iter().map(|m| m.to_uci()).collect();
    out.sort();
    out
}

#[test]
fn knight_asymmetry_pin_discovered_and_block() {
    // 1a: Asymmetry — White Nc3->e4 uses {d3,e3} (empty); Black ne4->c3 uses {d4,c4} (c4=p).
    let w_pos = Position::from_fen("7k/8/8/8/2p1n3/2N5/8/K7 w - - 0 1").unwrap();
    let w_moves = uci_moves(&w_pos);
    assert!(w_moves.contains(&"c3e4".to_string()));
    assert!(!w_pos.is_square_attacked_by(Square::from_algebraic("c3").unwrap(), Color::Black));
    assert!(w_pos.is_square_attacked_by(Square::from_algebraic("e4").unwrap(), Color::White));

    let b_pos = Position::from_fen("7k/8/8/8/2p1n3/2N5/8/K7 b - - 0 1").unwrap();
    assert!(!uci_moves(&b_pos).contains(&"e4c3".to_string()));

    // 1b-i: Moving blocker off ng2->e1 path {f2,e2} exposes Ke1; shifting to e2 keeps it blocked.
    let pin_pos = Position::from_fen("7k/8/8/8/8/8/5Rn1/4K3 w - - 0 1").unwrap();
    let pin_moves = uci_moves(&pin_pos);
    assert!(!pin_moves.contains(&"f2a2".to_string()));
    assert!(pin_moves.contains(&"f2e2".to_string()));

    // 1b-ii: Discovered knight check — vacating f5 uncovers Ne5->g6 via {f5,g5}.
    let disc_pos = Position::from_fen("8/8/6k1/4NR2/8/8/8/K7 w - - 0 1").unwrap();
    let mv = disc_pos.parse_uci_move("f5f8").unwrap();
    assert_eq!(format_san(&disc_pos, mv).unwrap(), "Rf8+");

    // 1c: Blocking a knight check on intermediate square d2 resolves check.
    let block_pos = Position::from_fen("7k/8/8/8/8/3n4/R7/4K3 w - - 0 1").unwrap();
    assert!(block_pos.is_in_check(Color::White));
    assert!(uci_moves(&block_pos).contains(&"a2d2".to_string()));
}

#[test]
fn mandatory_pawn_captures_pseudo_legal_trigger() {
    // 2a: Pinned Pe4 attacks nd5 diagonally -> Pe4 has zero legal moves (cannot push along pin line).
    let pinned = Position::from_fen("4r2k/8/8/3n4/4P3/8/8/4K3 w - - 0 1").unwrap();
    let pm = uci_moves(&pinned);
    assert!(!pm.iter().any(|m| m.starts_with("e4")));

    // 2b: King in check from ba5; Pc2 attacks nb3 off the check ray -> cannot push to interpose on c3.
    let check = Position::from_fen("7k/8/8/b7/8/1n6/2P5/4K3 w - - 0 1").unwrap();
    let cm = uci_moves(&check);
    assert!(!cm.iter().any(|m| m.starts_with("c2")));

    // 2c: Per-pawn only — Pa4 must capture nb5, while Pc2 and Rf1 remain free.
    let free = Position::from_fen("7k/8/8/1n6/P7/8/2P5/K4R2 w - - 0 1").unwrap();
    let fm = uci_moves(&free);
    assert!(!fm.contains(&"a4a5".to_string()));
    assert!(fm.contains(&"a4b5".to_string()));
    assert!(fm.contains(&"c2c3".to_string()));
    assert!(fm.contains(&"f1f8".to_string()));
}

#[test]
fn promotions_all_eight_files_both_colors() {
    let w_push = Position::from_fen("8/PPPPPPPP/8/8/8/8/8/K6k w - - 0 1").unwrap();
    let wm = uci_moves(&w_push);
    for expected in [
        "a7a8r", "b7b8n", "c7c8b", "d7d8q", "e7e8q", "f7f8b", "g7g8n", "h7h8r",
    ] {
        assert!(wm.contains(&expected.to_string()), "missing {expected}");
    }
    let h_promo = w_push.parse_uci_move("h7h8r").unwrap();
    assert_eq!(format_san(&w_push, h_promo).unwrap(), "h8=R+");

    let w_cap = Position::from_fen("nnnnnnnn/PPPPPPPP/8/8/8/8/8/K6k w - - 0 1").unwrap();
    let wcm = uci_moves(&w_cap);
    for expected in [
        "b7a8r", "a7b8n", "b7c8b", "c7d8q", "d7e8q", "e7f8b", "f7g8n", "g7h8r",
    ] {
        assert!(wcm.contains(&expected.to_string()), "missing {expected}");
    }
    assert!(!wcm.contains(&"a7a8r".to_string()));

    let b_push = Position::from_fen("K6k/8/8/8/8/8/pppppppp/8 b - - 0 1").unwrap();
    let bm = uci_moves(&b_push);
    for expected in [
        "a2a1r", "b2b1n", "c2c1b", "d2d1q", "e2e1q", "f2f1b", "g2g1n", "h2h1r",
    ] {
        assert!(bm.contains(&expected.to_string()), "missing {expected}");
    }
    let a_promo = b_push.parse_uci_move("a2a1r").unwrap();
    assert_eq!(format_san(&b_push, a_promo).unwrap(), "a1=R+");

    let b_cap = Position::from_fen("K6k/8/8/8/8/8/pppppppp/NNNNNNNN b - - 0 1").unwrap();
    let bcm = uci_moves(&b_cap);
    for expected in [
        "b2a1r", "a2b1n", "b2c1b", "c2d1q", "d2e1q", "e2f1b", "f2g1n", "g2h1r",
    ] {
        assert!(bcm.contains(&expected.to_string()), "missing {expected}");
    }
}

#[test]
fn uci_move_resolution_promotion_and_validation() {
    let pos = Position::from_fen("8/PPPPPPPP/8/8/8/8/8/K6k w - - 0 1").unwrap();

    // Bare move auto-infers destination-file promotion piece.
    let auto = pos.parse_uci_move("a7a8").unwrap();
    assert_eq!(auto.promotion_piece(), Some(Piece::Rook));
    assert_eq!(auto.to_uci(), "a7a8r");

    // Exact suffix accepted.
    assert_eq!(
        pos.parse_uci_move("b7b8n").unwrap().promotion_piece(),
        Some(Piece::Knight)
    );
    assert_eq!(
        pos.parse_uci_move("d7d8q").unwrap().promotion_piece(),
        Some(Piece::Queen)
    );

    // Wrong / king / non-promo suffixes rejected.
    assert!(pos.parse_uci_move("a7a8q").is_err());
    assert!(pos.parse_uci_move("d7d8k").is_err());
    assert!(pos.parse_uci_move("b7b8r").is_err());

    let start = Position::startpos();
    assert!(start.parse_uci_move("e2e3q").is_err());
    assert!(start.parse_uci_move("e2e4").is_err()); // no double push
}

#[test]
fn game_status_and_draw_priority() {
    let mate = Position::from_fen("7k/6Q1/5K2/8/8/8/8/8 b - - 0 1").unwrap();
    assert_eq!(
        mate.game_status(),
        GameStatus::Checkmate {
            winner: Color::White
        }
    );

    let stale = Position::from_fen("7k/8/5KQ1/8/8/8/8/8 b - - 0 1").unwrap();
    assert_eq!(
        stale.game_status(),
        GameStatus::Stalemate {
            winner: Color::White
        }
    );

    // K+B vs K stalemate must still be a loss, not insufficient-material draw.
    let kb_stale = Position::from_fen("7k/8/4B1K1/8/8/8/8/8 b - - 0 1").unwrap();
    assert_eq!(
        kb_stale.game_status(),
        GameStatus::Stalemate {
            winner: Color::White
        }
    );

    // Checkmate/stalemate on move 50 overrides 50-move draw.
    let mate50 = Position::from_fen("7k/6Q1/5K2/8/8/8/8/8 b - - 100 60").unwrap();
    assert_eq!(
        mate50.game_status(),
        GameStatus::Checkmate {
            winner: Color::White
        }
    );
    let stale50 = Position::from_fen("7k/8/5KQ1/8/8/8/8/8 b - - 100 60").unwrap();
    assert_eq!(
        stale50.game_status(),
        GameStatus::Stalemate {
            winner: Color::White
        }
    );

    // Ongoing fifty-move draw and insufficient material draw.
    let fifty = Position::from_fen("7k/8/8/8/8/8/8/K4R2 w - - 100 60").unwrap();
    assert_eq!(
        fifty.game_status(),
        GameStatus::Draw(DrawReason::FiftyMoveRule)
    );
    let insuff = Position::from_fen("7k/8/8/8/8/8/8/K7 w - - 0 1").unwrap();
    assert_eq!(
        insuff.game_status(),
        GameStatus::Draw(DrawReason::InsufficientMaterial)
    );

    // Threefold repetition.
    let mut rep = Position::from_fen("7k/8/8/8/8/8/8/K4R2 w - - 0 1").unwrap();
    assert_eq!(rep.game_status(), GameStatus::Ongoing);
    for uci in ["f1e1", "h8g8", "e1f1", "g8h8", "f1e1", "h8g8", "e1f1", "g8h8"] {
        let mv = rep.parse_uci_move(uci).unwrap();
        rep.make_move(mv);
    }
    assert_eq!(
        rep.game_status(),
        GameStatus::Draw(DrawReason::ThreefoldRepetition)
    );
}

#[test]
fn san_disambiguation_suffixes_and_errors() {
    let cases = [
        ("6k1/8/8/8/8/8/K7/R6R w - - 0 1", "a1e1", "Rae1"),
        ("7k/8/8/R7/8/8/8/R6K w - - 0 1", "a1a3", "R1a3"),
        ("6k1/8/8/Q7/8/8/8/Q3Q2K w - - 0 1", "a1e5", "Qa1e5"),
        ("7k/8/8/8/8/2N2PN1/8/K7 w - - 0 1", "c3e4", "Ne4"),
        ("7k/8/8/8/8/8/8/R6K w - - 0 1", "a1a8", "Ra8+"),
        ("7k/8/5KQ1/8/8/8/8/8 w - - 0 1", "g6g7", "Qg7#"),
        ("7k/8/5K2/6Q1/8/8/8/8 w - - 0 1", "g5g6", "Qg6"),
    ];

    for (fen, uci, expected_san) in cases {
        let pos = Position::from_fen(fen).unwrap();
        let mv = pos.parse_uci_move(uci).unwrap();
        let san = format_san(&pos, mv).unwrap();
        assert_eq!(san, expected_san, "FEN {fen} move {uci}");
        assert_eq!(parse_san(&pos, &san).unwrap(), mv, "round-trip {san}");
    }

    // Castling rejected.
    let start = Position::startpos();
    for tok in ["O-O", "O-O-O", "0-0", "0-0-0"] {
        assert_eq!(parse_san(&start, tok), Err(SanError::CastlingNotAllowed));
    }

    // Ambiguous move rejected.
    let ambig = Position::from_fen("6k1/8/8/8/8/8/K7/R6R w - - 0 1").unwrap();
    assert!(matches!(
        parse_san(&ambig, "Re1"),
        Err(SanError::AmbiguousMove(_))
    ));

    // Stalemate rejects '#' and '+'.
    let stale_pos = Position::from_fen("7k/8/5K2/6Q1/8/8/8/8 w - - 0 1").unwrap();
    assert_eq!(
        parse_san(&stale_pos, "Qg6#"),
        Err(SanError::InvalidCheckSuffix)
    );
    assert_eq!(
        parse_san(&stale_pos, "Qg6+"),
        Err(SanError::InvalidCheckSuffix)
    );

    // Non-check rejects '+'.
    assert_eq!(
        parse_san(&start, "e3+"),
        Err(SanError::InvalidCheckSuffix)
    );

    // Promotion suffix validations.
    let promo = Position::from_fen("8/PPPPPPPP/8/8/8/8/8/K6k w - - 0 1").unwrap();
    assert_eq!(parse_san(&promo, "a8"), Err(SanError::MissingPromotion));
    assert!(matches!(
        parse_san(&promo, "a8=Q"),
        Err(SanError::InvalidPromotion(_))
    ));
    assert!(matches!(
        parse_san(&promo, "d8=K"),
        Err(SanError::InvalidPromotion(_))
    ));
}

#[test]
fn san_disambiguation_by_piece_type() {
    // (fen, uci, expected SAN). All geometry hand-verified for Vanguard rules
    // (knight 2-then-1 along the long axis, both intermediate squares empty).
    // Rook full-square disambiguation is geometrically impossible, so rooks only
    // need file/rank (covered in san_disambiguation_suffixes_and_errors).
    let cases = [
        // Knight: file (c3e2 via {d3,e3}, g1e2 via {f1,e1}).
        ("4k3/8/8/8/8/2N5/8/K5N1 w - - 0 1", "c3e2", "Nce2"),
        ("4k3/8/8/8/8/2N5/8/K5N1 w - - 0 1", "g1e2", "Nge2"),
        // Knight: capture with file disambiguation.
        ("4k3/8/8/8/8/2N5/4n3/K5N1 w - - 0 1", "c3e2", "Ncxe2"),
        ("4k3/8/8/8/8/2N5/4n3/K5N1 w - - 0 1", "g1e2", "Ngxe2"),
        // Knight: rank (d1e3 via {d2,d3}, d5e3 via {d4,d3}).
        ("7k/8/8/3N4/8/8/8/K2N4 w - - 0 1", "d1e3", "N1e3"),
        ("7k/8/8/3N4/8/8/8/K2N4 w - - 0 1", "d5e3", "N5e3"),
        // Knight: full square (d1 shares file with d5, rank with f1; f1e3 via {f2,f3}).
        ("7k/8/8/3N4/8/8/8/K2N1N2 w - - 0 1", "d1e3", "Nd1e3"),
        ("7k/8/8/3N4/8/8/8/K2N1N2 w - - 0 1", "d5e3", "N5e3"),
        ("7k/8/8/3N4/8/8/8/K2N1N2 w - - 0 1", "f1e3", "Nfe3"),
        // Knight: Black side, rank.
        ("k6K/8/8/3n4/8/8/8/3n4 b - - 0 1", "d5e3", "N5e3"),
        ("k6K/8/8/3n4/8/8/8/3n4 b - - 0 1", "d1e3", "N1e3"),
        // Bishop: file.
        ("k7/8/8/8/8/8/8/B5BK w - - 0 1", "a1d4", "Bad4"),
        ("k7/8/8/8/8/8/8/B5BK w - - 0 1", "g1d4", "Bgd4"),
        // Bishop: rank.
        ("8/B6k/8/8/8/8/8/B6K w - - 0 1", "a1d4", "B1d4"),
        ("8/B6k/8/8/8/8/8/B6K w - - 0 1", "a7d4", "B7d4"),
        // Bishop: full square.
        ("8/B6k/8/8/8/8/8/B5BK w - - 0 1", "a1d4", "Ba1d4"),
        ("8/B6k/8/8/8/8/8/B5BK w - - 0 1", "a7d4", "B7d4"),
        ("8/B6k/8/8/8/8/8/B5BK w - - 0 1", "g1d4", "Bgd4"),
        // Queen: file.
        ("7K/8/4k3/8/8/8/8/Q6Q w - - 0 1", "a1d1", "Qad1"),
        ("7K/8/4k3/8/8/8/8/Q6Q w - - 0 1", "h1d1", "Qhd1"),
        // Queen: rank.
        ("Q7/8/4k3/8/8/8/8/Q6K w - - 0 1", "a1a4", "Q1a4"),
        ("Q7/8/4k3/8/8/8/8/Q6K w - - 0 1", "a8a4", "Q8a4"),
    ];

    for (fen, uci, expected_san) in cases {
        let pos = Position::from_fen(fen).unwrap();
        let mv = pos.parse_uci_move(uci).unwrap();
        let san = format_san(&pos, mv).unwrap();
        assert_eq!(san, expected_san, "FEN {fen} move {uci}");
        assert_eq!(parse_san(&pos, &san).unwrap(), mv, "round-trip {san}");
    }

    // Under-specified SAN must be rejected as ambiguous for every piece type.
    let ambiguous = [
        ("4k3/8/8/8/8/2N5/8/K5N1 w - - 0 1", "Ne2"),
        ("7k/8/8/3N4/8/8/8/K2N1N2 w - - 0 1", "Ne3"),
        ("7k/8/8/3N4/8/8/8/K2N1N2 w - - 0 1", "Nde3"),
        ("k7/8/8/8/8/8/8/B5BK w - - 0 1", "Bd4"),
        ("7K/8/4k3/8/8/8/8/Q6Q w - - 0 1", "Qd1"),
        ("Q7/8/4k3/8/8/8/8/Q6K w - - 0 1", "Qa4"),
    ];
    for (fen, san) in ambiguous {
        let pos = Position::from_fen(fen).unwrap();
        assert!(
            matches!(parse_san(&pos, san), Err(SanError::AmbiguousMove(_))),
            "FEN {fen} SAN {san} should be ambiguous"
        );
    }
}

#[test]
fn san_round_trip_depth_two() {
    let fens = [
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1",
        "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/2N5/PPPP1PPP/R1BKQBNR w - - 0 3",
        "4k3/3n4/4n3/2N5/3N4/8/8/4K3 w - - 0 1",
        "3n4/1PP1P1Pk/8/8/8/8/1p1p1p2/K2N4 w - - 0 1",
        "nnnnnnnn/PPPPPPPP/8/8/8/8/8/K6k w - - 0 1",
    ];
    for fen in fens {
        let mut pos = Position::from_fen(fen).unwrap();
        for mv in pos.legal_moves() {
            let san = pos.format_san(mv).unwrap();
            assert_eq!(pos.parse_san(&san).unwrap(), mv);
            let undo = pos.make_move(mv);
            for mv2 in pos.legal_moves() {
                let san2 = pos.format_san(mv2).unwrap();
                assert_eq!(pos.parse_san(&san2).unwrap(), mv2);
            }
            pos.unmake_move(mv, undo);
        }
    }
}
