import { createContext, useContext, useEffect, type ReactNode } from 'react';
import { en } from './en';
import { es } from './es';
import type { Language } from '../types';

export type Key = keyof typeof en;
type Params = Record<string, string | number>;
type PluralKey<K = Key> = K extends `${infer Base}_one` ? Base : never;
export type Message = Key | { plural: PluralKey; count: number };

export interface Failure {
  code: string;
  params?: Params;
  cause?: Failure;
}

export function toFailure(error: unknown): Failure {
  if (typeof error === 'object' && error !== null && 'code' in error && typeof error.code === 'string') {
    return error as Failure;
  }
  return { code: 'unexpected_error', params: { detail: error instanceof Error ? error.message : String(error) } };
}

function createT(language: Language) {
  const values = language === 'es' ? es : en;
  const locale = language === 'es' ? 'es-ES' : 'en-US';
  const numerals = new Intl.NumberFormat(locale);
  const number = (value: number, options?: Intl.NumberFormatOptions) =>
    options ? new Intl.NumberFormat(locale, options).format(value) : numerals.format(value);

  function t(key: Key, params: Params = {}) {
    return values[key].replace(/\{(\w+)\}/g, (placeholder, name: string) => {
      const value = params[name];
      return typeof value === 'number' ? number(value) : value ?? placeholder;
    });
  }

  const plurals = new Intl.PluralRules(locale);
  function plural(key: PluralKey, count: number) {
    return t(`${key}_${plurals.select(count) === 'one' ? 'one' : 'other'}`, { count });
  }

  function error(failure: Failure): string {
    const key = `error_${failure.code}`;
    if (!Object.hasOwn(values, key)) return t('error_unknown_failure', { code: failure.code });
    const params = failure.cause ? { ...failure.params, detail: error(failure.cause) } : failure.params;
    return t(key as Key, params);
  }

  function size(bytes?: number | null): string {
    if (bytes == null) return '—';
    const units = ['B', 'KB', 'MB', 'GB', 'TB'];
    let unit = 0;
    while (bytes >= 1024 && unit < units.length - 1) { bytes /= 1024; unit++; }
    return `${number(bytes, { maximumFractionDigits: unit > 1 ? 1 : 0 })} ${units[unit]}`;
  }

  function duration(seconds: number) {
    const minutes = Math.floor(seconds / 60);
    if (minutes >= 1440) return t('daysHours', { days: Math.floor(minutes / 1440), hours: Math.floor(minutes / 60) % 24 });
    if (minutes >= 60) return t('hoursMinutes', { hours: Math.floor(minutes / 60), minutes: minutes % 60 });
    return t('minutes', { minutes });
  }

  return Object.assign(t, {
    locale, number, size, duration, plural, error,
    model: (value: string) => value.startsWith('kindle_') && Object.hasOwn(values, value) ? t(value as Key) : value,
    percentage: (value: number) => number(value / 100, { style: 'percent' }),
    date: (value: Date, options: Intl.DateTimeFormatOptions) => new Intl.DateTimeFormat(locale, options).format(value),
    text: (message: Message) => typeof message === 'string' ? t(message) : plural(message.plural, message.count),
  });
}

const translators = { en: createT('en'), es: createT('es') };
const Translation = createContext(translators.en);

export function LanguageProvider({ language, children }: { language: Language; children: ReactNode }) {
  useEffect(() => { document.documentElement.lang = language; }, [language]);
  return <Translation.Provider value={translators[language]}>{children}</Translation.Provider>;
}

export function useT() {
  return useContext(Translation);
}
