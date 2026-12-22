use crate::attacks;
use crate::movegen::{self, MoveList};
use crate::moves::Move;
use crate::types::{Bitboard, Color, DrawReason, File, GameStatus, Piece, Rank, Square};
use crate::variant::{self, STARTPOS_FEN};
use crate::zobrist;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct UndoInfo {
    pub captured: Option<Piece>,
    pub prev_halfmove_clock: u16,
    pub prev_hash: u64,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct NullUndo {
    pub prev_halfmove_clock: u16,
    pub prev_hash: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Position {
    pub(crate) pieces: [Bitboard; 6],
    pub(crate) colors: [Bitboard; 2],
    pub(crate) mailbox: [Option<(Color, Piece)>; 64],
    pub(crate) side_to_move: Color,
    pub(crate) halfmove_clock: u16,
    pub(crate) fullmove_number: u32,
    pub(crate) hash: u64,
    pub(crate) history: Vec<u64>,
}

impl Position {
    pub fn empty() -> Position {
        Position {
            pieces: [Bitboard::EMPTY; 6],
            colors: [Bitboard::EMPTY; 2],
            mailbox: [None; 64],
            side_to_move: Color::White,
            halfmove_clock: 0,
            fullmove_number: 1,
            hash: 0,
            history: Vec::new(),
        }
    }

    pub fn startpos() -> Position {
        Position::from_fen(STARTPOS_FEN).expect("built-in STARTPOS_FEN must be valid")
    }

    #[inline]
    pub fn side_to_move(&self) -> Color {
        self.side_to_move
    }

    #[inline]
    pub fn halfmove_clock(&self) -> u16 {
        self.halfmove_clock
    }

    #[inline]
    pub fn fullmove_number(&self) -> u32 {
        self.fullmove_number
    }

    #[inline]
    pub fn hash(&self) -> u64 {
        self.hash
    }

    #[inline]
    pub fn history(&self) -> &[u64] {
        &self.history
    }

    #[inline]
    pub fn piece_at(&self, sq: Square) -> Option<(Color, Piece)> {
        self.mailbox[sq.index()]
    }

    #[inline]
    pub fn occupancy(&self) -> Bitboard {
        self.colors[0] | self.colors[1]
    }

    #[inline]
    pub fn color_occupancy(&self, color: Color) -> Bitboard {
        self.colors[color.index()]
    }

    #[inline]
    pub fn piece_occupancy(&self, piece: Piece) -> Bitboard {
        self.pieces[piece.index()]
    }

    #[inline]
    pub fn color_piece_occupancy(&self, color: Color, piece: Piece) -> Bitboard {
        self.colors[color.index()] & self.pieces[piece.index()]
    }

    #[inline]
    pub fn non_pawn_piece_count(&self, color: Color) -> u32 {
        let own = self.colors[color.index()];
        let majors_minors = self.pieces[Piece::Knight.index()]
            | self.pieces[Piece::Bishop.index()]
            | self.pieces[Piece::Rook.index()]
            | self.pieces[Piece::Queen.index()];
        (own & majors_minors).count()
    }

    #[inline]
    pub fn king_square(&self, color: Color) -> Option<Square> {
        self.color_piece_occupancy(color, Piece::King).lsb()
    }

    pub(crate) fn put_piece(&mut self, color: Color, piece: Piece, sq: Square) {
        debug_assert!(self.mailbox[sq.index()].is_none());
        self.pieces[piece.index()].set(sq);
        self.colors[color.index()].set(sq);
        self.mailbox[sq.index()] = Some((color, piece));
        self.hash ^= zobrist::piece_key(color, piece, sq);
    }

    pub(crate) fn remove_piece(&mut self, sq: Square) -> Option<(Color, Piece)> {
        let (color, piece) = self.mailbox[sq.index()]?;
        self.pieces[piece.index()].clear(sq);
        self.colors[color.index()].clear(sq);
        self.mailbox[sq.index()] = None;
        self.hash ^= zobrist::piece_key(color, piece, sq);
        Some((color, piece))
    }

    /// Returns true if `sq` is attacked by any piece belonging to `attacker`.
    /// Uses `knight_attackers_to` because variant knight attacks are asymmetric.
    #[inline]
    pub fn is_square_attacked_by(&self, sq: Square, attacker: Color) -> bool {
        self.is_square_attacked_by_with_occ(sq, attacker, self.occupancy(), Bitboard(!0u64))
    }

    /// Returns true if `sq` is attacked by any `attacker` piece in `attacker_mask`
    /// under an arbitrary board occupancy `occ`.
    /// Uses `knight_attackers_to` because variant knight attacks are asymmetric.
    #[inline]
    pub fn is_square_attacked_by_with_occ(
        &self,
        sq: Square,
        attacker: Color,
        occ: Bitboard,
        attacker_mask: Bitboard,
    ) -> bool {
        let atk_occ = self.colors[attacker.index()] & attacker_mask;

        // Pawns attacking `sq` sit on the squares that a defender-colored pawn on `sq` attacks.
        let pawn_attackers = attacks::pawn_attacks(attacker.opposite(), sq);
        if (pawn_attackers & atk_occ & self.pieces[Piece::Pawn.index()]).is_not_empty() {
            return true;
        }

        // Reverse knight table handles orthogonal 2-then-1 asymmetry.
        let knight_attackers = attacks::knight_attackers_to(sq, occ);
        if (knight_attackers & atk_occ & self.pieces[Piece::Knight.index()]).is_not_empty() {
            return true;
        }

        if (attacks::king_attacks(sq) & atk_occ & self.pieces[Piece::King.index()]).is_not_empty() {
            return true;
        }

        let queens = self.pieces[Piece::Queen.index()];
        let diag_attackers = atk_occ & (self.pieces[Piece::Bishop.index()] | queens);
        if (attacks::bishop_attacks(sq, occ) & diag_attackers).is_not_empty() {
            return true;
        }

        let ortho_attackers = atk_occ & (self.pieces[Piece::Rook.index()] | queens);
        (attacks::rook_attacks(sq, occ) & ortho_attackers).is_not_empty()
    }

    #[inline]
    pub fn is_in_check(&self, color: Color) -> bool {
        match self.king_square(color) {
            Some(ksq) => self.is_square_attacked_by(ksq, color.opposite()),
            None => false,
        }
    }

    /// Applies a pseudo-legal move to the position and returns undo state.
    ///
    /// # Panics
    /// Panics if `mv.from()` is empty, or (in debug builds) if piece ownership,
    /// capture flags, or board invariants are violated.
    pub fn make_move(&mut self, mv: Move) -> UndoInfo {
        let us = self.side_to_move;
        let them = us.opposite();
        let from = mv.from();
        let to = mv.to();

        let prev_halfmove_clock = self.halfmove_clock;
        let prev_hash = self.hash;
        self.history.push(prev_hash);

        let moved = self
            .remove_piece(from)
            .expect("make_move source square must contain a piece");
        debug_assert_eq!(moved.0, us);
        let moved_piece = moved.1;

        let captured = self.remove_piece(to).map(|(c, p)| {
            debug_assert_eq!(c, them);
            p
        });
        debug_assert_eq!(captured.is_some(), mv.is_capture());

        let placed_piece = mv.promotion_piece().unwrap_or(moved_piece);
        self.put_piece(us, placed_piece, to);

        if moved_piece == Piece::Pawn || captured.is_some() {
            self.halfmove_clock = 0;
        } else {
            self.halfmove_clock = self.halfmove_clock.saturating_add(1);
        }

        if us == Color::Black {
            self.fullmove_number = self.fullmove_number.saturating_add(1);
        }

        self.side_to_move = them;
        self.hash ^= zobrist::side_key();

        #[cfg(debug_assertions)]
        debug_assert!(self.check_invariants());

        UndoInfo {
            captured,
            prev_halfmove_clock,
            prev_hash,
        }
    }

    /// Reverts a move previously applied with [`Position::make_move`].
    ///
    /// # Panics
    /// Panics if `mv.to()` is empty, or (in debug builds) if `undo` does not match
    /// the preceding `make_move` call or board invariants are violated.
    pub fn unmake_move(&mut self, mv: Move, undo: UndoInfo) {
        let them = self.side_to_move;
        let us = them.opposite();
        let from = mv.from();
        let to = mv.to();

        self.side_to_move = us;
        self.hash ^= zobrist::side_key();

        let placed = self
            .remove_piece(to)
            .expect("unmake_move destination square must contain a piece");
        debug_assert_eq!(placed.0, us);

        let restored_piece = if mv.is_promotion() {
            Piece::Pawn
        } else {
            placed.1
        };
        self.put_piece(us, restored_piece, from);

        if let Some(cap) = undo.captured {
            self.put_piece(them, cap, to);
        }

        if us == Color::Black {
            self.fullmove_number = self.fullmove_number.saturating_sub(1);
        }
        self.halfmove_clock = undo.prev_halfmove_clock;

        let popped = self.history.pop();
        debug_assert_eq!(popped, Some(undo.prev_hash));
        debug_assert_eq!(self.hash, undo.prev_hash);
        #[cfg(debug_assertions)]
        debug_assert!(self.check_invariants());
    }

    /// Passes the turn (for null-move pruning in search).
    pub fn make_null_move(&mut self) -> NullUndo {
        let prev_halfmove_clock = self.halfmove_clock;
        let prev_hash = self.hash;
        self.history.push(prev_hash);
        self.halfmove_clock = 0;
        self.side_to_move = self.side_to_move.opposite();
        self.hash ^= zobrist::side_key();
        #[cfg(debug_assertions)]
        debug_assert!(self.check_invariants());
        NullUndo {
            prev_halfmove_clock,
            prev_hash,
        }
    }

    /// Reverts a null move made with `make_null_move`.
    pub fn unmake_null_move(&mut self, undo: NullUndo) {
        self.side_to_move = self.side_to_move.opposite();
        self.hash ^= zobrist::side_key();
        self.halfmove_clock = undo.prev_halfmove_clock;
        let popped = self.history.pop();
        debug_assert_eq!(popped, Some(undo.prev_hash));
        debug_assert_eq!(self.hash, undo.prev_hash);
        #[cfg(debug_assertions)]
        debug_assert!(self.check_invariants());
    }

    /// Counts occurrences of the current position hash within the reversible history window.
    pub fn repetition_count(&self) -> u32 {
        let mut count = 1u32;
        let limit = (self.halfmove_clock as usize).min(self.history.len());
        let start = self.history.len() - limit;
        for &h in &self.history[start..] {
            if h == self.hash {
                count += 1;
            }
        }
        count
    }

    #[inline]
    pub fn is_threefold_repetition(&self) -> bool {
        self.repetition_count() >= 3
    }

    #[inline]
    pub fn is_fifty_move_draw(&self) -> bool {
        self.halfmove_clock >= 100
    }

    /// Standard FIDE insufficient material: K vs K, K+B vs K, K+N vs K, or same-color K+B vs K+B.
    pub fn is_insufficient_material(&self) -> bool {
        let pawns = self.pieces[Piece::Pawn.index()];
        let rooks = self.pieces[Piece::Rook.index()];
        let queens = self.pieces[Piece::Queen.index()];
        if (pawns | rooks | queens).is_not_empty() {
            return false;
        }

        let wb = self.color_piece_occupancy(Color::White, Piece::Bishop);
        let bb = self.color_piece_occupancy(Color::Black, Piece::Bishop);
        let wn = self.color_piece_occupancy(Color::White, Piece::Knight);
        let bn = self.color_piece_occupancy(Color::Black, Piece::Knight);

        let total_minors = wb.count() + bb.count() + wn.count() + bn.count();
        match total_minors {
            0 | 1 => true,
            2 if wb.count() == 1 && bb.count() == 1 => {
                let wsq = wb.lsb().expect("wb has 1 bit");
                let bsq = bb.lsb().expect("bb has 1 bit");
                wsq.is_light_square() == bsq.is_light_square()
            }
            _ => false,
        }
    }

    /// Clones board state without copying the full repetition history (for `&self` queries).
    #[inline]
    pub(crate) fn clone_board_only(&self) -> Position {
        Position {
            pieces: self.pieces,
            colors: self.colors,
            mailbox: self.mailbox,
            side_to_move: self.side_to_move,
            halfmove_clock: self.halfmove_clock,
            fullmove_number: self.fullmove_number,
            hash: self.hash,
            history: Vec::with_capacity(1),
        }
    }

    pub fn legal_moves(&self) -> MoveList {
        let mut copy = self.clone_board_only();
        let mut list = MoveList::new();
        movegen::generate_legal_moves(&mut copy, &mut list);
        list
    }

    pub fn has_legal_moves(&self) -> bool {
        let mut copy = self.clone_board_only();
        movegen::has_legal_moves(&mut copy)
    }

    pub fn parse_uci_move(&self, s: &str) -> Result<Move, String> {
        movegen::resolve_uci_move(self, s)
    }

    /// Evaluates terminal/draw status.
    /// Checkmate and stalemate (both loss in Vanguard) always take priority over draw rules.
    pub fn game_status(&self) -> GameStatus {
        if !self.has_legal_moves() {
            return variant::status_when_no_legal_moves(
                self.side_to_move,
                self.is_in_check(self.side_to_move),
            );
        }
        if self.is_fifty_move_draw() {
            return GameStatus::Draw(DrawReason::FiftyMoveRule);
        }
        if self.is_threefold_repetition() {
            return GameStatus::Draw(DrawReason::ThreefoldRepetition);
        }
        if self.is_insufficient_material() {
            return GameStatus::Draw(DrawReason::InsufficientMaterial);
        }
        GameStatus::Ongoing
    }

    pub fn to_ascii_diagram(&self) -> String {
        let mut out = String::new();
        for &rank in Rank::ALL.iter().rev() {
            out.push(rank.to_char());
            out.push(' ');
            for &file in &File::ALL {
                let sq = Square::from_coords(file, rank);
                let ch = match self.piece_at(sq) {
                    Some((c, p)) => p.to_char(c),
                    None => '.',
                };
                out.push(ch);
                out.push(' ');
            }
            out.push('\n');
        }
        out.push_str("  a b c d e f g h\n");
        out.push_str(&format!(
            "FEN: {}\nSide: {:?}  Halfmove: {}  Fullmove: {}  Hash: {:016x}\n",
            self.to_fen(),
            self.side_to_move,
            self.halfmove_clock,
            self.fullmove_number,
            self.hash
        ));
        out
    }

    #[cfg(debug_assertions)]
    fn check_invariants(&self) -> bool {
        let mut colors = [Bitboard::EMPTY; 2];
        let mut pieces = [Bitboard::EMPTY; 6];
        for idx in 0..64u8 {
            let sq = Square::from_index_unchecked(idx);
            if let Some((c, p)) = self.mailbox[idx as usize] {
                colors[c.index()].set(sq);
                pieces[p.index()].set(sq);
            }
        }
        colors == self.colors
            && pieces == self.pieces
            && (colors[0] & colors[1]).is_empty()
            && self.hash == zobrist::compute_hash(self)
    }
}
