export type BoardThemeId = 'slate' | 'walnut' | 'forest' | 'classic';

export interface BoardTheme {
  id: BoardThemeId;
  label: string;
  light: string;
  dark: string;
  coordOnLight: string;
  coordOnDark: string;
  lastMove: string;
  selected: string;
}

export const BOARD_THEMES: Record<BoardThemeId, BoardTheme> = {
  slate: {
    id: 'slate',
    label: 'Slate',
    light: '#cfd6de',
    dark: '#6c7d91',
    coordOnLight: '#4e5d6e',
    coordOnDark: '#dfe5ec',
    lastMove: 'rgba(246, 213, 92, 0.42)',
    selected: 'rgba(79, 143, 91, 0.50)',
  },
  walnut: {
    id: 'walnut',
    label: 'Walnut',
    light: '#e8d5b5',
    dark: '#a4754d',
    coordOnLight: '#7b5332',
    coordOnDark: '#f2e4cc',
    lastMove: 'rgba(245, 205, 65, 0.45)',
    selected: 'rgba(92, 158, 92, 0.50)',
  },
  forest: {
    id: 'forest',
    label: 'Forest',
    light: '#eeeed2',
    dark: '#769656',
    coordOnLight: '#56723b',
    coordOnDark: '#f4f4df',
    lastMove: 'rgba(246, 246, 105, 0.50)',
    selected: 'rgba(45, 130, 181, 0.45)',
  },
  classic: {
    id: 'classic',
    label: 'Classic',
    light: '#f0d9b5',
    dark: '#b58863',
    coordOnLight: '#8a6240',
    coordOnDark: '#f5e4ca',
    lastMove: 'rgba(205, 210, 106, 0.52)',
    selected: 'rgba(20, 85, 30, 0.48)',
  },
};

export const BOARD_THEME_LIST: BoardTheme[] = [
  BOARD_THEMES.slate,
  BOARD_THEMES.walnut,
  BOARD_THEMES.forest,
  BOARD_THEMES.classic,
];
