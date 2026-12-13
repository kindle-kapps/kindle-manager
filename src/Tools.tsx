import { useT, toFailure, type Failure, type Key, type Message } from './i18n';
import { useEffect, useRef, useState } from 'react';
import { Archive, BarChart3, BookMarked, Cable, Clock3, FileArchive, Flame, KeyRound, Package, Power, RefreshCw, Shield, Wifi } from 'lucide-react';
import { call, installStore, storeStatus, chooseFiles, chooseFolder, chooseSave } from './api';
import { Jobs } from './Jobs';
import type { Mode, ReadingStats, Status, StoreStatus } from './types';
import { Busy, Modal, Notice } from './ui';

type Confirm = 'auto-on' | 'auto-off' | 'amazon-on' | 'amazon-off' | 'restart-reader' | 'restart-device' | 'restore';

const confirmations: Record<Confirm, [Key, Key, Key]> = {
  'auto-on': ['enableAutostart', 'autostartOnHint', 'enable'],
  'auto-off': ['disableAutostart', 'autostartOffHint', 'disable'],
  'amazon-on': ['enableAmazonBlock', 'amazonBlockOnHint', 'enableBlock'],
  'amazon-off': ['removeAmazonBlock', 'amazonBlockOffHint', 'removeBlock'],
  'restart-reader': ['restartKOReader', 'restartKOReaderWarning', 'restartKOReader'],
  'restart-device': ['restartTheKindle', 'restartKindleWarning', 'restartKindle'],
  restore: ['restoreAZip', 'restoreZipWarning', 'restoreBackup'],
};

export function Tools({ mode, status, setup, changed }: { mode: Mode; status: Status; setup: () => void; changed: () => void }) {
  const t = useT();
  const [confirm, setConfirm] = useState<Confirm>();
  const [restoreFile, setRestoreFile] = useState('');
  const [stats, setStats] = useState<ReadingStats>();
  const [showStats, setShowStats] = useState(false);
  const [event, setEvent] = useState<Key>();
  const [error, setError] = useState<Failure>();
  const [message, setMessage] = useState<Message>();
  const [refresh, setRefresh] = useState(0);
  const [metric, setMetric] = useState<'pages' | 'seconds'>('pages');
  const [range, setRange] = useState(14);
  const [store, setStore] = useState<StoreStatus>();
  const [storeDone, setStoreDone] = useState(false);
  const installing = useRef(false);
  const sim = mode === 'simulator';
  const connected = status.usb || status.ssh;
  const wifi = status.ssh;
  const amazon = status.amazon_blocks ?? 0;
  const action = confirm ? confirmations[confirm] : undefined;

  async function perform(label: Key, operation: () => Promise<void>) {
    setEvent(label); setError(undefined); setMessage(undefined);
    try { await operation(); } catch (cause) { setError(toFailure(cause)); }
    finally { setEvent(undefined); }
  }

  function runConfirm() {
    if (!confirm) return;
    const choice = confirm;
    void perform(action![2], async () => {
      if (choice.startsWith('auto-')) {
        await call('set_autostart', { mode, enabled: choice === 'auto-on', confirmed: true });
        setMessage('autostartUpdated');
        changed();
      } else if (choice.startsWith('amazon-')) {
        const count = await call<number>('set_amazon', { mode, enabled: choice === 'amazon-on', confirmed: true });
        setMessage(count ? { plural: 'blockEnabledCount', count } : 'amazonBlockDisabled');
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

  function loadStore() {
    if (!connected && !sim) { setStore(undefined); return; }
    storeStatus(mode).then(result => {
      setStore(result);
      if (installing.current && result.installed && !older(result.installed, result.bundled)) { installing.current = false; setStoreDone(true); }
    }).catch(() => setStore(undefined));
  }
  useEffect(loadStore, [mode, connected]); // eslint-disable-line react-hooks/exhaustive-deps

  function installApps() {
    installing.current = true; setStoreDone(false);
    void perform('installingStore', async () => { await installStore(mode); setRefresh(previous => previous + 1); });
  }

  function jobsFinished() { loadStore(); changed(); }

  function backup() {
    void perform('selectingDestination', async () => {
      const date = new Intl.DateTimeFormat('sv-SE', { dateStyle: 'short' }).format(new Date());
      const file = await chooseSave(t('backupFilenamePrefix') + date + '.zip', 'zip');
      if (!file) return;
      await call('archive_koreader', { mode, file, restoring: false, confirmed: false });
      setRefresh(previous => previous + 1);
    });
  }

  function restore() {
    void perform('selectingBackup', async () => {
      const [file] = await chooseFiles(['zip'], t('compatibleFiles'));
      if (file) { setRestoreFile(file); setConfirm('restore'); }
    });
  }

  function exportNotes() {
    void perform('selectingFolder', async () => {
      const destination = await chooseFolder();
      if (destination) {
        await call('export_notes', { mode, destination, labels: {
          page: t('notesExportPage'), note: t('notesExportNote'), book: t('notesExportBook'), prefix: t('notesExportDirectory'),
        } });
        setRefresh(previous => previous + 1);
      }
    });
  }

  function loadStats() {
    setShowStats(true);
    void perform('readingStats', async () => setStats(await call<ReadingStats>('reading_stats', { mode })));
  }

  const storeState = !store ? '' : !store.installed ? t('storeNotInstalled') : store.installed === store.bundled ? t('storeUpToDate', { version: store.installed }) : !older(store.installed, store.bundled) ? t('storeInstalled', { version: store.installed }) : t('storeUpdateAvailable', { from: store.installed, to: store.bundled });
  const days = stats ? recentDays(stats, range) : [];
  const max = Math.max(1, ...days.map(day => day[metric]));
  return <>
    <div className="page-title"><div><h1>{t('tools')}</h1><p>{t('toolsDescription')}</p></div></div>
    {!confirm && error && <Notice error>{t.error(error)}</Notice>}
    {message && <Notice>{t.text(message)}</Notice>}
    {storeDone && <Notice>{t(wifi || sim ? 'storeInstalledRestart' : 'storeInstalledUsb')}{(wifi || sim) && <> <button className="secondary" disabled={!!event || (!wifi && !sim)} onClick={() => setConfirm('restart-reader')}>{t('restartKOReader')}</button></>}</Notice>}
    {!connected && <Notice>{t('toolsConnectionHint')}</Notice>}
    <div className="subgrid tools-grid">
      <section className="card card-body flow"><h2 className="inline"><Archive size={19}/>{t('koreaderBackups')}</h2><p>{t('backupContents')}</p>
        <div className="inline"><button className="primary" disabled={!connected || !!event} onClick={backup}><FileArchive size={16}/>{t('createZip')}</button><button className="secondary" disabled={(!status.usb && !sim) || !!event} onClick={restore}><RefreshCw size={16}/>{t('restoreZip')}</button></div>
        {!sim && !status.usb && <small className="inline"><Cable size={15}/>{t('restoreUsbHint')}</small>}
      </section>
      <section className="card card-body flow"><h2 className="inline"><BookMarked size={19}/>{t('readingTools')}</h2><p>{t('readingToolsDescription')}</p>
        <div className="inline"><button className="secondary" disabled={!connected || !!event} onClick={exportNotes}><BookMarked size={16}/>{t('exportHighlights')}</button><button className="secondary" disabled={!connected || !!event} onClick={loadStats}><BarChart3 size={16}/>{t('viewStats')}</button></div>
      </section>
      <section className="card card-body flow"><h2 className="inline"><Shield size={19}/>{t('system')}</h2>
        <div className="asset-row"><div><strong>{t('koreaderAutostart')}</strong><small>{status.autostart == null ? t('verifyWithSsh') : status.autostart ? t('enabled') : t('disabled')}</small></div>
          <button className="secondary" disabled={!wifi || !!event} onClick={() => setConfirm(status.autostart ? 'auto-off' : 'auto-on')}>{status.autostart ? t('disable') : t('enable')}</button></div>
        <div className="asset-row"><div><strong>{t('amazonBlock')}</strong><small>{status.amazon_blocks == null ? t('verifyWithSsh') : amazon ? t.plural('blockedServerCount', amazon) : t('disabled')}</small></div>
          <button className="secondary" disabled={!wifi || !!event} onClick={() => setConfirm(amazon ? 'amazon-off' : 'amazon-on')}>{amazon ? t('removeBlock') : t('enableBlock')}</button></div>
        <p>{t('unblockBeforeJailbreak')}</p>
      </section>
      <section className="card card-body flow"><h2 className="inline"><Package size={19}/>{t('storeTitle')}</h2><p>{t('storeDescription')}</p>
        <div className="asset-row"><div><strong>{storeState}</strong></div>
          <button className="primary" disabled={(!connected && !sim) || !!event || !store || (!!store.installed && !older(store.installed, store.bundled))} onClick={installApps}>{t(store?.installed ? 'updateStore' : 'installStore')}</button></div>
      </section>
      <section className="card card-body flow"><h2 className="inline"><Wifi size={19}/>{t('connectionAndRestart')}</h2><p>{t('publicKeyHint')}</p>
        <div className="inline"><button className="secondary" onClick={setup}><KeyRound size={16}/>{t('manageSshKey')}</button><button className="secondary" disabled={!wifi || !!event} onClick={() => setConfirm('restart-reader')}><RefreshCw size={16}/>{t('restartKOReader')}</button><button className="secondary" disabled={!wifi || !!event} onClick={() => setConfirm('restart-device')}><Power size={16}/>{t('restartKindle')}</button></div>
      </section>
    </div>
    {event && !confirm && <div className="tools-activity"><Busy label={t(event)}/></div>}
    {showStats && <section className="card card-body stats">
      <div className="page-title"><div><h2>{t('readingStatistics')}</h2></div><div className="inline">
        <select aria-label={t('period')} value={range} onChange={event => setRange(Number(event.target.value))}><option value={7}>{t.plural('dayCount', 7)}</option><option value={14}>{t.plural('dayCount', 14)}</option><option value={30}>{t.plural('dayCount', 30)}</option></select>
        <select aria-label={t('metric')} value={metric} onChange={event => setMetric(event.target.value as 'pages' | 'seconds')}><option value="pages">{t('pages')}</option><option value="seconds">{t('time')}</option></select></div></div>
      {stats && <>
        <div className="streaks"><span className="inline"><Flame size={18}/><strong>{t.number(stats.streak)}</strong> {t.plural('streak', stats.streak)}</span><span className="inline"><Clock3 size={17}/><strong>{t.number(stats.longest)}</strong> {t.plural('longestStreak', stats.longest)}</span></div>
        <div className="chart" role="group" aria-label={t('activityByDay')}>
          {days.map((day, i) => {
            const date = new Date(day.date + 'T12:00:00');
            const details = {
              date: t.date(date, { dateStyle: 'short' }), pages: t.plural('pageCount', day.pages),
              duration: t.duration(Math.round(day.seconds / 60) * 60),
            };
            return <div className="bar-col" key={day.date} title={t('dailyActivity', details)}>
              <div className="bar-track"><div style={{ height: Math.max(day[metric] > 0 ? 2 : 0, day[metric] * 100 / max) + '%' }}/></div>
              {(range < 15 || i % 4 === 0 || i === days.length - 1) && <small>{t.date(date, { day: '2-digit' })}</small>}
              <span className="sr-only">{t('dailyActivitySpoken', details)}</span>
            </div>;
          })}
        </div>
        <h3>{t('timeByBook')}</h3>
        {stats.books.length ? stats.books.map((book, index) => <div className="asset-row" key={index}><span>{book.title ?? t('untitledBook')}</span><strong>{t.duration(Math.round(book.seconds / 60) * 60)}</strong></div>) : <p>{t('noRecordedReading')}</p>}
      </>}
    </section>}
    <Jobs mode={mode} refresh={refresh} finished={jobsFinished}/>
    {action && <Modal title={t(action[0])} close={() => { if (!event) { setConfirm(undefined); setError(undefined); } }}>
      <p>{t(action[1])}</p>{error && <Notice error>{t.error(error)}</Notice>}
      <div className="actions"><button className="secondary" disabled={!!event} onClick={() => { setConfirm(undefined); setError(undefined); }}>{t('cancel')}</button><button className="primary" disabled={!!event} onClick={runConfirm}>{event ? t(event) + '…' : t(action[2])}</button></div>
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

// The plugin updates itself from GitHub, so the device may be ahead of the bundled copy.
function older(a: string, b: string) {
  const x = a.split('.').map(Number), y = b.split('.').map(Number);
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    const d = (x[i] || 0) - (y[i] || 0);
    if (d) return d < 0;
  }
  return false;
}
