import type { EffectiveOutcome, GameMode, TimeControlConfig } from './gameTypes';
import {
  getMainlineIds,
  hasBranches,
  type VariationTree,
} from './variationTree';

export interface PgnExportInput {
  startFen: string;
  movesSan: string[];
  outcome: EffectiveOutcome;
  mode: GameMode;
  whiteName: string;
  blackName: string;
  timeControl: TimeControlConfig;
  tree?: VariationTree;
  sanById?: ReadonlyMap<number, string>;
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
  const movetextTokens =
    input.tree && hasBranches(input.tree)
      ? emitVariationLineTokens(
          input.tree,
          input.sanById,
          getMainlineIds(input.tree)[0],
          start.side,
          start.fullmove,
        )
      : emitLinearTokens(input.movesSan, start.side, start.fullmove);

  movetextTokens.push(result);
  return `${headers.join('\n')}\n\n${wrapTokens(movetextTokens)}\n`;
}

function emitLinearTokens(
  movesSan: readonly string[],
  startSide: 'w' | 'b',
  startFullmove: number,
): string[] {
  let side = startSide;
  let fullmove = startFullmove;
  const tokens: string[] = [];

  for (let i = 0; i < movesSan.length; i += 1) {
    const san = movesSan[i];
    if (i === 0 && side === 'b') {
      tokens.push(`${fullmove}...`, san);
      side = 'w';
      fullmove += 1;
    } else if (side === 'w') {
      tokens.push(`${fullmove}.`, san);
      side = 'b';
    } else {
      tokens.push(san);
      side = 'w';
      fullmove += 1;
    }
  }

  return tokens;
}

function emitVariationLineTokens(
  tree: VariationTree,
  sanById: ReadonlyMap<number, string> | undefined,
  startNodeId: number | undefined,
  startSide: 'w' | 'b',
  startFullmove: number,
): string[] {
  const tokens: string[] = [];
  let curId: number | undefined = startNodeId;
  let side = startSide;
  let fullmove = startFullmove;
  let isFirst = true;
  let forceNumber = true;

  while (curId !== undefined) {
    const node = tree.nodes[curId];
    if (!node) {
      break;
    }

    if (side === 'w') {
      tokens.push(`${fullmove}.`);
    } else if (forceNumber) {
      tokens.push(`${fullmove}...`);
    }

    const label = sanById?.get(curId) ?? node.uci;
    tokens.push(label);
    forceNumber = false;

    const parent = node.parentId !== null ? tree.nodes[node.parentId] : undefined;
    const isRootMainline = node.parentId === 0 && startNodeId === parent?.children[0];
    if (parent && parent.children.length > 1 && (!isFirst || isRootMainline)) {
      const alts = parent.children.slice(1);
      for (const altId of alts) {
        const altTokens = emitVariationLineTokens(tree, sanById, altId, side, fullmove);
        if (altTokens.length > 0) {
          altTokens[0] = `(${altTokens[0]}`;
          altTokens[altTokens.length - 1] = `${altTokens[altTokens.length - 1]})`;
          tokens.push(...altTokens);
          forceNumber = true;
        }
      }
    }

    if (side === 'b') {
      fullmove += 1;
      side = 'w';
    } else {
      side = 'b';
    }

    isFirst = false;
    curId = node.children.length > 0 ? node.children[0] : undefined;
  }

  return tokens;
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
