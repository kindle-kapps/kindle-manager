import { useCallback, useEffect, useState } from 'react';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { BookOpen, ChevronRight, FileText, Folder, FolderInput, FolderPlus, LockKeyhole, PencilLine, Search, Trash2, UploadCloud } from 'lucide-react';
import { call, chooseFiles, chooseFolder, desktop, errorText, formatSize } from './api';
import { Jobs } from './Jobs';
import { BookCover, LibraryShelves, bookFormat, bookTitle, sortLibrary } from './LibraryShelves';
import type { Entry, Mode } from './types';
import { Busy, Modal, Notice } from './ui';

const formats = ['epub', 'pdf', 'mobi', 'azw3', 'fb2', 'txt', 'cbz', 'cbr', 'jpg', 'jpeg', 'png', 'gif', 'webp'];
type Action = { type: 'folder' } | { type: 'move' | 'details'; item: Entry } | { type: 'remove'; paths: string[]; label: string };
const folderName = (path: string) => path.split('/').pop() || 'Biblioteca';

export function Library({ mode, connected, setup }: { mode: Mode; connected: boolean; setup: () => void }) {
  const [folder, setFolder] = useState('documents');
  const [entries, setEntries] = useState<Entry[]>([]);
  const [query, setQuery] = useState('');
  const [sort, setSort] = useState<'name' | 'size' | 'format'>('name');
  const [loading, setLoading] = useState(false);
  const [cleanup, setCleanup] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [action, setAction] = useState<Action>();
  const [error, setError] = useState('');
  const [message, setMessage] = useState('');
  const [modalError, setModalError] = useState('');
  const [busy, setBusy] = useState(false);
  const [refresh, setRefresh] = useState(0);
  const [taskRefresh, setTaskRefresh] = useState(0);
  const [destination, setDestination] = useState('documents');
  const [choices, setChoices] = useState<Entry[]>([]);
  const [backup, setBackup] = useState<string>();

  const changed = useCallback(() => setRefresh(previous => previous + 1), []);

  useEffect(() => { setFolder('documents'); setCleanup(false); setError(''); setAction(undefined); setQuery(''); }, [mode]);
  useEffect(() => {
    if (!connected) { setEntries([]); return; }
    let active = true;
    setLoading(true); setError('');
    call<Entry[]>('list_library', { mode, folder, cleanup }).then(items => { if (active) setEntries(items); })
      .catch(cause => { if (active) { setEntries([]); setError(errorText(cause)); } })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [mode, folder, connected, cleanup, refresh]);

  const upload = useCallback(async (paths: string[]) => {
    if (!paths.length) return;
    try { await call('upload_files', { mode, folder, paths }); setTaskRefresh(value => value + 1); }
    catch (cause) { setError(errorText(cause)); }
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
    setAction(next); setModalError(''); setBackup(undefined);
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
    setBusy(true); setModalError('');
    try {
      if (action.type === 'folder') await call('library_folder', { mode, folder, name });
      if (action.type === 'move') await call('move_item', { mode, path: action.item.path, folder: destination, newName: name });
      if (action.type === 'remove') {
        await call('remove_items', { mode, paths: action.paths, backup, confirmed: true });
        setTaskRefresh(value => value + 1);
        setMessage('Borrado añadido a la cola. Puedes cancelarlo desde la lista de trabajos.');
      }
      setAction(undefined);
      changed();
    } catch (cause) { setModalError(errorText(cause)); }
    finally { setBusy(false); }
  }

  const search = query.trim().toLowerCase();
  const items = sortLibrary(entries.filter(entry => (cleanup || !entry.junk) && entry.name.toLowerCase().includes(search)), sort);
  const segments = folder.split('/');
  return <>
    <div className="page-title"><div><h1>Biblioteca</h1><p>Explora tus libros y secciones en el Kindle.</p></div>
      <div className="inline"><button className="secondary" disabled={!connected || cleanup} onClick={() => openAction({ type: 'folder' })}><FolderPlus size={17}/>Nueva carpeta</button><button className="primary" disabled={!connected || cleanup} onClick={() => void chooseFiles(formats).then(upload).catch(cause => setError(errorText(cause)))}><UploadCloud size={18}/>Añadir archivos</button></div>
    </div>
    {error && <Notice error>{error}</Notice>}
    {message && <Notice>{message}</Notice>}
    {!connected ? <section className="card empty-state"><BookOpen size={32}/><h2>Conecta tu Kindle</h2><p>La biblioteca estará disponible por USB o wifi.</p><button className="secondary" onClick={setup}>Asistente de conexión</button></section>
      : <section className="card library-card">
        <div className="library-toolbar">
          <nav className="breadcrumbs" aria-label="Ubicación en la biblioteca">{cleanup ? <strong>Limpieza</strong> : segments.map((segment, i) => <span className="inline" key={i}>{i > 0 && <ChevronRight size={14}/>}<button aria-current={i === segments.length - 1 ? 'page' : undefined} onClick={() => openFolder(segments.slice(0, i + 1).join('/'))}>{i === 0 ? 'Biblioteca' : segment}</button></span>)}</nav>
          <div className="inline library-controls"><label className="search"><Search size={16}/><input aria-label={cleanup ? 'Buscar archivos de limpieza' : 'Buscar en esta sección'} value={query} onChange={event => setQuery(event.target.value)} placeholder={cleanup ? 'Buscar archivos…' : 'Buscar en esta sección…'}/></label>
            <select aria-label="Ordenar por" value={sort} onChange={event => setSort(event.target.value as typeof sort)}><option value="name">Nombre</option><option value="size">Tamaño</option><option value="format">Formato</option></select>
            <button className="secondary" onClick={() => { setCleanup(!cleanup); setQuery(''); }}>{cleanup ? 'Volver' : 'Limpieza'}</button>
          </div>
        </div>
        {cleanup && items.length > 0 && <div className="cleanup-bar"><span>{items.length} archivos auxiliares o informes de error</span><button className="danger" onClick={() => openAction({ type: 'remove', paths: items.map(item => item.path), label: items.length + ' archivos de limpieza' })}><Trash2 size={16}/>Revisar borrado</button></div>}
        {loading ? <div className="empty-state"><Busy label="Leyendo biblioteca…"/></div>
          : items.length && !cleanup ? <LibraryShelves items={items} mode={mode} sort={sort} refresh={refresh} atRoot={folder === 'documents'} searching={!!search} onOpen={openItem} onManage={item => openAction({ type: 'details', item })}/>
          : items.length ? <div className="file-table"><div className="file-row file-head"><span>Nombre</span><span>Formato</span><span>Tamaño</span><span>Acciones</span></div>
            {items.map(item => <div className="file-row" key={item.path}>
              <div className="file-label"><div className="row-cover"><FileText size={16}/></div><div>
                <strong>{item.name}</strong>
                {item.protected && <small>Archivo protegido de Amazon</small>}
                <small>{item.path}</small>
              </div></div>
              <span>{item.format || '—'}</span><span>{item.directory ? '—' : formatSize(item.size)}</span>
              <div className="inline">{!item.protected && <>
                <button className="icon-btn bare" aria-label={'Borrar ' + item.name} title="Borrar" onClick={() => openAction({ type: 'remove', paths: [item.path], label: item.name })}><Trash2 size={16}/></button>
              </>}</div>
            </div>)}
          </div> : <div className="empty-state"><Folder size={32}/><h2>{cleanup ? 'Sin archivos para limpiar' : query ? 'Sin coincidencias' : 'Carpeta vacía'}</h2></div>}
        {!cleanup && <div className={'drop-zone' + (dragging ? ' dragging' : '')}><UploadCloud size={20}/><span>Arrastra libros o carpetas de imágenes aquí</span><button className="secondary" onClick={() => void chooseFolder().then(path => upload(path ? [path] : [])).catch(cause => setError(errorText(cause)))}><FolderInput size={16}/>Añadir carpeta</button></div>}
      </section>}
    <Jobs mode={mode} refresh={taskRefresh} finished={changed}/>
    {action?.type === 'details' && <Modal title={bookTitle(action.item)} close={() => setAction(undefined)}>
      <div className="shelf-detail">
        <BookCover item={action.item} mode={mode}/>
        <div>
          <strong>{action.item.directory ? 'Sección' : bookFormat(action.item) + ' · ' + formatSize(action.item.size)}</strong>
          {!action.item.directory && <p>{action.item.name}</p>}
          {action.item.protected && <p className="inline"><LockKeyhole size={15}/> Archivo protegido de Amazon</p>}
        </div>
      </div>
      <div className="actions">
        <button className="secondary" onClick={() => setAction(undefined)}>Cerrar</button>
        {!action.item.protected && <>
          <button className="secondary" onClick={() => openAction({ type: 'move', item: action.item })}><PencilLine size={16}/>Renombrar o mover</button>
          <button className="danger" onClick={() => openAction({ type: 'remove', paths: [action.item.path], label: action.item.name })}><Trash2 size={16}/>Borrar</button>
        </>}
      </div>
    </Modal>}
    {action && action.type !== 'details' && <Modal title={action.type === 'remove' ? 'Confirmar borrado' : action.type === 'move' ? 'Renombrar o mover' : 'Nueva carpeta'} close={() => { if (!busy) setAction(undefined); }}>
      <form className="flow" onSubmit={submit}>
        {action.type !== 'remove' && <label>Nombre<input name="name" required maxLength={200} defaultValue={action.type === 'move' ? action.item.name : ''} autoFocus/></label>}
        {action.type === 'move' && <div className="flow"><strong>Carpeta de destino</strong><div className="inline"><span>{destination === 'documents' ? 'Biblioteca' : folderName(destination)}</span>
          {destination !== 'documents' && <button className="secondary" type="button" onClick={() => setDestination(destination.split('/').slice(0, -1).join('/'))}>Subir nivel</button>}</div>
          <div className="folder-choices">{choices.map(item => <button className="secondary" type="button" key={item.path} onClick={() => setDestination(item.path)}><Folder size={15}/>{item.name}</button>)}</div></div>}
        {action.type === 'remove' && <><p>Se eliminará del Kindle «{action.label}». Las carpetas incluyen todo su contenido. Si cancelas el trabajo, se conservarán los elementos pendientes de borrar.</p>
          <button type="button" className="secondary" disabled={busy} onClick={() => void chooseFolder().then(path => { if (path) setBackup(path); }).catch(cause => setModalError(errorText(cause)))}>{backup ? 'Cambiar carpeta de copia' : 'Hacer una copia en el PC primero'}</button>
          {backup && <small>Copia de seguridad seleccionada. Puedes elegir otra carpeta antes de borrar.</small>}</>}
        {modalError && <Notice error>{modalError}</Notice>}
        <div className="actions"><button type="button" className="secondary" disabled={busy} onClick={() => setAction(undefined)}>Cancelar</button><button disabled={busy} className={action.type === 'remove' ? 'danger' : 'primary'}>{busy ? 'En curso…' : action.type === 'remove' ? 'Borrar del Kindle' : 'Guardar'}</button></div>
      </form>
    </Modal>}
  </>;
}
