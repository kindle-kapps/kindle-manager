import { invoke, isTauri } from '@tauri-apps/api/core';
import { open, save } from '@tauri-apps/plugin-dialog';
import type { Preferences, Status } from './types';

export const desktop = isTauri();

export const initialPreferences: Preferences = {
  mode: 'device', name: 'Mi Kindle', hide_serial: true,
};

const demoStatus: Status = {
  usb: false, ssh: true, model: 'Kindle Basic (8.ª generación)', code: '0K9',
  serial: 'G000K9DEMO000000', firmware: '5.16.2.1.1', jailbreak: true,
  koreader: '2025.10', running: true, autostart: true, amazon_blocks: 12,
  battery: 78, total: 3435973836, free: 2201170739, wifi: 'Conectado',
  ip: '192.168.1.42', uptime: '6 h 24 min',
  reading: { title: 'Cuaderno de viaje', author: 'Inés Vidal', progress: 64 },
};

export async function call<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  if (desktop) return invoke<T>(command, args);
  if (command === 'get_preferences') {
    try { return JSON.parse(localStorage.getItem('kindle-demo') || 'null') || { ...initialPreferences, mode: 'simulator' }; }
    catch { return { ...initialPreferences, mode: 'simulator' } as T; }
  }
  if (command === 'save_preferences') {
    localStorage.setItem('kindle-demo', JSON.stringify(args.preferences));
    return undefined as T;
  }
  if (command === 'device_status') return (args.mode === 'simulator' ? demoStatus : { usb: false, ssh: false }) as T;
  if (command === 'list_jobs') return [] as T;
  throw new Error('Esta acción está disponible en la aplicación de Windows.');
}

export function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export async function chooseFiles(extensions?: string[]): Promise<string[]> {
  if (!desktop) return [];
  const result = await open({ multiple: true, filters: extensions && [{ name: 'Archivos compatibles', extensions }] });
  return Array.isArray(result) ? result : result ? [result] : [];
}

export async function chooseFolder(): Promise<string | null> {
  return desktop ? open({ directory: true, multiple: false }) : null;
}

export async function chooseSave(name: string, extension: string): Promise<string | null> {
  return desktop ? save({ defaultPath: name, filters: [{ name: extension.toUpperCase(), extensions: [extension] }] }) : null;
}

export function formatSize(size?: number): string {
  if (size === undefined || size === null) return '—';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let unit = 0;
  while (size >= 1024 && unit < units.length - 1) { size /= 1024; unit++; }
  return new Intl.NumberFormat('es-ES', { maximumFractionDigits: unit > 1 ? 1 : 0 }).format(size) + ' ' + units[unit];
}
