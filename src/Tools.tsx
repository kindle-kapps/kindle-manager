import { useState } from 'react';
import { Archive, BarChart3, BookMarked, Cable, Clock3, FileArchive, Flame, KeyRound, Power, RefreshCw, Shield, Wifi } from 'lucide-react';
import { call, chooseFiles, chooseFolder, chooseSave, errorText } from './api';
import { Jobs } from './Jobs';
import type { Mode, ReadingStats, Status } from './types';
import { Busy, Modal, Notice } from './ui';

type Confirm = 'auto-on' | 'auto-off' | 'amazon-on' | 'amazon-off' | 'restart-reader' | 'restart-device' | 'restore';

const confirmations: Record<Confirm, [string, string, string]> = {
  'auto-on': ['Activar autoarranque', 'KOReader se abrirá automáticamente al iniciar el Kindle.', 'Activar'],
  'auto-off': ['Desactivar autoarranque', 'Podrás abrir KOReader manualmente desde el lanzador del Kindle.', 'Desactivar'],
  'amazon-on': ['Activar bloqueo de Amazon', 'Se volverá a usar el último bloque de servidores guardado por Kindle Manager. Si vuelves a aplicar el jailbreak, desactiva antes este bloqueo.', 'Activar bloqueo'],
  'amazon-off': ['Quitar bloqueo de Amazon', 'Los servidores del bloque volverán a ser accesibles. Se guardará una copia de /etc/hosts y la lista bloqueada.', 'Quitar bloqueo'],
  'restart-reader': ['Reiniciar KOReader', 'KOReader se cerrará temporalmente. Podrías perder la página actual si todavía no estaba guardada.', 'Reiniciar KOReader'],
  'restart-device': ['Reiniciar el Kindle', 'La conexión se interrumpirá mientras el Kindle se reinicia. Comprueba después que SSH sigue activo.', 'Reiniciar Kindle'],
  restore: ['Restaurar una copia ZIP', 'Los ajustes, metadatos de lectura y parches que coincidan se reemplazarán. Los parches se ejecutan dentro de KOReader: restaura solo copias tuyas o de confianza. Los archivos sustituidos se guardan en el PC. Necesita KOReader cerrado y el Kindle conectado por USB.', 'Restaurar copia'],
};

function duration(seconds: number) {
  const minutes = Math.round(seconds / 60);
  return minutes >= 60 ? Math.floor(minutes / 60) + ' h ' + minutes % 60 + ' min' : minutes + ' min';
}

export function Tools({ mode, status, setup, changed }: { mode: Mode; status: Status; setup: () => void; changed: () => void }) {
  const [confirm, setConfirm] = useState<Confirm>();
  const [restoreFile, setRestoreFile] = useState('');
  const [stats, setStats] = useState<ReadingStats>();
  const [showStats, setShowStats] = useState(false);
  const [event, setEvent] = useState('');
  const [error, setError] = useState('');
  const [message, setMessage] = useState('');
  const [refresh, setRefresh] = useState(0);
  const [metric, setMetric] = useState<'pages' | 'seconds'>('pages');
  const [range, setRange] = useState(14);
  const sim = mode === 'simulator';
  const connected = status.usb || status.ssh;
  const wifi = status.ssh;
  const amazon = status.amazon_blocks ?? 0;
  const action = confirm ? confirmations[confirm] : undefined;

  async function perform(label: string, operation: () => Promise<void>) {
    setEvent(label); setError(''); setMessage('');
    try { await operation(); } catch (cause) { setError(errorText(cause)); }
    finally { setEvent(''); }
  }

  function runConfirm() {
    if (!confirm) return;
    const choice = confirm;
    void perform(action![2] + '…', async () => {
      if (choice.startsWith('auto-')) {
        await call('set_autostart', { mode, enabled: choice === 'auto-on', confirmed: true });
        setMessage('Autoarranque actualizado.');
        changed();
      } else if (choice.startsWith('amazon-')) {
        const count = await call<number>('set_amazon', { mode, enabled: choice === 'amazon-on', confirmed: true });
        setMessage(count ? 'Bloqueo activado para ' + count + ' servidores.' : 'Bloqueo de Amazon desactivado.');
        changed();
      } else if (choice === 'restore') {
        await call('archive_koreader', { mode, file: restoreFile, restoring: true, confirmed: true });
        setRefresh(previous => previous + 1);
      } else {
        await call('restart_device', { mode, whole: choice === 'restart-device', confirmed: true });
        setRefresh(previous => previous + 1);
      }
      setConfirm(undefined);
    });
  }

  function backup() {
    void perform('Seleccionando destino…', async () => {
      const date = new Intl.DateTimeFormat('sv-SE', { dateStyle: 'short' }).format(new Date());
      const file = await chooseSave('Copia-KOReader-' + date + '.zip', 'zip');
      if (!file) return;
      await call('archive_koreader', { mode, file, restoring: false, confirmed: false });
      setRefresh(previous => previous + 1);
    });
  }

  function restore() {
    void perform('Seleccionando copia…', async () => {
      const [file] = await chooseFiles(['zip']);
      if (file) { setRestoreFile(file); setConfirm('restore'); }
    });
  }

  function exportNotes() {
    void perform('Seleccionando carpeta…', async () => {
      const destination = await chooseFolder();
      if (destination) {
        await call('export_notes', { mode, destination });
        setRefresh(previous => previous + 1);
      }
    });
  }

  function loadStats() {
    setShowStats(true);
    void perform('Leyendo estadísticas…', async () => setStats(await call<ReadingStats>('reading_stats', { mode })));
  }

  const days = stats ? recentDays(stats, range) : [];
  const max = Math.max(1, ...days.map(day => day[metric]));
  return <>
    <div className="page-title"><div><h1>Herramientas</h1><p>Haz copias, exporta tus lecturas y administra la conexión.</p></div></div>
    {!confirm && error && <Notice error>{error}</Notice>}
    {message && <Notice>{message}</Notice>}
    {!connected && <Notice>Conecta el Kindle por USB o activa SSH por wifi para usar las herramientas del dispositivo.</Notice>}
    <div className="subgrid tools-grid">
      <section className="card card-body flow"><h2 className="inline"><Archive size={19}/>Copias de KOReader</h2><p>Ajustes, estadísticas, parches y datos de lectura de los libros.</p>
        <div className="inline"><button className="primary" disabled={!connected || !!event} onClick={backup}><FileArchive size={16}/>Crear copia ZIP</button><button className="secondary" disabled={(!status.usb && !sim) || !!event} onClick={restore}><RefreshCw size={16}/>Restaurar ZIP</button></div>
        {!sim && !status.usb && <small className="inline"><Cable size={15}/>Para restaurar, sal de KOReader y conecta el cable USB.</small>}
      </section>
      <section className="card card-body flow"><h2 className="inline"><BookMarked size={19}/>Lecturas</h2><p>Guarda tus notas en Markdown y consulta tu actividad de lectura.</p>
        <div className="inline"><button className="secondary" disabled={!connected || !!event} onClick={exportNotes}><BookMarked size={16}/>Exportar subrayados</button><button className="secondary" disabled={!connected || !!event} onClick={loadStats}><BarChart3 size={16}/>Ver estadísticas</button></div>
      </section>
      <section className="card card-body flow"><h2 className="inline"><Shield size={19}/>Sistema</h2>
        <div className="asset-row"><div><strong>Autoarranque de KOReader</strong><small>{status.autostart == null ? 'Estado por confirmar con SSH' : status.autostart ? 'Activado' : 'Desactivado'}</small></div>
          <button className="secondary" disabled={!wifi || !!event} onClick={() => setConfirm(status.autostart ? 'auto-off' : 'auto-on')}>{status.autostart ? 'Desactivar' : 'Activar'}</button></div>
        <div className="asset-row"><div><strong>Bloqueo de Amazon</strong><small>{status.amazon_blocks == null ? 'Estado por confirmar con SSH' : amazon ? amazon + ' servidores bloqueados' : 'Desactivado'}</small></div>
          <button className="secondary" disabled={!wifi || !!event} onClick={() => setConfirm(amazon ? 'amazon-off' : 'amazon-on')}>{amazon ? 'Quitar bloqueo' : 'Activar bloqueo'}</button></div>
        <p>Antes de volver a aplicar el jailbreak, quita el bloqueo de Amazon.</p>
      </section>
      <section className="card card-body flow"><h2 className="inline"><Wifi size={19}/>Conexión y reinicio</h2><p>Genera o instala la clave pública por USB mediante el asistente.</p>
        <div className="inline"><button className="secondary" onClick={setup}><KeyRound size={16}/>Gestionar clave SSH</button><button className="secondary" disabled={!wifi || !!event} onClick={() => setConfirm('restart-reader')}><RefreshCw size={16}/>Reiniciar KOReader</button><button className="secondary" disabled={!wifi || !!event} onClick={() => setConfirm('restart-device')}><Power size={16}/>Reiniciar Kindle</button></div>
      </section>
    </div>
    {event && !confirm && <div className="tools-activity"><Busy label={event}/></div>}
    {showStats && <section className="card card-body stats">
      <div className="page-title"><div><h2>Estadísticas de lectura</h2></div><div className="inline">
        <select aria-label="Periodo" value={range} onChange={event => setRange(Number(event.target.value))}><option value={7}>7 días</option><option value={14}>14 días</option><option value={30}>30 días</option></select>
        <select aria-label="Métrica" value={metric} onChange={event => setMetric(event.target.value as 'pages' | 'seconds')}><option value="pages">Páginas</option><option value="seconds">Tiempo</option></select></div></div>
      {stats && <>
        <div className="streaks"><span className="inline"><Flame size={18}/><strong>{stats.streak}</strong> días de racha</span><span className="inline"><Clock3 size={17}/><strong>{stats.longest}</strong> días de récord</span></div>
        <div className="chart" role="group" aria-label="Actividad por día">
          {days.map((day, i) => <div className="bar-col" key={day.date} title={day.date + ' · ' + day.pages + ' páginas · ' + duration(day.seconds)}><div className="bar-track"><div style={{ height: Math.max(day[metric] > 0 ? 2 : 0, day[metric] * 100 / max) + '%' }}/></div>{(range < 15 || i % 4 === 0 || i === days.length - 1) && <small>{day.date.slice(8)}</small>}<span className="sr-only">{day.date}, {day.pages} páginas, {duration(day.seconds)}</span></div>)}
        </div>
        <h3>Tiempo por libro</h3>
        {stats.books.length ? stats.books.map((book, index) => <div className="asset-row" key={index}><span>{book.title}</span><strong>{duration(book.seconds)}</strong></div>) : <p>Aún no hay tiempo de lectura registrado.</p>}
      </>}
    </section>}
    <Jobs mode={mode} refresh={refresh} finished={changed}/>
    {action && <Modal title={action[0]} close={() => { if (!event) { setConfirm(undefined); setError(''); } }}>
      <p>{action[1]}</p>{error && <Notice error>{error}</Notice>}
      <div className="actions"><button className="secondary" disabled={!!event} onClick={() => { setConfirm(undefined); setError(''); }}>Cancelar</button><button className="primary" disabled={!!event} onClick={runConfirm}>{event || action[2]}</button></div>
    </Modal>}
  </>;
}

function recentDays(stats: ReadingStats, range: number) {
  const recorded = new Map(stats.days.map(day => [day.date, day]));
  const formatter = new Intl.DateTimeFormat('sv-SE', { dateStyle: 'short' });
  const now = new Date();
  return Array.from({ length: range }, (_, i) => {
    const date = new Date(now.getFullYear(), now.getMonth(), now.getDate() - range + i + 1, 12);
    const key = formatter.format(date);
    return recorded.get(key) || { date: key, pages: 0, seconds: 0 };
  });
}
