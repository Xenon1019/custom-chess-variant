#!/usr/bin/env python3
"""End-to-end UCI protocol verification for Vanguard (stdlib only)."""

import argparse
from pathlib import Path
import subprocess
import sys
import threading
import queue
import time

VALID_PREFIXES = ("id ", "option ", "uciok", "readyok", "info ", "bestmove ")


class UciClient:
    def __init__(self, binary: str):
        self.proc = subprocess.Popen(
            [binary],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            bufsize=1,
        )
        self.stdout_q: "queue.Queue[str]" = queue.Queue()
        self.stderr_lines: list[str] = []
        self.all_stdout: list[str] = []
        self._t_out = threading.Thread(target=self._read_stdout, daemon=True)
        self._t_err = threading.Thread(target=self._read_stderr, daemon=True)
        self._t_out.start()
        self._t_err.start()

    def _read_stdout(self):
        assert self.proc.stdout is not None
        for line in self.proc.stdout:
            s = line.rstrip("\r\n")
            self.all_stdout.append(s)
            self.stdout_q.put(s)

    def _read_stderr(self):
        assert self.proc.stderr is not None
        for line in self.proc.stderr:
            self.stderr_lines.append(line.rstrip("\r\n"))

    def send(self, cmd: str):
        assert self.proc.stdin is not None
        self.proc.stdin.write(cmd + "\n")
        self.proc.stdin.flush()

    def read_until(self, target_prefix: str, timeout: float = 5.0) -> list[str]:
        deadline = time.monotonic() + timeout
        lines = []
        while time.monotonic() < deadline:
            remaining = max(0.05, deadline - time.monotonic())
            try:
                line = self.stdout_q.get(timeout=remaining)
            except queue.Empty:
                break
            lines.append(line)
            if line == target_prefix or line.startswith(target_prefix):
                return lines
        raise TimeoutError(
            f"Timed out waiting for '{target_prefix}'. Received: {lines}"
        )

    def close(self) -> int:
        self.send("quit")
        rc = self.proc.wait(timeout=5.0)
        self._t_out.join(timeout=1.0)
        self._t_err.join(timeout=1.0)
        return rc


def main():
    default_bin = str(Path(__file__).resolve().parent.parent / "target" / "release" / "vanguard")
    parser = argparse.ArgumentParser(description="Test Vanguard UCI protocol")
    parser.add_argument("--bin", default=default_bin, help="Engine binary path")
    args = parser.parse_args()

    client = UciClient(args.bin)
    try:
        # 1. Handshake & options
        client.send("uci")
        uci_lines = client.read_until("uciok")
        assert any(l.startswith("id name Vanguard") for l in uci_lines), uci_lines
        assert any(l.startswith("id author ") for l in uci_lines), uci_lines
        assert any("option name Hash type spin" in l for l in uci_lines), uci_lines
        assert any("option name Clear Hash type button" in l for l in uci_lines), uci_lines
        assert any("option name UCI_Variant type combo" in l for l in uci_lines), uci_lines
        assert any("option name MoveNotation type combo" in l for l in uci_lines), uci_lines
        assert any("option name UseNNUE type check default true" in l for l in uci_lines), uci_lines
        assert any("option name EvalFile type string default assets/vanguard.nnue" in l for l in uci_lines), uci_lines
        assert any("option name MultiPV type spin default 1 min 1 max 256" in l for l in uci_lines), uci_lines
        assert any("option name SyzygyPath type string default <empty>" in l for l in uci_lines), uci_lines
        assert any("option name SyzygyProbeDepth type spin default 1 min 1 max 64" in l for l in uci_lines), uci_lines
        assert any("option name SyzygyProbeLimit type spin default 5 min 0 max 5" in l for l in uci_lines), uci_lines
        assert any("option name Syzygy50MoveRule type check default true" in l for l in uci_lines), uci_lines
        print("OK handshake")

        client.send("isready")
        assert client.read_until("readyok")[-1] == "readyok"
        print("OK isready/readyok")

        # 2. Modified startpos (Kd1/Qe1) move sequence
        client.send("position startpos moves d2d3 e7e6 e1d2")
        client.send("go depth 3")
        lines = client.read_until("bestmove ")
        assert any(l.startswith("info depth 3 ") and " tbhits " in l for l in lines), lines
        assert not any(" multipv " in l for l in lines if l.startswith("info ")), lines
        assert lines[-1].startswith("bestmove ") and lines[-1] != "bestmove 0000", lines
        print("OK startpos Kd1/Qe1 + go depth 3")

        # 3. FEN castling & EP normalization
        client.send("position fen rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBKQBNR w KQkq e3 0 1 moves d2d3")
        client.send("isready")
        assert client.read_until("readyok")[-1] == "readyok"
        print("OK FEN normalization")

        # 4. Promotions: bare & exact accepted; wrong & king rejected to stderr
        client.send("position fen 8/PPPPPPPP/8/8/8/8/8/K6k w - - 0 1 moves a7a8")
        client.send("position fen 8/PPPPPPPP/8/8/8/8/8/K6k w - - 0 1 moves a7a8r")
        client.send("position fen 8/PPPPPPPP/8/8/8/8/8/K6k w - - 0 1 moves a7a8q")
        client.send("position fen 8/PPPPPPPP/8/8/8/8/8/K6k w - - 0 1 moves d7d8k")
        client.send("isready")
        assert client.read_until("readyok")[-1] == "readyok"
        print("OK promotion input validation")

        # 5. MoveNotation modes (UCI, SAN, Both) on promo mate & stalemate (no suffix!)
        promo_fen = "7k/P3P1pp/8/6K1/4b3/8/8/8 w - - 0 1"
        stale_fen = "7k/8/5K2/6Q1/8/8/8/8 w - - 0 1"

        client.send("setoption name MoveNotation value UCI")
        client.send(f"position fen {promo_fen}")
        client.send("go depth 3")
        lines = client.read_until("bestmove ")
        assert lines[-1] == "bestmove e7e8q", lines

        client.send(f"position fen {stale_fen}")
        client.send("go depth 3")
        lines = client.read_until("bestmove ")
        assert lines[-1] == "bestmove g5g6", lines

        client.send("setoption name MoveNotation value SAN")
        client.send(f"position fen {promo_fen}")
        client.send("go depth 3")
        lines = client.read_until("bestmove ")
        assert lines[-1] == "bestmove e8=Q#", lines

        client.send(f"position fen {stale_fen}")
        client.send("go depth 3")
        lines = client.read_until("bestmove ")
        assert lines[-1] == "bestmove Qg6", lines

        client.send("setoption name MoveNotation value Both")
        client.send(f"position fen {promo_fen}")
        client.send("go depth 3")
        lines = client.read_until("bestmove ")
        assert any(l.startswith("info string pv_san ") for l in lines), lines
        assert "info string bestmove_san e8=Q#" in lines, lines
        assert lines[-1] == "bestmove e7e8q", lines

        client.send(f"position fen {stale_fen}")
        client.send("go depth 3")
        lines = client.read_until("bestmove ")
        assert "info string bestmove_san Qg6" in lines, lines
        assert lines[-1] == "bestmove g5g6", lines
        print("OK MoveNotation (UCI/SAN/Both + stalemate no suffix)")

        # 6. Hash, Clear Hash, ucinewgame
        client.send("setoption name Hash value 32")
        client.send("setoption name Clear Hash")
        client.send("ucinewgame")
        client.send("isready")
        assert client.read_until("readyok")[-1] == "readyok"
        print("OK Hash / Clear Hash / ucinewgame")

        # 6b. MultiPV=3 emission and invalid value rejection
        client.send("setoption name EvalFile value nonexistent_vanguard_net.nnue")
        client.send("setoption name SyzygyPath value nonexistent_vanguard_tb_dir")
        client.send("setoption name MoveNotation value UCI")
        client.send("setoption name MultiPV value 0")
        client.send("setoption name MultiPV value 3")
        client.send("position startpos moves d2d3 e7e6")
        client.send("go depth 3")
        mpv_lines = client.read_until("bestmove ")
        d3_mpv = [l for l in mpv_lines if l.startswith("info depth 3 ") and " multipv " in l]
        assert len(d3_mpv) == 3, d3_mpv
        assert all(f" multipv {k} " in d3_mpv[k - 1] for k in (1, 2, 3)), d3_mpv
        pv1_first = d3_mpv[0].split(" pv ", 1)[1].split()[0]
        assert mpv_lines[-1] == f"bestmove {pv1_first}", mpv_lines
        client.send("setoption name MultiPV value 1")
        client.send("go depth 2")
        reset_lines = client.read_until("bestmove ")
        assert any(l.startswith("info depth 2 ") for l in reset_lines), reset_lines
        assert not any(" multipv " in l for l in reset_lines if l.startswith("info ")), reset_lines
        print("OK MultiPV (3 lines + reset + validation)")

        # 7. Async go infinite + isready + stop
        client.send("setoption name MoveNotation value UCI")
        client.send("position startpos moves d2d3 e7e6")
        client.send("go infinite")
        time.sleep(0.15)
        client.send("isready")
        # Drain info lines until readyok arrives during active search
        ready_lines = client.read_until("readyok", timeout=3.0)
        assert ready_lines[-1] == "readyok", ready_lines
        client.send("stop")
        stop_lines = client.read_until("bestmove ", timeout=3.0)
        assert stop_lines[-1].startswith("bestmove ") and stop_lines[-1] != "bestmove 0000", stop_lines
        print(f"OK async go infinite + isready + stop ({stop_lines[-1]})")

        # 8. Terminal checkmate position -> bestmove 0000
        client.send("position fen 7k/6Q1/5K2/8/8/8/8/8 b - - 0 1")
        client.send("go depth 3")
        term_lines = client.read_until("bestmove ")
        assert term_lines[-1] == "bestmove 0000", term_lines
        print("OK terminal bestmove 0000")

        # 9. Clean exit
        rc = client.close()
        assert rc == 0, f"expected exit code 0, got {rc}"

        # 10. Strict stdout hygiene
        bad = [l for l in client.all_stdout if not l.startswith(VALID_PREFIXES)]
        assert not bad, f"non-UCI lines on stdout: {bad}"
        print(f"OK stdout hygiene ({len(client.all_stdout)} lines checked)")

        # Verify rejected promotion errors landed on stderr individually, and valid moves did not
        assert any("failed to load EvalFile" in l for l in client.stderr_lines), client.stderr_lines
        assert any("failed to load tablebases" in l for l in client.stderr_lines), client.stderr_lines
        assert any("invalid MultiPV value" in l for l in client.stderr_lines), client.stderr_lines
        assert any("a7a8q" in l for l in client.stderr_lines), client.stderr_lines
        assert any("d7d8k" in l for l in client.stderr_lines), client.stderr_lines
        assert not any("a7a8r" in l for l in client.stderr_lines), client.stderr_lines
        assert not any("illegal move 'a7a8'" in l for l in client.stderr_lines), client.stderr_lines
        assert not any("invalid FEN" in l for l in client.stderr_lines), client.stderr_lines
        print("OK stderr diagnostics")

    finally:
        if client.proc.poll() is None:
            client.proc.kill()


if __name__ == "__main__":
    main()
