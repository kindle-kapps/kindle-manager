import { useT } from './i18n';
import { useEffect, useRef, useState, type CSSProperties } from 'react';
import { ArrowRight, BookOpen, FolderOpen, LockKeyhole, MoreHorizontal } from 'lucide-react';
import { call } from './api';
import type { Entry, Mode } from './types';
import { Busy } from './ui';

export function bookTitle(item: Entry): string {
  const dot = item.name.lastIndexOf('.');
  return !item.directory && dot > 0 ? item.name.slice(0, dot) : item.name;
}

export function bookFormat(item: Entry, t: ReturnType<typeof useT>): string {
  return item.directory ? t('directory') : item.format || t('file');
}

type Sort = 'name' | 'size' | 'format';
const coverCache = new Map<string, Promise<string | null>>();

export function sortLibrary(entries: Entry[], sort: Sort, locale: string): Entry[] {
  const collator = new Intl.Collator(locale, { numeric: true, sensitivity: 'base' });
  return [...entries].sort((a, b) => {
    if (a.directory !== b.directory) return a.directory ? -1 : 1;
    if (sort === 'size' && a.size !== b.size) return b.size - a.size;
    if (sort === 'format' && a.format !== b.format) return collator.compare(a.format, b.format);
    return collator.compare(a.name, b.name);
  });
}

function requestCover(mode: Mode, item: Entry) {
  const key = JSON.stringify([mode, item.path, item.size]);
  const cached = coverCache.get(key);
  if (cached) return cached;
  const request = call<string | null>('book_cover', { mode, path: item.path }).catch(() => {
    if (coverCache.get(key) === request) coverCache.delete(key);
    return null;
  });
  if (coverCache.size >= 96) {
    const oldest = coverCache.keys().next().value;
    if (oldest) coverCache.delete(oldest);
  }
  coverCache.set(key, request);
  return request;
}

const coverColors = [
  ['#35564a', '#b9db9b'], ['#754d3b', '#f4d3a7'], ['#36556d', '#c4e0ea'],
  ['#694c66', '#e9c9e0'], ['#5b603d', '#e1e4ac'], ['#645246', '#efc99c'],
];

export function BookCover({ item, mode }: { item: Entry; mode: Mode }) {
  const t = useT();
  const [source, setSource] = useState<string>();
  const target = useRef<HTMLDivElement>(null);
  useEffect(() => {
    setSource(undefined);
    if (item.directory || item.protected || !target.current) return;
    let active = true;
    const observer = new IntersectionObserver(([entry]) => {
      if (!entry?.isIntersecting) return;
      observer.disconnect();
      void requestCover(mode, item).then(cover => { if (active && cover) setSource(cover); });
    });
    observer.observe(target.current);
    return () => { active = false; observer.disconnect(); };
  }, [item, mode]);

  const colorIndex = [...item.name].reduce((value, char) => (value * 31 + (char.codePointAt(0) ?? 0)) >>> 0, 0) % coverColors.length;
  const [coverColor, ink] = coverColors[colorIndex];
  return <div ref={target} className={'shelf-cover' + (source ? ' has-art' : '')} style={{ '--book-color': coverColor, '--book-ink': ink } as CSSProperties} aria-hidden="true">
    {source ? <img src={source} alt="" draggable={false} onError={() => setSource(undefined)}/> : <>
      <div className="shelf-jacket-symbol">{item.directory ? <FolderOpen size={23}/> : item.protected ? <LockKeyhole size={21}/> : <BookOpen size={22}/>}</div>
      <span className="shelf-jacket-title">{bookTitle(item)}</span>
      <span className="shelf-jacket-format">{bookFormat(item, t)}</span>
    </>}
  </div>;
}

function BookTile({ item, mode, onOpen }: { item: Entry; mode: Mode; onOpen: (item: Entry) => void }) {
  const t = useT();
  return <li className="shelf-slot">
    <button className="shelf-book" onClick={() => onOpen(item)} aria-label={t(item.directory ? 'openNamedSection' : 'viewBookDetails', { name: bookTitle(item) })} title={item.name}>
      <BookCover item={item} mode={mode}/>
      <div className="shelf-book-label">
        <strong>{bookTitle(item)}</strong>
        <small>{item.directory ? t('subsection') : item.protected ? t('protectedFormat', { format: bookFormat(item, t) }) : bookFormat(item, t) + ' · ' + t.size(item.size)}</small>
      </div>
    </button>
  </li>;
}

interface ShelfProps {
  items: Entry[];
  mode: Mode;
  onOpen: (item: Entry) => void;
}

function ShelfBooks({ items, mode, onOpen }: ShelfProps) {
  return <ul className="shelf-books">{items.map(item => <BookTile key={item.path} item={item} mode={mode} onOpen={onOpen}/>)}</ul>;
}

function FolderShelf({ folder, mode, sort, refresh, searching, onOpen, onManage }: {
  folder: Entry; mode: Mode; sort: Sort; refresh: number; searching: boolean;
  onOpen: (item: Entry) => void; onManage: (item: Entry) => void;
}) {
  const t = useT();
  const target = useRef<HTMLElement>(null);
  const [entries, setEntries] = useState<Entry[]>();
  const [unavailable, setUnavailable] = useState(false);
  const [visible, setVisible] = useState(false);

  useEffect(() => {
    if (!target.current || visible) return;
    const observer = new IntersectionObserver(([entry]) => {
      if (entry?.isIntersecting) { setVisible(true); observer.disconnect(); }
    }, { rootMargin: '180px' });
    observer.observe(target.current);
    return () => observer.disconnect();
  }, [visible]);

  useEffect(() => {
    if (!visible || searching || folder.protected) return;
    let active = true;
    void call<Entry[]>('list_library', { mode, folder: folder.path, cleanup: false }).then(items => {
      if (active) { setEntries(items.filter(item => !item.junk)); setUnavailable(false); }
    }).catch(() => { if (active) { setEntries(undefined); setUnavailable(true); } });
    return () => { active = false; };
  }, [mode, folder.path, folder.protected, refresh, visible, searching]);

  const preview = entries && sortLibrary(entries, sort, t.locale).sort((a, b) => Number(a.directory) - Number(b.directory)).slice(0, 4);
  return <section ref={target} className="shelf-section" aria-label={folder.name}>
    <div className="shelf-heading">
      <h2><FolderOpen size={19}/>{folder.name}</h2>
      {folder.protected ? <small><LockKeyhole size={14}/>{t('protectedFolder')}</small> : <div className="shelf-actions">
        <button className="icon-btn bare" onClick={() => onManage(folder)} title={t('manageSection')} aria-label={t('manageNamedSection', { name: folder.name })}><MoreHorizontal size={19}/></button>
        <button className="secondary shelf-open" onClick={() => onOpen(folder)} aria-label={t('openNamedSection', { name: folder.name })}>{t('openSection')} <ArrowRight size={15}/></button>
      </div>}
    </div>
    {!searching && !folder.protected && (preview?.length
      ? <ShelfBooks items={preview} mode={mode} onOpen={onOpen}/>
      : <div className="shelf-section-empty">{unavailable ? t('openToBrowse') : entries ? t('emptySection') : <Busy label={t('loadingSection')}/>}</div>)}
  </section>;
}

export function LibraryShelves({ items, mode, sort, refresh, atRoot, searching, onOpen, onManage }: ShelfProps & {
  sort: Sort; refresh: number; atRoot: boolean; searching: boolean; onManage: (item: Entry) => void;
}) {
  const t = useT();
  const books = items.filter(item => !item.directory);
  const folders = items.filter(item => item.directory);
  return <div className="library-shelves">
    {books.length > 0 && <section className="shelf-section" aria-label={t('booksInFolder')}>
      <div className="shelf-heading"><h2><BookOpen size={19}/>{searching ? t('booksFound') : atRoot && folders.length ? t('booksWithoutFolder') : t('books')}</h2></div>
      <ShelfBooks items={books} mode={mode} onOpen={onOpen}/>
    </section>}
    {folders.map(folder => <FolderShelf key={folder.path} folder={folder} mode={mode} sort={sort} refresh={refresh} searching={searching} onOpen={onOpen} onManage={onManage}/>)}
  </div>;
}
