import { useCallback, useEffect, useRef, useState, type FormEvent } from 'react';
import { BookOpen, Cable, ChevronRight, CircleHelp, LibraryBig, Monitor, PanelsTopLeft, Settings2, Wifi, Wrench, BookImage, FlaskConical } from 'lucide-react';
import { call, errorText, initialPreferences } from './api';
import { Home } from './Home';
import { Screen } from './Screen';
import { Library } from './Library';
import { Manga } from './Manga';
import { Settings } from './Settings';
import { Tools } from './Tools';
import { Modal, Notice } from './ui';
import type { Mode, Page, Preferences, Status } from './types';

const pages = [
  { id: 'home', title: 'Mi Kindle', icon: PanelsTopLeft },
  { id: 'screen', title: 'Pantalla en vivo', icon: Monitor },
  { id: 'library', title: 'Biblioteca', icon: LibraryBig },
  { id: 'manga', title: 'Manga y cómics', icon: BookImage },
  { id: 'settings', title: 'Ajustes', icon: Settings2 },
  { id: 'tools', title: 'Herramientas', icon: Wrench },
] as const;
const disconnected = { usb: false, ssh: false };

export function App() {
  const [preferences, setPreferences] = useState(initialPreferences);
  const [ready, setReady] = useState(false);
  const [status, setStatus] = useState<Status>(disconnected);
  const [page, setPage] = useState<Page>('home');
  const [scanning, setScanning] = useState(false);
  const [error, setError] = useState('');
  const [message, setMessage] = useState('');
  const [editing, setEditing] = useState(false);
  const [setup, setSetup] = useState(false);
  const busy = useRef(false);
  const mode = useRef<Mode>(preferences.mode);
  const started = useRef(false);
  const title = pages.find(item => item.id === page)!.title;

  useEffect(() => {
    call<Preferences>('get_preferences').then(prefs => { mode.current = prefs.mode; setPreferences(prefs); })
      .catch(cause => setError(errorText(cause))).finally(() => setReady(true));
  }, []);

  const update = useCallback(async (target: Mode, scan = false, address?: string) => {
    if (busy.current && !scan && target === mode.current) return false;
    if (!scan) busy.current = true;
    if (scan) { setScanning(true); setError(''); }
    try {
      const current = await call<Status>('device_status', { mode: target, scan, address });
      if (target === mode.current) setStatus(current);
      return current.ssh;
    } catch (cause) {
      if (scan && target === mode.current) {
        setError(errorText(cause));
        call<Status>('device_status', { mode: target, scan: false }).then(value => {
          if (target === mode.current) setStatus(value);
        }).catch(() => undefined);
      }
      return false;
    } finally { if (scan) setScanning(false); else busy.current = false; }
  }, []);
  const refreshStatus = useCallback(() => { void update(mode.current); }, [update]);

  useEffect(() => {
    if (!ready) return;
    setStatus(disconnected);
    if (!started.current && preferences.mode === 'device') {
      started.current = true;
      void update(preferences.mode, true);
    } else {
      busy.current = false;
      void update(preferences.mode);
    }
    const timer = window.setInterval(() => { void update(preferences.mode); }, 10000);
    return () => window.clearInterval(timer);
  }, [ready, preferences.mode, update]);

  async function change(next: Preferences) {
    try {
      await call('save_preferences', { preferences: next });
      mode.current = next.mode;
      setPreferences(next);
      setError('');
    } catch (cause) { setError(errorText(cause)); }
  }

  function navigate(next: Page) {
    setPage(next);
    setError('');
    setMessage('');
  }

  function saveName(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const name = String(new FormData(event.currentTarget).get('name') || '').trim();
    if (name) { void change({ ...preferences, name }); setEditing(false); }
  }

  return <div className="shell">
    <aside className="sidebar">
      <button className="brand" onClick={() => navigate('home')}><div className="brand-icon"><BookOpen size={22} strokeWidth={2}/></div><div>Kindle Manager<small>Gestor para KOReader</small></div></button>
      <nav aria-label="Secciones">
        {pages.map(({ id, title, icon: Icon }) => <button key={id} onClick={() => navigate(id)} className={page === id ? 'selected' : ''} aria-current={page === id ? 'page' : undefined} title={title}><Icon size={19}/><span>{title}</span></button>)}
      </nav>
      <div className="sidebar-bottom">
        <button className="help" onClick={() => setSetup(true)} title="Asistente de conexión"><CircleHelp size={18}/><span>Asistente de conexión</span></button>
        <div className="mode-box"><FlaskConical size={17}/><label htmlFor="mode">Modo</label><select id="mode" aria-label="Elegir modo" value={preferences.mode} onChange={event => void change({ ...preferences, mode: event.target.value as Mode })}><option value="device">Dispositivo</option><option value="simulator">Simulador</option></select></div>
      </div>
    </aside>
    <div className="workspace">
      <header className="topbar"><span><strong>{preferences.name}</strong>{status.model ? ' · ' + status.model : ''}</span>
        <button className="top-status" onClick={() => setSetup(true)}>{status.ssh ? <Wifi size={16}/> : <Cable size={16}/>}<span>{preferences.mode === 'simulator' ? 'Simulador activo' : status.ssh && status.usb ? 'USB y wifi conectados' : status.ssh ? 'Wifi conectado' : status.usb ? 'USB conectado' : 'Conectar Kindle'}</span><b className={status.usb || status.ssh ? 'on' : ''}/></button>
      </header>
      <main>
        {error && <Notice error>{error}</Notice>}
        {message && <Notice>{message}</Notice>}
        {page === 'home' ? <Home preferences={preferences} status={status} scanning={scanning} search={() => void update(preferences.mode, true)} change={next => void change(next)} edit={() => setEditing(true)} openLibrary={() => navigate('library')} openScreen={() => navigate('screen')} openManga={() => navigate('manga')} openSetup={() => setSetup(true)}/>
          : page === 'screen' ? <Screen mode={preferences.mode} connected={status.ssh} setup={() => setSetup(true)}/>
          : page === 'library' ? <Library mode={preferences.mode} connected={status.usb || status.ssh} setup={() => setSetup(true)}/>
          : page === 'manga' ? <Manga mode={preferences.mode} connected={status.usb || status.ssh}/>
          : page === 'settings' ? <Settings mode={preferences.mode} connected={status.usb || status.ssh} ssh={status.ssh} setup={() => setSetup(true)}/>
          : <Tools mode={preferences.mode} status={status} setup={() => setSetup(true)} changed={refreshStatus}/>}
      </main>
    </div>
    {editing && <Modal title="Cambiar nombre" close={() => setEditing(false)}><form className="flow" onSubmit={saveName}><label>Nombre del dispositivo<input name="name" required maxLength={50} defaultValue={preferences.name} autoFocus/></label><div className="actions"><button type="button" className="secondary" onClick={() => setEditing(false)}>Cancelar</button><button className="primary">Guardar nombre</button></div></form></Modal>}
    {setup && <Setup mode={preferences.mode} usb={status.usb} close={() => setSetup(false)} test={address => update(preferences.mode, true, address)} success={() => setMessage('Conexión SSH comprobada.')}/>}
  </div>;
}

function Setup({ mode, usb, close, test, success }: { mode: Mode; usb: boolean; close: () => void; test: (address?: string) => Promise<boolean>; success: () => void }) {
  const [address, setAddress] = useState('');
  const [feedback, setFeedback] = useState('');
  const [failed, setFailed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [relink, setRelink] = useState(false);

  async function perform(task: () => Promise<void>) {
    setBusy(true);
    setFeedback('');
    setFailed(false);
    try { await task(); }
    catch (cause) { setFeedback(errorText(cause)); setFailed(true); }
    finally { setBusy(false); }
  }

  return <Modal title="Asistente de conexión" close={close}><ol className="steps">
    <li><div><strong>Conecta el cable USB</strong><p>Sal de KOReader desde su menú y conecta el Kindle al PC con un cable de datos.</p>{usb && <span className="tag enabled"><i/>USB detectado</span>}</div></li>
    <li><div><strong>Instala la clave pública</strong><p>La app usa tu clave existente o crea una si es la primera vez.</p>
      <button className="secondary" disabled={busy} onClick={() => void perform(async () => { await call('setup_key', { mode, relink }); setFeedback('Clave pública instalada. Ya puedes abrir KOReader.'); })}>Instalar clave por USB</button>
      {mode === 'device' && <label className="check"><input type="checkbox" checked={relink} onChange={event => setRelink(event.target.checked)}/>Volver a vincular si cambió la identidad SSH del Kindle</label>}
    </div></li>
    <li><div><strong>Activa SSH en KOReader</strong><p>Desconecta el cable. En KOReader, abre Ajustes → Red → SSH server y actívalo.</p><details><summary>Introducir IP si falla la búsqueda automática</summary><input aria-label="IP del Kindle" value={address} onChange={event => setAddress(event.target.value)} placeholder="192.168.1.42"/></details></div></li>
  </ol>
  {feedback && <Notice error={failed}>{feedback}</Notice>}
  <div className="actions"><button className="secondary" onClick={close}>Cerrar</button><button className="primary" disabled={busy} onClick={() => void perform(async () => {
    if (!await test(address.trim() || undefined)) throw new Error('No se pudo conectar por SSH. Comprueba que el servidor esté activo y que ambos equipos usen la misma red.');
    success(); close();
  })}>{busy ? 'Comprobando…' : 'Probar conexión'}</button></div></Modal>;
}
