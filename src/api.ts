import { invoke, isTauri } from '@tauri-apps/api/core';
import { open, save } from '@tauri-apps/plugin-dialog';
import type { Language, Mode, Preferences, Status, StoreStatus } from './types';

export const desktop = isTauri();

export function initialPreferences(): Preferences {
  const language: Language = navigator.language.toLowerCase().startsWith('es') ? 'es' : 'en';
  return { mode: desktop ? 'device' : 'simulator', name: null, hide_serial: true, language };
}

const demoStatus: Status = {
  usb: false, ssh: true, model: 'kindle_basic_8', code: '0K9',
  serial: 'G000K9DEMO000000', firmware: '5.16.2.1.1', jailbreak: true,
  koreader: '2025.10', running: true, autostart: true, amazon_blocks: 12,
  battery: 78, total: 3435973836, free: 2201170739, wifi: 'connected',
  ip: '192.168.1.42', uptime: 23040,
  reading: { title: 'Terra Nova', author: 'Alex Vidal', progress: 64 },
};

export async function call<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  if (desktop) return invoke<T>(command, args);
  if (command === 'get_preferences') {
    try {
      const saved = JSON.parse(localStorage.getItem('kindle-demo') ?? 'null') as Partial<Preferences> | null;
      if (!saved) return null as T;
      return { ...initialPreferences(), ...saved, language: saved.language === 'es' ? 'es' : 'en' } as T;
    } catch { return null as T; }
  }
  if (command === 'save_preferences') {
    localStorage.setItem('kindle-demo', JSON.stringify(args.preferences));
    return undefined as T;
  }
  if (command === 'device_status') return (args.mode === 'simulator' ? demoStatus : { usb: false, ssh: false }) as T;
  if (command === 'list_jobs') return [] as T;
  throw { code: 'desktop_required' };
}

export async function chooseFiles(extensions: string[], filterName: string): Promise<string[]> {
  if (!desktop) return [];
  const result = await open({ multiple: true, filters: [{ name: filterName, extensions }] });
  return Array.isArray(result) ? result : result ? [result] : [];
}

export async function chooseFolder(): Promise<string | null> {
  return desktop ? open({ directory: true, multiple: false }) : null;
}

export async function chooseSave(name: string, extension: string): Promise<string | null> {
  return desktop ? save({ defaultPath: name, filters: [{ name: extension.toUpperCase(), extensions: [extension] }] }) : null;
}

export const storeStatus = (mode: Mode) => call<StoreStatus>('store_status', { mode });
export const installStore = (mode: Mode) => call<string>('install_store', { mode });
