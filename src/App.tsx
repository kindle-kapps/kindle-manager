import { LanguageProvider, useT, toFailure, type Failure, type Key } from './i18n';
import { useCallback, useEffect, useRef, useState, type FormEvent } from 'react';
import { BookOpen, Cable, CircleHelp, Languages, LibraryBig, Monitor, PanelsTopLeft, Settings2, Wifi, Wrench, BookImage, FlaskConical } from 'lucide-react';
import { call, initialPreferences } from './api';
import { Home } from './Home';
import { Screen } from './Screen';
import { Library } from './Library';
import { Manga } from './Manga';
import { Settings } from './Settings';
import { Tools } from './Tools';
import { KApps } from './KApps';
import { LayoutGrid } from 'lucide-react';
import { Modal, Notice } from './ui';
import type { Language, Mode, Page, Preferences, Status } from './types';

const pages = [
  { id: 'home', title: 'home', icon: PanelsTopLeft },
  { id: 'screen', title: 'liveScreen', icon: Monitor },
  { id: 'apps', title: 'kmApps', icon: LayoutGrid },
  { id: 'library', title: 'library', icon: LibraryBig },
  { id: 'manga', title: 'manga', icon: BookImage },
  { id: 'settings', title: 'koreaderSettings', icon: Settings2 },
  { id: 'tools', title: 'tools', icon: Wrench },
] as const;
const disconnected = { usb: false, ssh: false };

export function App() {
  const [preferences, setPreferences] = useState(initialPreferences);
  const [ready, setReady] = useState(false);
  const [error, setError] = useState<Failure>();
  const desired = useRef(preferences);
  const saved = useRef(preferences);
  const saving = useRef(Promise.resolve());

  useEffect(() => {
    call<Preferences | null>('get_preferences').then(prefs => {
      if (!prefs) return;
      desired.current = saved.current = prefs;
      setPreferences(prefs);
    }).catch(cause => setError(toFailure(cause))).finally(() => setReady(true));
  }, []);

  function change(patch: Partial<Preferences>) {
    if (!ready) return;
    const next = { ...desired.current, ...patch };
    desired.current = next;
    const language = patch.language;
    if (language) setPreferences(current => ({ ...current, language }));
    saving.current = saving.current.then(async () => {
      try {
        await call('save_preferences', { preferences: next });
        saved.current = next;
        setPreferences({ ...next, language: desired.current.language });
        setError(undefined);
      } catch (cause) {
        if (desired.current === next) {
          desired.current = saved.current;
          setPreferences(saved.current);
        }
        setError(toFailure(cause));
      }
    });
  }

  return <LanguageProvider language={preferences.language}>
    <AppContent preferences={preferences} ready={ready} change={change} preferencesError={error}/>
  </LanguageProvider>;
}

function AppContent({ preferences, ready, change, preferencesError }: {
  preferences: Preferences;
  ready: boolean;
  change: (patch: Partial<Preferences>) => void;
  preferencesError?: Failure;
}) {
  const t = useT();
  const name = preferences.name ?? t('home');
  const [status, setStatus] = useState<Status>(disconnected);
  const [pcActive,setPcActive]=useState(false);
  const [page, setPage] = useState<Page>('home');
  const [scanning, setScanning] = useState(false);
  const [error, setError] = useState<Failure>();
  const [message, setMessage] = useState<Key>();
  const [editing, setEditing] = useState(false);
  const [setup, setSetup] = useState(false);
  const busy = useRef(false);
  const queued = useRef(false);
  const mode = useRef<Mode>(preferences.mode);
  const started = useRef(false);

  const update = useCallback(async (target: Mode, scan = false, address?: string) => {
    if (busy.current && !scan && target === mode.current) {
      queued.current = true;
      return false;
    }
    if (!scan) busy.current = true;
    if (scan) { setScanning(true); setError(undefined); }
    try {
      const current = await call<Status>('device_status', { mode: target, scan, address });
      if (target === mode.current) setStatus(current);
      return current.ssh;
    } catch (cause) {
      if (scan && target === mode.current) {
        setError(toFailure(cause));
        call<Status>('device_status', { mode: target, scan: false }).then(value => {
          if (target === mode.current) setStatus(value);
        }).catch(() => undefined);
      }
      return false;
    } finally {
      if (scan) setScanning(false);
      else if (target === mode.current) {
        busy.current = false;
        if (queued.current) {
          queued.current = false;
          void update(target);
        }
      }
    }
  }, []);
  const refreshStatus = useCallback(() => { void update(mode.current); }, [update]);

  useEffect(() => {
    if (!ready) return;
    mode.current = preferences.mode;
    queued.current = false;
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

  function navigate(next: Page) {
    setPage(next);
    setError(undefined);
    setMessage(undefined);
  }

  function saveName(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const name = String(new FormData(event.currentTarget).get('name') || '').trim();
    if (name) { void change({ name }); setEditing(false); }
  }

  return <div className="shell">
    <aside className="sidebar">
      <button className="brand" onClick={() => navigate('home')}><div className="brand-icon"><BookOpen size={22} strokeWidth={2}/></div><div>Kindle Manager<small>{t('forKOReader')}</small></div></button>
      <nav aria-label={t('sections')}>
        {pages.map(({ id, title, icon: Icon }) => <button key={id} onClick={() => navigate(id)} className={page === id ? 'selected' : ''} aria-current={page === id ? 'page' : undefined} title={t(title)}><Icon size={19}/><span>{t(title)}{id==='apps'&&pcActive?' ●':''}</span></button>)}
      </nav>
      <div className="sidebar-bottom">
        <button className="help" onClick={() => setSetup(true)} title={t('connectionSetup')}><CircleHelp size={18}/><span>{t('connectionSetup')}</span></button>
        <div className="mode-box"><FlaskConical size={17}/><label htmlFor="mode">{t('mode')}</label><select id="mode" aria-label={t('chooseMode')} value={preferences.mode} disabled={!ready} onChange={event => change({ mode: event.target.value as Mode })}><option value="device">{t('device')}</option><option value="simulator">{t('simulator')}</option></select></div>
        <div className="mode-box language-box">
          <Languages size={17}/><label htmlFor="language">{t('language')}</label>
          <select id="language" aria-label={t('language')} title={t('language')} value={preferences.language} disabled={!ready} onChange={event => change({ language: event.target.value as Language })}>
            <option lang="en" value="en">English</option>
            <option lang="es" value="es">Español</option>
          </select>
        </div>
      </div>
    </aside>
    <div className="workspace">
      <header className="topbar"><span><strong>{name}</strong>{status.model ? ' · ' + t.model(status.model) : ''}</span>
        <button className="top-status" onClick={() => setSetup(true)}>{status.ssh ? <Wifi size={16}/> : <Cable size={16}/>}<span>{preferences.mode === 'simulator' ? t('simulatorActive') : status.ssh && status.usb ? t('usbAndWifiConnected') : status.ssh ? t('wifiConnected') : status.usb ? t('usbConnected') : t('connectKindle')}</span><b className={status.usb || status.ssh ? 'on' : ''}/></button>
      </header>
      <main>
        {preferencesError && <Notice error>{t.error(preferencesError)}</Notice>}
        {error && <Notice error>{t.error(error)}</Notice>}
        {message && <Notice>{t(message)}</Notice>}
        {page === 'home' ? <Home preferences={preferences} status={status} scanning={scanning} search={() => void update(preferences.mode, true)} change={change} edit={() => setEditing(true)} openLibrary={() => navigate('library')} openScreen={() => navigate('screen')} openManga={() => navigate('manga')} openSetup={() => setSetup(true)}/>
          : page === 'screen' ? <Screen mode={preferences.mode} connected={status.ssh} setup={() => setSetup(true)}/>
          : page === 'library' ? <Library mode={preferences.mode} connected={status.usb || status.ssh} setup={() => setSetup(true)}/>
          : page === 'manga' ? <Manga mode={preferences.mode} connected={status.usb || status.ssh}/>
          : page === 'settings' ? <Settings mode={preferences.mode} connected={status.usb || status.ssh} ssh={status.ssh} setup={() => setSetup(true)}/>
          : page === 'tools' ? <Tools openApps={()=>navigate('apps')} mode={preferences.mode} status={status} setup={() => setSetup(true)} changed={refreshStatus}/> : null}
        {ready && <div hidden={page !== 'apps'}><KApps onActive={setPcActive} key={preferences.mode} visible={page==='apps'} mode={preferences.mode} status={status} setup={()=>setSetup(true)}/></div>}
      </main>
    </div>
    {editing && <Modal title={t('changeName')} close={() => setEditing(false)}><form className="flow" onSubmit={saveName}><label>{t('deviceName')}<input name="name" required maxLength={50} defaultValue={name} autoFocus/></label><div className="actions"><button type="button" className="secondary" onClick={() => setEditing(false)}>{t('cancel')}</button><button className="primary">{t('saveName')}</button></div></form></Modal>}
    {setup && <Setup mode={preferences.mode} usb={status.usb} mountId={status.mount_id} mountable={status.mountable} refresh={refreshStatus} close={() => setSetup(false)} test={address => update(preferences.mode, true, address)} success={() => setMessage('sshVerified')}/>}
  </div>;
}

function Setup({ mode, usb, mountId, mountable, refresh, close, test, success }: { mode: Mode; usb: boolean; mountId?: string | null; mountable?: boolean; refresh: () => void; close: () => void; test: (address?: string) => Promise<boolean>; success: () => void }) {
  const t = useT();
  const [address, setAddress] = useState('');
  const [feedback, setFeedback] = useState<Key>();
  const [error, setError] = useState<Failure>();
  const [busy, setBusy] = useState(false);
  const [selected, setSelected] = useState(mountId);
  useEffect(() => {
    if (mountId) setSelected(current => current ?? mountId);
  }, [mountId]);
  const [relink, setRelink] = useState(false);

  async function perform(task: () => Promise<void>) {
    setBusy(true);
    setFeedback(undefined);
    setError(undefined);
    try { await task(); }
    catch (cause) { setError(toFailure(cause)); }
    finally { setBusy(false); }
  }

  return <Modal title={t('connectionSetup')} close={close}><ol className="steps">
    <li><div><strong>{t('connectUsbCable')}</strong><p>{t('setupUsbInstructions')}</p>{mountable && !usb && <button className="secondary" disabled={busy} onClick={() => void perform(async () => { setSelected(await call<string>('mount_usb')); refresh(); })}>{t('mountUsb')}</button>}{usb && <span className="tag enabled"><i/>{t('usbDetected')}</span>}</div></li>
    <li><div><strong>{t('installPublicKey')}</strong><p>{t('setupKeyInstructions')}</p>
      <button className="secondary" disabled={busy} onClick={() => void perform(async () => { await call('setup_key', { mode, relink, mountId: selected ?? mountId ?? null }); setFeedback('publicKeyInstalled'); })}>{t('installKeyViaUsb')}</button>
      {mode === 'device' && <label className="check"><input type="checkbox" checked={relink} onChange={event => setRelink(event.target.checked)}/>{t('relinkSsh')}</label>}
    </div></li>
    <li><div><strong>{t('enableSsh')}</strong><p>{t('setupSshInstructions')}</p><details><summary>{t('enterIp')}</summary><input aria-label={t('kindleIp')} value={address} onChange={event => setAddress(event.target.value)} placeholder="192.168.1.42"/></details></div></li>
  </ol>
  {feedback && <Notice error={feedback === 'sshTestFailed'}>{t(feedback)}</Notice>}
  {error && <Notice error>{t.error(error)}</Notice>}
  <div className="actions"><button className="secondary" onClick={close}>{t('close')}</button><button className="primary" disabled={busy} onClick={() => void perform(async () => {
    if (!await test(address.trim() || undefined)) { setFeedback('sshTestFailed'); return; }
    success(); close();
  })}>{busy ? t('checking') : t('testConnection')}</button></div></Modal>;
}
