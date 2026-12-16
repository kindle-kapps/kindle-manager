import type { Failure } from './i18n';

export type Language = 'en' | 'es';
export type Mode = 'device' | 'simulator';
export type Page = 'home' | 'screen' | 'library' | 'manga' | 'settings' | 'tools' | 'apps';

export interface Preferences {
  mode: Mode;
  name: string | null;
  language: Language;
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
  mountable?: boolean;
  mount_id?: string | null;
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
  uptime?: number;
  temperature?: number;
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

export type JobLabel =
  | { kind: 'library_deletion' | 'save_settings' | 'restore_settings' | 'upload_patches' | 'upload_fonts' }
  | { kind: 'restart_kindle' | 'restart_reader' | 'restore_zip' | 'backup' | 'export_notes' | 'install_store' }
  | { kind: 'upload'; folder: string }
  | { kind: 'manga'; title: string };

export type JobProgress =
  | { kind: 'file' | 'backing_up' | 'deleting' | 'reading'; name: string }
  | { kind: 'transferring'; name: string; done: number; total: number }
  | { kind: 'optimizing_page'; page: number; total: number }
  | { kind: 'copying_manga'; title: string }
  | { kind: 'waiting_for_reader' }
  | { kind: 'validating' | 'restoring'; path: string };

export interface Job {
  id: string;
  label: JobLabel;
  detail: JobProgress | null;
  error: Failure | null;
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
  books: { title: string | null; seconds: number }[];
  streak: number;
  longest: number;
}

export interface StoreStatus { installed: string | null; bundled: string }
