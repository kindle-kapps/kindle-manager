import { useCallback, useEffect, useState } from 'react';
import { BookOpen, Clock3, FileCode2, Hand, Moon, PanelsTopLeft, RotateCcw, Save, Settings2, Type, UploadCloud } from 'lucide-react';
import { call, chooseFiles, errorText } from './api';
import { Jobs } from './Jobs';
import type { Change, Mode, SettingValue, Values } from './types';
import { Busy, Modal, Notice } from './ui';

const fields = {
  night_mode: 'Modo oscuro',
  cre_font: 'Fuente por defecto',
  page_turns_tap_zones: 'Zonas táctiles',
  full_refresh_count: 'Refresco completo cada N páginas',
  night_full_refresh_count: 'Refresco completo en modo oscuro',
  screensaver_type: 'Contenido en reposo',
  screensaver_show_message: 'Mostrar mensaje',
  screensaver_img_background: 'Fondo de la imagen',
} as Record<string, string>;

const footer: Record<string, string> = {
  time: 'Hora', battery: 'Batería', pages_left: 'Páginas restantes del capítulo', chapter_time_to_read: 'Tiempo restante del capítulo',
  book_time_to_read: 'Tiempo restante del libro', page_progress: 'Páginas leídas', percentage: 'Porcentaje', wifi_status: 'Wifi',
  book_title: 'Título', book_chapter: 'Capítulo', all_at_once: 'Mostrar todos a la vez', hide_empty_generators: 'Ocultar elementos vacíos',
};
const gestures: Record<string, string> = {
  one_finger_swipe_right_edge_up: 'Deslizar hacia arriba por el borde derecho',
  one_finger_swipe_right_edge_down: 'Deslizar hacia abajo por el borde derecho',
  one_finger_swipe_left_edge_up: 'Deslizar hacia arriba por el borde izquierdo',
  one_finger_swipe_left_edge_down: 'Deslizar hacia abajo por el borde izquierdo',
};
const actions = { '': 'Sin acción', increase_font: 'Aumentar tamaño de letra', decrease_font: 'Reducir tamaño de letra', next_page: 'Página siguiente', prev_page: 'Página anterior', toggle_night_mode: 'Cambiar modo oscuro', show_menu: 'Abrir menú', full_refresh: 'Refresco completo', toggle_wifi: 'Cambiar wifi' };
const zones = { default: 'Por defecto', left_right: 'Izquierda / derecha', top_bottom: 'Arriba / abajo', bottom_top: 'Abajo / arriba' };
const savers = { cover: 'Portada', document_cover: 'Portada del documento', random_image: 'Imagen aleatoria', image_file: 'Imagen elegida en KOReader', readingprogress: 'Progreso de lectura', message: 'Mensaje', disable: 'Desactivada' };
const backgrounds = { none: 'Sin fondo', white: 'Blanco', black: 'Negro' };
const tabs = [
  { title: 'Lectura', icon: BookOpen }, { title: 'Barra de estado', icon: PanelsTopLeft }, { title: 'Gestos', icon: Hand },
  { title: 'Reposo', icon: Moon }, { title: 'Fuentes', icon: Type }, { title: 'Parches', icon: FileCode2 }, { title: 'Copias', icon: Clock3 },
] as const;
type Tab = typeof tabs[number]['title'];
interface Backup { id: string; files: string[] }
interface Asset { name: string; enabled: boolean }

function field(key: string) {
  return fields[key] || (key.startsWith('footer.') && footer[key.slice(7)]) || (key.startsWith('gesture.') && gestures[key.slice(8)]) || key.replace(/^gesture\./, '').replaceAll('_', ' ');
}
function valueName(key: string, value: SettingValue) {
  if (value === null) return 'Valor de KOReader';
  if (typeof value === 'boolean') return value ? 'Activado' : 'Desactivado';
  if (typeof value === 'number') return String(value);
  const options = key === 'page_turns_tap_zones' ? zones : key === 'screensaver_type' ? savers : key === 'screensaver_img_background' ? backgrounds : key.startsWith('gesture.') ? actions : {};
  return (options as Record<string, string>)[value] || value;
}

export function Settings({ mode, connected, ssh, setup }: { mode: Mode; connected: boolean; ssh: boolean; setup: () => void }) {
  const [tab, setTab] = useState<Tab>('Lectura');
  const [values, setValues] = useState<Values>({});
  const [changes, setChanges] = useState<Values>({});
  const [diff, setDiff] = useState<Change[]>();
  const [assets, setAssets] = useState<Asset[]>([]);
  const [backups, setBackups] = useState<Backup[]>([]);
  const [restoring, setRestoring] = useState<Backup>();
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const [refresh, setRefresh] = useState(0);
  const [taskRefresh, setTaskRefresh] = useState(0);
  const finished = useCallback(() => setRefresh(previous => previous + 1), []);

  useEffect(() => {
    if (!connected) return;
    let active = true;
    setLoading(true);
    setError('');
    let result: Promise<unknown>;
    if (tab === 'Fuentes' || tab === 'Parches') {
      result = call<Asset[]>('list_assets', { mode, patches: tab === 'Parches' }).then(items => { if (active) setAssets(items); });
    } else if (tab === 'Copias') {
      result = call<Backup[]>('setting_backups', { mode }).then(items => { if (active) setBackups(items); });
    } else {
      result = call<Values>('read_settings', { mode }).then(next => { if (active) setValues(next); });
    }
    result.catch(cause => { if (active) setError(errorText(cause)); }).finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [mode, tab, connected, refresh]);
  useEffect(() => { setChanges({}); setValues({}); setAssets([]); setBackups([]); }, [mode]);

  function write(key: string, value: SettingValue) {
    setChanges(previous => { const next = { ...previous }; if (values[key] === value) delete next[key]; else next[key] = value; return next; });
  }
  const current = (key: string) => changes[key] ?? values[key];
  const check = (key: string) => <label key={key} className="check"><input type="checkbox" checked={current(key) === true} onChange={event => write(key, event.target.checked)}/>{field(key)}</label>;
  function select(key: string, options: Record<string, string>) {
    const value = current(key) == null ? '__default' : String(current(key));
    return <label key={key}>{field(key)}<select value={value} onChange={event => write(key, event.target.value)}>
      {value === '__default' && <option value="__default" disabled>Valor de KOReader</option>}
      {value !== '__default' && !(value in options) && <option value={value}>{value}</option>}
      {Object.entries(options).map(([id, label]) => <option value={id} key={id}>{label}</option>)}
    </select></label>;
  }
  async function perform(task: () => Promise<void>) {
    setBusy(true); setError('');
    try { await task(); } catch (cause) { setError(errorText(cause)); }
    finally { setBusy(false); }
  }
  const assist = <button className="secondary" onClick={setup}>Asistente de conexión</button>;
  const canWrite = mode === 'simulator' || ssh;

  return <>
    <div className="page-title"><div><h1>Ajustes</h1><p>Personaliza KOReader y conserva copias de sus ajustes.</p></div>
      <button className="primary" disabled={!canWrite || !Object.keys(changes).length || busy} onClick={() => void perform(async () => setDiff(await call<Change[]>('preview_settings', { mode, changes })))}><Save size={17}/>Revisar cambios</button></div>
    {!diff && !restoring && error && <Notice error>{error}</Notice>}
    {!connected ? <section className="card empty-state"><Settings2 size={32}/><h2>Conecta tu Kindle</h2>{assist}</section>
      : <section className="card settings-card">
        <div className="tabs" aria-label="Secciones de ajustes">{tabs.map(({ title, icon: Icon }) => <button key={title} aria-pressed={tab === title} onClick={() => setTab(title)}><Icon size={16}/>{title}</button>)}</div>
        <div className="card-body flow">
          {!canWrite && ['Lectura', 'Barra de estado', 'Gestos', 'Reposo', 'Copias'].includes(tab) && <Notice>Para guardar o restaurar ajustes, abre KOReader y activa SSH por wifi.</Notice>}
          {loading && <Busy label="Leyendo KOReader…"/>}
          <fieldset disabled={loading || busy} className="settings-fields flow">
            {tab === 'Lectura' && <>
              {check('night_mode')}
              <label>Fuente por defecto<input value={String(current('cre_font') || '')} onChange={event => write('cre_font', event.target.value)} placeholder="Nombre de una fuente de KOReader"/></label>
              {select('page_turns_tap_zones', zones)}
              {['full_refresh_count', 'night_full_refresh_count'].map(key => <label key={key}>{field(key)}<input type="number" min={0} max={200} value={current(key) == null ? '' : Number(current(key))} onChange={event => { if (event.target.value) write(key, Number(event.target.value)); }}/></label>)}
            </>}
            {tab === 'Barra de estado' && <>
              <div className="footer-preview"><span>Capítulo 2</span><div>{Object.keys(footer).filter(key => current('footer.' + key)).map(key => <span key={key}>{({ time: '20:15', battery: '78%', page_progress: '18 / 28', percentage: '64%', wifi_status: 'Wifi', book_chapter: 'Capítulo 2', book_title: 'Cuaderno de viaje', pages_left: '10 págs.', chapter_time_to_read: '8 min', book_time_to_read: '1 h 12 min' } as Record<string, string>)[key]}</span>)}</div></div>
              <div className="checkbox-grid">{Object.keys(footer).map(key => check('footer.' + key))}</div>
            </>}
            {tab === 'Gestos' && <>{[...new Set([...Object.keys(gestures).map(key => 'gesture.' + key), ...Object.keys(values).filter(key => key.startsWith('gesture.'))])].map(key => select(key, actions))}</>}
            {tab === 'Reposo' && <>{select('screensaver_type', savers)}{check('screensaver_show_message')}{select('screensaver_img_background', backgrounds)}</>}
            {(tab === 'Fuentes' || tab === 'Parches') && <><div className="inline"><button className="primary" onClick={() => void perform(async () => {
              const patches = tab === 'Parches';
              const paths = await chooseFiles(patches ? ['lua'] : ['ttf', 'otf']);
              if (!paths.length) return;
              if (patches && !window.confirm('Los parches Lua se ejecutan dentro de KOReader. ¿Confirmas que quieres instalar estos parches?')) return;
              await call('upload_asset', { mode, paths, patches }); setTaskRefresh(value => value + 1);
            })}><UploadCloud size={17}/>{tab === 'Parches' ? 'Subir parches' : 'Subir fuentes'}</button></div>
              {tab === 'Parches' && <p>Los cambios de activación se aplican al volver a abrir KOReader.</p>}
              {!assets.length && !loading && <p>Esta carpeta está vacía.</p>}
              {assets.map(asset => <div className="asset-row" key={asset.name}><span>{asset.name}</span>{tab === 'Parches' && <button className="secondary" onClick={() => void perform(async () => { await call('toggle_patch', { mode, name: asset.name }); finished(); })}>{asset.enabled ? 'Desactivar' : 'Activar'}</button>}</div>)}
            </>}
            {tab === 'Copias' && <>{!backups.length && !loading && <p>Las copias de ajustes aparecerán aquí después de guardar cambios.</p>}
              {backups.map(copy => <div className="asset-row" key={copy.id}><div><strong>{copy.id.replace(/^(\d{4})(\d{2})(\d{2})-(\d{2})(\d{2})(\d{2}).*/, '$3/$2/$1 · $4:$5:$6')}</strong><small>{copy.files.join(', ')}</small></div>
                <button className="secondary" disabled={!canWrite} onClick={() => { setError(''); setRestoring(copy); }}><RotateCcw size={16}/>Restaurar</button></div>)}</>}
          </fieldset>
        </div>
      </section>}
    <Jobs mode={mode} refresh={taskRefresh} finished={finished}/>
    {diff && <Modal title="Resumen de cambios" close={() => { if (!busy) { setDiff(undefined); setError(''); } }}>
      {diff.length ? <><div className="change-list">{diff.map(change => <div className="asset-row" key={change.key}><strong>{field(change.key)}</strong><span>{valueName(change.key, change.before)} → {valueName(change.key, change.after)}</span></div>)}</div>
        <Notice>KOReader se cerrará temporalmente. Si la página actual todavía no se había guardado, puedes perder esa posición.</Notice></> : <p>No hay cambios para guardar.</p>}
      {error && <Notice error>{error}</Notice>}
      <div className="actions"><button className="secondary" disabled={busy} onClick={() => setDiff(undefined)}>Cerrar</button><button className="primary" disabled={busy || !diff.length} onClick={() => void perform(async () => {
        await call('apply_settings', { mode, changes, expected: Object.fromEntries(diff.map(change => [change.key, change.before])), confirmed: true });
        setTaskRefresh(value => value + 1); setDiff(undefined); setChanges({});
      })}>Guardar y reiniciar KOReader</button></div>
    </Modal>}
    {restoring && <Modal title="Restaurar copia de ajustes" close={() => { if (!busy) setRestoring(undefined); }}>
      <p>Se guardará una copia de los ajustes actuales. KOReader se cerrará temporalmente y podría perder la posición de lectura pendiente de guardar.</p>
      {error && <Notice error>{error}</Notice>}
      <div className="actions"><button className="secondary" disabled={busy} onClick={() => setRestoring(undefined)}>Cancelar</button><button className="primary" disabled={busy} onClick={() => void perform(async () => {
        await call('restore_settings', { mode, id: restoring.id, confirmed: true });
        setTaskRefresh(value => value + 1); setRestoring(undefined); setChanges({});
      })}>Restaurar y reiniciar</button></div>
    </Modal>}
  </>;
}
