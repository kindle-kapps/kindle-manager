export type Mode = 'device' | 'simulator';
export type Page = 'home' | 'screen' | 'library' | 'manga' | 'settings' | 'tools';

export interface Preferences {
  mode: Mode;
  name: string;
  hide_serial: boolean;
}

export interface Reading {
  title: string;
  author?: string;
  progress?: number;
  cover?: string;
}

export interface Status {
  usb: boolean;
  ssh: boolean;
  model?: string;
  code?: string;
  serial?: string;
  firmware?: string;
  jailbreak?: boolean;
  koreader?: string;
  running?: boolean;
  autostart?: boolean;
  amazon_blocks?: number;
  battery?: number;
  total?: number;
  free?: number;
  wifi?: string;
  ip?: string;
  uptime?: string;
  temperature?: string;
  reading?: Reading;
}

export interface Entry {
  path: string;
  name: string;
  size: number;
  directory: boolean;
  protected: boolean;
  junk: boolean;
  format: string;
}

export interface Job {
  id: string;
  label: string;
  detail: string;
  done: number;
  total: number;
  state: 'queued' | 'running' | 'done' | 'failed' | 'cancelled';
}

export interface MangaOptions {
  split: boolean;
  trim: boolean;
}

export interface Sample {
  before: string;
  after: string[];
}

export type SettingValue = boolean | number | string | null;
export type Values = Record<string, SettingValue>;
export interface Change { key: string; before: SettingValue; after: SettingValue }
export interface ReadingStats {
  days: { date: string; pages: number; seconds: number }[];
  books: { title: string; seconds: number }[];
  streak: number;
  longest: number;
}
