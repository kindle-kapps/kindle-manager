import { useT, toFailure, type Failure, type Key } from './i18n';
import { useCallback, useEffect, useState } from 'react';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { BookOpen, ChevronRight, FileText, Folder, FolderInput, FolderPlus, LockKeyhole, PencilLine, Search, Trash2, UploadCloud } from 'lucide-react';
import { call, chooseFiles, chooseFolder, desktop } from './api';
import { Jobs } from './Jobs';
import { BookCover, LibraryShelves, bookFormat, bookTitle, sortLibrary } from './LibraryShelves';
import type { Entry, Mode } from './types';
import { Busy, Modal, Notice } from './ui';

const formats = ['epub', 'pdf', 'mobi', 'azw3', 'fb2', 'txt', 'cbz', 'cbr', 'jpg', 'jpeg', 'png', 'gif', 'webp'];
type Action = { type: 'folder' } | { type: 'move' | 'details'; item: Entry } | { type: 'remove'; paths: string[]; label: string | number };

export function Library({ mode, connected, setup }: { mode: Mode; connected: boolean; setup: () => void }) {
  const t = useT();
  const [folder, setFolder] = useState('documents');
  const [entries, setEntries] = useState<Entry[]>([]);
  const [query, setQuery] = useState('');
  const [sort, setSort] = useState<'name' | 'size' | 'format'>('name');
  const [loading, setLoading] = useState(false);
  const [cleanup, setCleanup] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [action, setAction] = useState<Action>();
  const [error, setError] = useState<Failure>();
  const [message, setMessage] = useState<Key>();
  const [modalError, setModalError] = useState<Failure>();
  const [busy, setBusy] = useState(false);
  const [refresh, setRefresh] = useState(0);
  const [taskRefresh, setTaskRefresh] = useState(0);
  const [destination, setDestination] = useState('documents');
  const [choices, setChoices] = useState<Entry[]>([]);
  const [backup, setBackup] = useState<string>();

  const changed = useCallback(() => setRefresh(previous => previous + 1), []);

  useEffect(() => { setFolder('documents'); setCleanup(false); setError(undefined); setAction(undefined); setQuery(''); }, [mode]);
  useEffect(() => {
    if (!connected) { setEntries([]); return; }
    let active = true;
    setLoading(true); setError(undefined);
    call<Entry[]>('list_library', { mode, folder, cleanup }).then(items => { if (active) setEntries(items); })
      .catch(cause => { if (active) { setEntries([]); setError(toFailure(cause)); } })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [mode, folder, connected, cleanup, refresh]);

  const upload = useCallback(async (paths: string[]) => {
    if (!paths.length) return;
    try { await call('upload_files', { mode, folder, paths }); setTaskRefresh(value => value + 1); }
    catch (cause) { setError(toFailure(cause)); }
  }, [mode, folder]);

  useEffect(() => {
    if (!desktop || !connected || cleanup) return;
    const stop = getCurrentWebview().onDragDropEvent(event => {
      setDragging(event.payload.type === 'enter' || event.payload.type === 'over');
      if (event.payload.type === 'drop') void upload(event.payload.paths);
    });
    return () => { void stop.then(unlisten => unlisten()); };
  }, [connected, cleanup, upload]);

  useEffect(() => {
    if (action?.type !== 'move') return;
    let active = true;
    call<Entry[]>('list_library', { mode, folder: destination, cleanup: false })
      .then(items => { if (active) setChoices(items.filter(item => item.directory && item.path !== action.item.path && !item.protected)); })
      .catch(() => { if (active) setChoices([]); });
    return () => { active = false; };
  }, [mode, destination, action]);

  function openAction(next: Action) {
    setAction(next); setModalError(undefined); setBackup(undefined);
    setDestination(next.type === 'move' ? next.item.path.split('/').slice(0, -1).join('/') : 'documents');
  }

  function openFolder(path: string) {
    if (path === folder) return;
    setEntries([]);
    setLoading(true);
    setFolder(path);
    setQuery('');
  }

  function openItem(item: Entry) {
    if (item.directory && !item.protected) openFolder(item.path);
    else openAction({ type: 'details', item });
  }

  async function submit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!action || action.type === 'details') return;
    const name = String(new FormData(event.currentTarget).get('name') ?? '').trim();
    setBusy(true); setModalError(undefined);
    try {
      if (action.type === 'folder') await call('library_folder', { mode, folder, name });
      if (action.type === 'move') await call('move_item', { mode, path: action.item.path, folder: destination, newName: name });
      if (action.type === 'remove') {
        await call('remove_items', { mode, paths: action.paths, backup, backupPrefix: t('deletedItemsBackupPrefix'), confirmed: true });
        setTaskRefresh(value => value + 1);
        setMessage('deletionQueued');
      }
      setAction(undefined);
      changed();
    } catch (cause) { setModalError(toFailure(cause)); }
    finally { setBusy(false); }
  }

  const search = query.trim().toLowerCase();
  const items = sortLibrary(entries.filter(entry => (cleanup || !entry.junk) && entry.name.toLowerCase().includes(search)), sort, t.locale);
  const segments = folder.split('/');
  return <>
    <div className="page-title"><div><h1>{t('library')}</h1><p>{t('libraryDescription')}</p></div>
      <div className="inline"><button className="secondary" disabled={!connected || cleanup} onClick={() => openAction({ type: 'folder' })}><FolderPlus size={17}/>{t('newFolder')}</button><button className="primary" disabled={!connected || cleanup} onClick={() => void chooseFiles(formats, t('compatibleFiles')).then(upload).catch(cause => setError(toFailure(cause)))}><UploadCloud size={18}/>{t('addFiles')}</button></div>
    </div>
    {error && <Notice error>{t.error(error)}</Notice>}
    {message && <Notice>{t(message)}</Notice>}
    {!connected ? <section className="card empty-state"><BookOpen size={32}/><h2>{t('connectYourKindle')}</h2><p>{t('libraryConnectionHint')}</p><button className="secondary" onClick={setup}>{t('connectionSetup')}</button></section>
      : <section className="card library-card">
        <div className="library-toolbar">
          <nav className="breadcrumbs" aria-label={t('libraryLocation')}>{cleanup ? <strong>{t('cleanup')}</strong> : segments.map((segment, i) => <span className="inline" key={i}>{i > 0 && <ChevronRight size={14}/>}<button aria-current={i === segments.length - 1 ? 'page' : undefined} onClick={() => openFolder(segments.slice(0, i + 1).join('/'))}>{i === 0 ? t('library') : segment}</button></span>)}</nav>
          <div className="inline library-controls"><label className="search"><Search size={16}/><input aria-label={cleanup ? t('searchCleanup') : t('searchSection')} value={query} onChange={event => setQuery(event.target.value)} placeholder={cleanup ? t('searchFilesPlaceholder') : t('searchSectionPlaceholder')}/></label>
            <select aria-label={t('sortBy')} value={sort} onChange={event => setSort(event.target.value as typeof sort)}><option value="name">{t('name')}</option><option value="size">{t('size')}</option><option value="format">{t('format')}</option></select>
            <button className="secondary" onClick={() => { setCleanup(!cleanup); setQuery(''); }}>{cleanup ? t('back') : t('cleanup')}</button>
          </div>
        </div>
        {cleanup && items.length > 0 && <div className="cleanup-bar"><span>{t.plural('cleanupCount', items.length)}</span><button className="danger" onClick={() => openAction({ type: 'remove', paths: items.map(item => item.path), label: items.length })}><Trash2 size={16}/>{t('reviewDeletion')}</button></div>}
        {loading ? <div className="empty-state"><Busy label={t('readingLibrary')}/></div>
          : items.length && !cleanup ? <LibraryShelves items={items} mode={mode} sort={sort} refresh={refresh} atRoot={folder === 'documents'} searching={!!search} onOpen={openItem} onManage={item => openAction({ type: 'details', item })}/>
          : items.length ? <div className="file-table"><div className="file-row file-head"><span>{t('name')}</span><span>{t('format')}</span><span>{t('size')}</span><span>{t('actions')}</span></div>
            {items.map(item => <div className="file-row" key={item.path}>
              <div className="file-label"><div className="row-cover"><FileText size={16}/></div><div>
                <strong>{item.name}</strong>
                {item.protected && <small>{t('protectedAmazonFile')}</small>}
                <small>{item.path}</small>
              </div></div>
              <span>{item.directory ? t('directory') : item.format || '—'}</span><span>{item.directory ? '—' : t.size(item.size)}</span>
              <div className="inline">{!item.protected && <>
                <button className="icon-btn bare" aria-label={t('deleteItem', { name: item.name })} title={t('delete')} onClick={() => openAction({ type: 'remove', paths: [item.path], label: item.name })}><Trash2 size={16}/></button>
              </>}</div>
            </div>)}
          </div> : <div className="empty-state"><Folder size={32}/><h2>{cleanup ? t('nothingToClean') : query ? t('noMatches') : t('emptyFolder')}</h2></div>}
        {!cleanup && <div className={'drop-zone' + (dragging ? ' dragging' : '')}><UploadCloud size={20}/><span>{t('dropFiles')}</span><button className="secondary" onClick={() => void chooseFolder().then(path => upload(path ? [path] : [])).catch(cause => setError(toFailure(cause)))}><FolderInput size={16}/>{t('addFolder')}</button></div>}
      </section>}
    <Jobs mode={mode} refresh={taskRefresh} finished={changed}/>
    {action?.type === 'details' && <Modal title={bookTitle(action.item)} close={() => setAction(undefined)}>
      <div className="shelf-detail">
        <BookCover item={action.item} mode={mode}/>
        <div>
          <strong>{action.item.directory ? t('section') : bookFormat(action.item, t) + ' · ' + t.size(action.item.size)}</strong>
          {!action.item.directory && <p>{action.item.name}</p>}
          {action.item.protected && <p className="inline"><LockKeyhole size={15}/> {t('protectedAmazonFile')}</p>}
        </div>
      </div>
      <div className="actions">
        <button className="secondary" onClick={() => setAction(undefined)}>{t('close')}</button>
        {!action.item.protected && <>
          <button className="secondary" onClick={() => openAction({ type: 'move', item: action.item })}><PencilLine size={16}/>{t('renameOrMove')}</button>
          <button className="danger" onClick={() => openAction({ type: 'remove', paths: [action.item.path], label: action.item.name })}><Trash2 size={16}/>{t('delete')}</button>
        </>}
      </div>
    </Modal>}
    {action && action.type !== 'details' && <Modal title={action.type === 'remove' ? t('confirmDeletion') : action.type === 'move' ? t('renameOrMove') : t('newFolder')} close={() => { if (!busy) setAction(undefined); }}>
      <form className="flow" onSubmit={submit}>
        {action.type !== 'remove' && <label>{t('name')}<input name="name" required maxLength={200} defaultValue={action.type === 'move' ? action.item.name : ''} autoFocus/></label>}
        {action.type === 'move' && <div className="flow"><strong>{t('destinationFolder')}</strong><div className="inline"><span>{destination === 'documents' ? t('library') : destination.split('/').pop() || t('library')}</span>
          {destination !== 'documents' && <button className="secondary" type="button" onClick={() => setDestination(destination.split('/').slice(0, -1).join('/'))}>{t('upOneLevel')}</button>}</div>
          <div className="folder-choices">{choices.map(item => <button className="secondary" type="button" key={item.path} onClick={() => setDestination(item.path)}><Folder size={15}/>{item.name}</button>)}</div></div>}
        {action.type === 'remove' && <><p>{t('deleteWarning', { name: typeof action.label === 'number' ? t.plural('cleanupFiles', action.label) : action.label })}</p>
          <button type="button" className="secondary" disabled={busy} onClick={() => void chooseFolder().then(path => { if (path) setBackup(path); }).catch(cause => setModalError(toFailure(cause)))}>{backup ? t('changeBackupFolder') : t('backupFirst')}</button>
          {backup && <small>{t('backupFolderSelected')}</small>}</>}
        {modalError && <Notice error>{t.error(modalError)}</Notice>}
        <div className="actions"><button type="button" className="secondary" disabled={busy} onClick={() => setAction(undefined)}>{t('cancel')}</button><button disabled={busy} className={action.type === 'remove' ? 'danger' : 'primary'}>{busy ? t('inProgress') : action.type === 'remove' ? t('deleteFromKindle') : t('save')}</button></div>
      </form>
    </Modal>}
  </>;
}
