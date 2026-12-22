#!/usr/bin/env python3
"""Independent pure-Python perft oracle for the Vanguard chess variant.

Implemented strictly from AGENTS.md using only Python 3 stdlib.
"""

from __future__ import annotations

import argparse
import re
import sys

STARTPOS_FEN = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w - - 0 1"

FILES = "abcdefgh"
PROMO_BY_FILE = ("r", "n", "b", "q", "q", "b", "n", "r")
KNIGHT_DELTAS = (
    (2, 1), (2, -1), (-2, 1), (-2, -1),
    (1, 2), (1, -2), (-1, 2), (-1, -2),
)
BISHOP_DIRS = ((1, 1), (1, -1), (-1, 1), (-1, -1))
ROOK_DIRS = ((1, 0), (-1, 0), (0, 1), (0, -1))
KING_DELTAS = BISHOP_DIRS + ROOK_DIRS
CASTLING_RE = re.compile(r"^(?:-|K?Q?k?q?)$")
EP_RE = re.compile(r"^(?:-|[a-h][36])$")
VALID_PIECES = frozenset("PNBRQKpnbrqk")


def sq_index(file_idx: int, rank_idx: int) -> int:
    return (rank_idx << 3) | file_idx


def sq_to_uci(sq: int) -> str:
    return FILES[sq & 7] + str((sq >> 3) + 1)


def is_white_piece(piece: str) -> bool:
    return piece.isupper()


def knight_path(src: int, dst: int) -> tuple[int, int]:
    """Return the two intermediate squares for an orthogonal 2-then-1 knight jump src -> dst."""
    sf, sr = src & 7, src >> 3
    df, dr = (dst & 7) - sf, (dst >> 3) - sr
    if abs(df) == 2 and abs(dr) == 1:
        step = 1 if df > 0 else -1
        return sq_index(sf + step, sr), sq_index(sf + df, sr)
    if abs(dr) == 2 and abs(df) == 1:
        step = 1 if dr > 0 else -1
        return sq_index(sf, sr + step), sq_index(sf, sr + dr)
    raise ValueError(f"invalid knight jump: {sq_to_uci(src)} -> {sq_to_uci(dst)}")


class Position:
    __slots__ = ("board", "white_to_move", "kings")

    def __init__(self, board: list[str | None], white_to_move: bool) -> None:
        self.board = board
        self.white_to_move = white_to_move
        wk = board.index("K") if "K" in board else -1
        bk = board.index("k") if "k" in board else -1
        if wk == -1 or bk == -1:
            raise ValueError("FEN must contain exactly one white king and one black king")
        self.kings = [bk, wk]  # indexed by int(white)

    @classmethod
    def from_fen(cls, fen: str) -> "Position":
        parts = fen.strip().split()
        if len(parts) not in (4, 5, 6):
            raise ValueError(f"invalid FEN field count: {len(parts)}")

        placement, side_tok, castling_tok, ep_tok = parts[:4]
        ranks = placement.split("/")
        if len(ranks) != 8:
            raise ValueError("FEN board must have 8 ranks")

        board: list[str | None] = [None] * 64
        wk_count = 0
        bk_count = 0
        for fen_rank_idx, rank_str in enumerate(ranks):
            r = 7 - fen_rank_idx
            f = 0
            for ch in rank_str:
                if "1" <= ch <= "8":
                    f += int(ch)
                elif ch in VALID_PIECES:
                    if f >= 8:
                        raise ValueError(f"rank overflow in FEN: {rank_str}")
                    board[sq_index(f, r)] = ch
                    if ch == "K":
                        wk_count += 1
                    elif ch == "k":
                        bk_count += 1
                    f += 1
                else:
                    raise ValueError(f"invalid piece character in FEN: {ch!r}")
            if f != 8:
                raise ValueError(f"rank width != 8 in FEN: {rank_str}")

        if wk_count != 1 or bk_count != 1:
            raise ValueError("FEN must contain exactly one K and one k")

        if side_tok == "w":
            white_to_move = True
        elif side_tok == "b":
            white_to_move = False
        else:
            raise ValueError(f"invalid side to move in FEN: {side_tok!r}")

        # Validate castling and EP tokens, then normalize both to '-' per Vanguard rules.
        if not castling_tok or not CASTLING_RE.fullmatch(castling_tok):
            raise ValueError(f"invalid castling token in FEN: {castling_tok!r}")
        if not EP_RE.fullmatch(ep_tok):
            raise ValueError(f"invalid en passant token in FEN: {ep_tok!r}")

        return cls(board, white_to_move)

    def is_attacked(self, target: int, by_white: bool) -> bool:
        board = self.board
        tf, tr = target & 7, target >> 3

        # Pawns
        enemy_pawn = "P" if by_white else "p"
        pawn_src_rank = tr - 1 if by_white else tr + 1
        if 0 <= pawn_src_rank < 8:
            for df in (-1, 1):
                sf = tf + df
                if 0 <= sf < 8 and board[sq_index(sf, pawn_src_rank)] == enemy_pawn:
                    return True

        # Knights (asymmetric: always check intermediate path from knight origin -> target)
        enemy_knight = "N" if by_white else "n"
        for df, dr in KNIGHT_DELTAS:
            sf, sr = tf + df, tr + dr
            if 0 <= sf < 8 and 0 <= sr < 8:
                src = sq_index(sf, sr)
                if board[src] == enemy_knight:
                    m1, m2 = knight_path(src, target)
                    if board[m1] is None and board[m2] is None:
                        return True

        # Kings
        enemy_king = "K" if by_white else "k"
        for df, dr in KING_DELTAS:
            sf, sr = tf + df, tr + dr
            if 0 <= sf < 8 and 0 <= sr < 8 and board[sq_index(sf, sr)] == enemy_king:
                return True

        # Bishops / Queens
        enemy_b = "B" if by_white else "b"
        enemy_q = "Q" if by_white else "q"
        for df, dr in BISHOP_DIRS:
            sf, sr = tf + df, tr + dr
            while 0 <= sf < 8 and 0 <= sr < 8:
                p = board[sq_index(sf, sr)]
                if p is not None:
                    if p == enemy_b or p == enemy_q:
                        return True
                    break
                sf += df
                sr += dr

        # Rooks / Queens
        enemy_r = "R" if by_white else "r"
        for df, dr in ROOK_DIRS:
            sf, sr = tf + df, tr + dr
            while 0 <= sf < 8 and 0 <= sr < 8:
                p = board[sq_index(sf, sr)]
                if p is not None:
                    if p == enemy_r or p == enemy_q:
                        return True
                    break
                sf += df
                sr += dr

        return False

    def generate_pseudo_legal(self) -> list[tuple[int, int, str]]:
        moves: list[tuple[int, int, str]] = []
        board = self.board
        white = self.white_to_move

        pawn_dir = 1 if white else -1
        promo_rank = 7 if white else 0

        for src in range(64):
            piece = board[src]
            if piece is None or is_white_piece(piece) != white:
                continue

            sf, sr = src & 7, src >> 3
            kind = piece.lower()

            if kind == "p":
                nr = sr + pawn_dir
                if 0 <= nr < 8:
                    # Check diagonal captures first (pseudo-legal mandatory capture trigger).
                    has_capture = False
                    for df in (-1, 1):
                        nf = sf + df
                        if 0 <= nf < 8:
                            dst = sq_index(nf, nr)
                            target = board[dst]
                            if target is not None and is_white_piece(target) != white:
                                has_capture = True
                                promo = PROMO_BY_FILE[nf] if nr == promo_rank else ""
                                moves.append((src, dst, promo))
                    # Only allow 1-square push if this pawn has NO diagonal capture available.
                    if not has_capture:
                        dst = sq_index(sf, nr)
                        if board[dst] is None:
                            promo = PROMO_BY_FILE[sf] if nr == promo_rank else ""
                            moves.append((src, dst, promo))

            elif kind == "n":
                for df, dr in KNIGHT_DELTAS:
                    nf, nr = sf + df, sr + dr
                    if 0 <= nf < 8 and 0 <= nr < 8:
                        dst = sq_index(nf, nr)
                        target = board[dst]
                        if target is None or is_white_piece(target) != white:
                            m1, m2 = knight_path(src, dst)
                            if board[m1] is None and board[m2] is None:
                                moves.append((src, dst, ""))

            elif kind == "k":
                for df, dr in KING_DELTAS:
                    nf, nr = sf + df, sr + dr
                    if 0 <= nf < 8 and 0 <= nr < 8:
                        dst = sq_index(nf, nr)
                        target = board[dst]
                        if target is None or is_white_piece(target) != white:
                            moves.append((src, dst, ""))

            else:
                if kind == "b":
                    dirs = BISHOP_DIRS
                elif kind == "r":
                    dirs = ROOK_DIRS
                else:
                    dirs = KING_DELTAS
                for df, dr in dirs:
                    nf, nr = sf + df, sr + dr
                    while 0 <= nf < 8 and 0 <= nr < 8:
                        dst = sq_index(nf, nr)
                        target = board[dst]
                        if target is None:
                            moves.append((src, dst, ""))
                        else:
                            if is_white_piece(target) != white:
                                moves.append((src, dst, ""))
                            break
                        nf += df
                        nr += dr

        return moves

    def make_move(self, move: tuple[int, int, str]) -> tuple[str, str | None, int]:
        src, dst, promo = move
        board = self.board
        moved = board[src]
        assert moved is not None
        captured = board[dst]
        prev_king = self.kings[int(self.white_to_move)]

        board[src] = None
        if promo:
            board[dst] = promo.upper() if self.white_to_move else promo
        else:
            board[dst] = moved
            if moved == "K" or moved == "k":
                self.kings[int(self.white_to_move)] = dst

        self.white_to_move = not self.white_to_move
        return moved, captured, prev_king

    def unmake_move(self, move: tuple[int, int, str], undo: tuple[str, str | None, int]) -> None:
        src, dst, _ = move
        moved, captured, prev_king = undo
        self.white_to_move = not self.white_to_move
        self.board[src] = moved
        self.board[dst] = captured
        self.kings[int(self.white_to_move)] = prev_king

    def generate_legal(self) -> list[tuple[int, int, str]]:
        mover_white = self.white_to_move
        legal: list[tuple[int, int, str]] = []
        for move in self.generate_pseudo_legal():
            undo = self.make_move(move)
            if not self.is_attacked(self.kings[int(mover_white)], not mover_white):
                legal.append(move)
            self.unmake_move(move, undo)
        return legal


def move_to_uci(move: tuple[int, int, str]) -> str:
    src, dst, promo = move
    return sq_to_uci(src) + sq_to_uci(dst) + promo


def perft(pos: Position, depth: int) -> int:
    if depth == 0:
        return 1
    legal = pos.generate_legal()
    if depth == 1:
        return len(legal)
    nodes = 0
    for move in legal:
        undo = pos.make_move(move)
        nodes += perft(pos, depth - 1)
        pos.unmake_move(move, undo)
    return nodes


def main() -> int:
    parser = argparse.ArgumentParser(description="Independent Vanguard perft oracle")
    parser.add_argument("--fen", default=STARTPOS_FEN, help="FEN string (default: Vanguard startpos)")
    parser.add_argument("--depth", type=int, default=1, help="Search depth (default: 1)")
    parser.add_argument("--divide", action="store_true", help="Print per-move node counts")
    args = parser.parse_args()

    if args.depth < 0:
        print("Error: --depth must be >= 0", file=sys.stderr)
        return 2

    try:
        pos = Position.from_fen(args.fen)
    except ValueError as exc:
        print(f"Error: {exc}", file=sys.stderr)
        return 2

    if args.divide:
        if args.depth == 0:
            print("Total: 1")
            return 0
        entries: list[tuple[str, int]] = []
        total = 0
        for move in pos.generate_legal():
            undo = pos.make_move(move)
            count = perft(pos, args.depth - 1)
            pos.unmake_move(move, undo)
            entries.append((move_to_uci(move), count))
            total += count
        for uci, count in sorted(entries):
            print(f"{uci}: {count}")
        print(f"Total: {total}")
    else:
        print(f"Total: {perft(pos, args.depth)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
