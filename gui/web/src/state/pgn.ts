import type { EffectiveOutcome, GameMode, TimeControlConfig } from './gameTypes';

export interface PgnExportInput {
  startFen: string;
  movesSan: string[];
  outcome: EffectiveOutcome;
  mode: GameMode;
  whiteName: string;
  blackName: string;
  timeControl: TimeControlConfig;
  date?: Date;
}

const MAX_LINE_LENGTH = 80;

function pad2(n: number): string {
  return String(n).padStart(2, '0');
}

function escapePgnTagValue(value: string): string {
  return value.replace(/[\r\n]+/g, ' ').replace(/\\/g, '\\\\').replace(/"/g, '\\"');
}

function formatPgnDate(date: Date): string {
  return `${date.getFullYear()}.${pad2(date.getMonth() + 1)}.${pad2(date.getDate())}`;
}

export function buildPgnFilename(date: Date = new Date()): string {
  return (
    `vanguard-${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}` +
    `-${pad2(date.getHours())}${pad2(date.getMinutes())}${pad2(date.getSeconds())}.pgn`
  );
}

function eventForMode(mode: GameMode): string {
  switch (mode) {
    case 'play_ai':
      return 'Vanguard vs AI';
    case 'pass_and_play':
      return 'Vanguard Pass & Play';
    case 'analysis':
      return 'Vanguard Analysis';
    case 'ai_vs_ai':
      return 'Vanguard Engine Match';
  }
}

function resultForOutcome(outcome: EffectiveOutcome): string {
  switch (outcome.kind) {
    case 'ongoing':
      return '*';
    case 'draw':
      return '1/2-1/2';
    case 'checkmate':
    case 'stalemate_loss':
    case 'resign':
    case 'timeout':
      return outcome.winner === 'w' ? '1-0' : '0-1';
  }
}

function terminationForOutcome(outcome: EffectiveOutcome): string | null {
  switch (outcome.kind) {
    case 'ongoing':
      return null;
    case 'checkmate':
      return 'checkmate';
    case 'stalemate_loss':
      return 'stalemate-loss';
    case 'draw': {
      switch (outcome.reason) {
        case 'threefold':
          return 'threefold repetition';
        case 'fifty_move':
          return '50-move rule';
        case 'insufficient_material':
          return 'insufficient material';
      }
      return 'draw';
    }
    case 'resign':
      return 'resignation';
    case 'timeout':
      return 'time forfeit';
  }
}

function formatTimeControlTag(mode: GameMode, timeControl: TimeControlConfig): string {
  if (mode === 'analysis' || timeControl.baseMs <= 0) {
    return '-';
  }
  return `${Math.round(timeControl.baseMs / 1000)}+${Math.round(timeControl.incMs / 1000)}`;
}

function parseStartFenClock(fen: string): { side: 'w' | 'b'; fullmove: number } {
  const parts = fen.trim().split(/\s+/);
  const side: 'w' | 'b' = parts[1] === 'b' ? 'b' : 'w';
  const parsed = Number.parseInt(parts[5] ?? '1', 10);
  const fullmove = Number.isFinite(parsed) && parsed > 0 ? parsed : 1;
  return { side, fullmove };
}

function wrapTokens(tokens: string[]): string {
  const lines: string[] = [];
  let line = '';

  for (const token of tokens) {
    if (!line) {
      line = token;
    } else if (line.length + 1 + token.length <= MAX_LINE_LENGTH) {
      line += ` ${token}`;
    } else {
      lines.push(line);
      line = token;
    }
  }

  if (line) {
    lines.push(line);
  }
  return lines.join('\n');
}

export function formatPgnGame(input: PgnExportInput): string {
  const date = input.date ?? new Date();
  const result = resultForOutcome(input.outcome);
  const termination = terminationForOutcome(input.outcome);
  const timeControlTag = formatTimeControlTag(input.mode, input.timeControl);

  const headers: string[] = [
    `[Event "${escapePgnTagValue(eventForMode(input.mode))}"]`,
    '[Site "Vanguard Web GUI"]',
    `[Date "${formatPgnDate(date)}"]`,
    '[Round "-"]',
    `[White "${escapePgnTagValue(input.whiteName)}"]`,
    `[Black "${escapePgnTagValue(input.blackName)}"]`,
    `[Result "${result}"]`,
    '[Variant "custom-variant"]',
    '[SetUp "1"]',
    `[FEN "${escapePgnTagValue(input.startFen)}"]`,
    `[TimeControl "${timeControlTag}"]`,
  ];

  if (termination !== null) {
    headers.push(`[Termination "${termination}"]`);
  }

  const start = parseStartFenClock(input.startFen);
  let side = start.side;
  let fullmove = start.fullmove;
  const movetextTokens: string[] = [];

  for (let i = 0; i < input.movesSan.length; i += 1) {
    const san = input.movesSan[i];
    if (i === 0 && side === 'b') {
      movetextTokens.push(`${fullmove}...`, san);
      side = 'w';
      fullmove += 1;
    } else if (side === 'w') {
      movetextTokens.push(`${fullmove}.`, san);
      side = 'b';
    } else {
      movetextTokens.push(san);
      side = 'w';
      fullmove += 1;
    }
  }

  movetextTokens.push(result);
  return `${headers.join('\n')}\n\n${wrapTokens(movetextTokens)}\n`;
}

export function downloadPgnFile(pgn: string, filename: string): boolean {
  if (
    typeof document === 'undefined' ||
    typeof URL === 'undefined' ||
    typeof URL.createObjectURL !== 'function'
  ) {
    return false;
  }

  let url: string | null = null;
  try {
    const blob = new Blob([pgn], { type: 'application/x-chess-pgn;charset=utf-8' });
    url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = filename;
    link.style.display = 'none';
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
    const createdUrl = url;
    window.setTimeout(() => {
      if (typeof URL.revokeObjectURL === 'function') {
        URL.revokeObjectURL(createdUrl);
      }
    }, 1000);
    return true;
  } catch {
    if (url && typeof URL.revokeObjectURL === 'function') {
      URL.revokeObjectURL(url);
    }
    return false;
  }
}
