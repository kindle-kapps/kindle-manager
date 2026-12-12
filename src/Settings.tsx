import { useT, toFailure, type Failure, type Key } from './i18n';
import { useCallback, useEffect, useState } from 'react';
import { BookOpen, Clock3, FileCode2, Hand, Moon, PanelsTopLeft, RotateCcw, Save, Settings2, Type, UploadCloud } from 'lucide-react';
import { call, chooseFiles } from './api';
import { Jobs } from './Jobs';
import type { Change, Mode, SettingValue, Values } from './types';
import { Busy, Modal, Notice } from './ui';

const fields: Record<string, Key> = {
  night_mode: 'nightMode',
  cre_font: 'defaultFont',
  page_turns_tap_zones: 'tapZones',
  full_refresh_count: 'fullRefreshEvery',
  night_full_refresh_count: 'nightFullRefresh',
  screensaver_type: 'sleepContent',
  screensaver_show_message: 'showSleepMessage',
  screensaver_img_background: 'imageBackground',
};

const footer: Record<string, Key> = {
  time: 'timeOfDay', battery: 'battery', pages_left: 'chapterPagesLeft', chapter_time_to_read: 'chapterTimeLeft',
  book_time_to_read: 'bookTimeLeft', page_progress: 'pagesRead', percentage: 'percentage', wifi_status: 'wifi',
  book_title: 'title', book_chapter: 'chapter', all_at_once: 'showAllAtOnce', hide_empty_generators: 'hideEmptyItems',
};
const gestures: Record<string, Key> = {
  one_finger_swipe_right_edge_up: 'swipeRightUp',
  one_finger_swipe_right_edge_down: 'swipeRightDown',
  one_finger_swipe_left_edge_up: 'swipeLeftUp',
  one_finger_swipe_left_edge_down: 'swipeLeftDown',
};
const actions: Record<string, Key> = { '': 'noAction', increase_font: 'increaseFont', decrease_font: 'decreaseFont', next_page: 'nextPage', prev_page: 'previousPage', toggle_night_mode: 'toggleDarkMode', show_menu: 'openMenu', full_refresh: 'fullRefresh', toggle_wifi: 'toggleWifi' };
const zones: Record<string, Key> = { default: 'default', left_right: 'leftRight', top_bottom: 'topBottom', bottom_top: 'bottomTop' };
const savers: Record<string, Key> = { cover: 'cover', document_cover: 'documentCover', random_image: 'randomImage', image_file: 'chosenImage', readingprogress: 'readingProgress', message: 'message', disable: 'sleepDisabled' };
const backgrounds: Record<string, Key> = { none: 'noBackground', white: 'white', black: 'black' };
const tabs = [
  { title: 'readingSettings', icon: BookOpen }, { title: 'statusBar', icon: PanelsTopLeft }, { title: 'gestures', icon: Hand },
  { title: 'sleepScreen', icon: Moon }, { title: 'fonts', icon: Type }, { title: 'patches', icon: FileCode2 }, { title: 'backups', icon: Clock3 },
] as const;
type Tab = typeof tabs[number]['title'];
interface Backup { id: string; files: string[] }
interface Asset { name: string; enabled: boolean }

function field(key: string, t: ReturnType<typeof useT>) {
  const [group, id] = key.split('.');
  const labels = group === 'footer' ? footer : group === 'gesture' ? gestures : fields;
  const name = id ?? group;
  return Object.hasOwn(labels, name) ? t(labels[name]) : key.replace(/^gesture\./, '').replaceAll('_', ' ');
}
function valueName(key: string, value: SettingValue, t: ReturnType<typeof useT>) {
  if (value === null) return t('koreaderValue');
  if (typeof value === 'boolean') return t(value ? 'enabled' : 'disabled');
  if (typeof value === 'number') return t.number(value);
  const options = key === 'page_turns_tap_zones' ? zones : key === 'screensaver_type' ? savers : key === 'screensaver_img_background' ? backgrounds : key.startsWith('gesture.') ? actions : {};
  return Object.hasOwn(options, value) ? t((options as Record<string, Key>)[value]) : value;
}

function backupDate(id: string) {
  const parts = /^(\d{4})(\d{2})(\d{2})-(\d{2})(\d{2})(\d{2})/.exec(id);
  if (!parts) return;
  const [, year, month, day, hour, minute, second] = parts;
  const date = new Date(Number(year), Number(month) - 1, Number(day), Number(hour), Number(minute), Number(second));
  return Number.isNaN(date.getTime()) ? undefined : date;
}

export function Settings({ mode, connected, ssh, setup }: { mode: Mode; connected: boolean; ssh: boolean; setup: () => void }) {
  const t = useT();
  const [tab, setTab] = useState<Tab>('readingSettings');
  const [values, setValues] = useState<Values>({});
  const [changes, setChanges] = useState<Values>({});
  const [diff, setDiff] = useState<Change[]>();
  const [assets, setAssets] = useState<Asset[]>([]);
  const [backups, setBackups] = useState<Backup[]>([]);
  const [restoring, setRestoring] = useState<Backup>();
  const [busy, setBusy] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<Failure>();
  const [refresh, setRefresh] = useState(0);
  const [taskRefresh, setTaskRefresh] = useState(0);
  const finished = useCallback(() => setRefresh(previous => previous + 1), []);

  useEffect(() => {
    if (!connected) return;
    let active = true;
    setLoading(true);
    setError(undefined);
    let result: Promise<unknown>;
    if (tab === 'fonts' || tab === 'patches') {
      result = call<Asset[]>('list_assets', { mode, patches: tab === 'patches' }).then(items => { if (active) setAssets(items); });
    } else if (tab === 'backups') {
      result = call<Backup[]>('setting_backups', { mode }).then(items => { if (active) setBackups(items); });
    } else {
      result = call<Values>('read_settings', { mode }).then(next => { if (active) setValues(next); });
    }
    result.catch(cause => { if (active) setError(toFailure(cause)); }).finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [mode, tab, connected, refresh]);
  useEffect(() => { setChanges({}); setValues({}); setAssets([]); setBackups([]); }, [mode]);

  function write(key: string, value: SettingValue) {
    setChanges(previous => { const next = { ...previous }; if (values[key] === value) delete next[key]; else next[key] = value; return next; });
  }
  const current = (key: string) => changes[key] ?? values[key];
  const check = (key: string) => <label key={key} className="check"><input type="checkbox" checked={current(key) === true} onChange={event => write(key, event.target.checked)}/>{field(key, t)}</label>;
  function select(key: string, options: Record<string, Key>) {
    const value = current(key) == null ? '__default' : String(current(key));
    return <label key={key}>{field(key, t)}<select value={value} onChange={event => write(key, event.target.value)}>
      {value === '__default' && <option value="__default" disabled>{t('koreaderValue')}</option>}
      {value !== '__default' && !Object.hasOwn(options, value) && <option value={value}>{value}</option>}
      {Object.entries(options).map(([id, label]) => <option value={id} key={id}>{t(label)}</option>)}
    </select></label>;
  }
  async function perform(task: () => Promise<void>) {
    setBusy(true); setError(undefined);
    try { await task(); } catch (cause) { setError(toFailure(cause)); }
    finally { setBusy(false); }
  }
  const assist = <button className="secondary" onClick={setup}>{t('connectionSetup')}</button>;
  const footerPreview: Record<string, string> = {
    time: t.date(new Date(2000, 0, 1, 20, 15), { hour: 'numeric', minute: '2-digit' }),
    battery: t.percentage(78), page_progress: t.number(18) + ' / ' + t.number(28), percentage: t.percentage(64),
    wifi_status: t('wifi'), book_chapter: t('chapterNumber', { number: 2 }), book_title: 'Terra Nova',
    pages_left: t('abbreviatedPages', { count: 10 }), chapter_time_to_read: t.duration(480), book_time_to_read: t.duration(4320),
  };
  const canWrite = mode === 'simulator' || ssh;

  return <>
    <div className="page-title"><div><h1>{t('koreaderSettings')}</h1><p>{t('settingsDescription')}</p></div>
      <button className="primary" disabled={!canWrite || !Object.keys(changes).length || busy} onClick={() => void perform(async () => setDiff(await call<Change[]>('preview_settings', { mode, changes })))}><Save size={17}/>{t('reviewChanges')}</button></div>
    {!diff && !restoring && error && <Notice error>{t.error(error)}</Notice>}
    {!connected ? <section className="card empty-state"><Settings2 size={32}/><h2>{t('connectYourKindle')}</h2>{assist}</section>
      : <section className="card settings-card">
        <div className="tabs" aria-label={t('settingsSections')}>{tabs.map(({ title, icon: Icon }) => <button key={title} aria-pressed={tab === title} onClick={() => setTab(title)}><Icon size={16}/>{t(title)}</button>)}</div>
        <div className="card-body flow">
          {!canWrite && ['readingSettings', 'statusBar', 'gestures', 'sleepScreen', 'backups'].includes(tab) && <Notice>{t('settingsSshHint')}</Notice>}
          {loading && <Busy label={t('readingKOReader')}/>}
          <fieldset disabled={loading || busy} className="settings-fields flow">
            {tab === 'readingSettings' && <>
              {check('night_mode')}
              <label>{t('defaultFont')}<input value={String(current('cre_font') || '')} onChange={event => write('cre_font', event.target.value)} placeholder={t('fontName')}/></label>
              {select('page_turns_tap_zones', zones)}
              {['full_refresh_count', 'night_full_refresh_count'].map(key => <label key={key}>{field(key, t)}<input type="number" min={0} max={200} value={current(key) == null ? '' : Number(current(key))} onChange={event => { if (event.target.value) write(key, Number(event.target.value)); }}/></label>)}
            </>}
            {tab === 'statusBar' && <>
              <div className="footer-preview"><span>{t('chapterNumber', { number: 2 })}</span><div>{Object.keys(footer).filter(key => current('footer.' + key)).map(key => <span key={key}>{footerPreview[key]}</span>)}</div></div>
              <div className="checkbox-grid">{Object.keys(footer).map(key => check('footer.' + key))}</div>
            </>}
            {tab === 'gestures' && <>{[...new Set([...Object.keys(gestures).map(key => 'gesture.' + key), ...Object.keys(values).filter(key => key.startsWith('gesture.'))])].map(key => select(key, actions))}</>}
            {tab === 'sleepScreen' && <>{select('screensaver_type', savers)}{check('screensaver_show_message')}{select('screensaver_img_background', backgrounds)}</>}
            {(tab === 'fonts' || tab === 'patches') && <><div className="inline"><button className="primary" onClick={() => void perform(async () => {
              const patches = tab === 'patches';
              const paths = await chooseFiles(patches ? ['lua'] : ['ttf', 'otf'], t('compatibleFiles'));
              if (!paths.length) return;
              if (patches && !window.confirm(t('confirmPatches'))) return;
              await call('upload_asset', { mode, paths, patches }); setTaskRefresh(value => value + 1);
            })}><UploadCloud size={17}/>{tab === 'patches' ? t('uploadPatches') : t('uploadFonts')}</button></div>
              {tab === 'patches' && <p>{t('patchActivationHint')}</p>}
              {!assets.length && !loading && <p>{t('folderIsEmpty')}</p>}
              {assets.map(asset => <div className="asset-row" key={asset.name}><span>{asset.name}</span>{tab === 'patches' && <button className="secondary" onClick={() => void perform(async () => { await call('toggle_patch', { mode, name: asset.name }); finished(); })}>{asset.enabled ? t('disable') : t('enable')}</button>}</div>)}
            </>}
            {tab === 'backups' && <>{!backups.length && !loading && <p>{t('settingsBackupsHint')}</p>}
              {backups.map(copy => {
                const date = backupDate(copy.id);
                return <div className="asset-row" key={copy.id}><div><strong>{date ? t.date(date, { day: '2-digit', month: '2-digit', year: 'numeric' }) + ' · ' + t.date(date, { timeStyle: 'medium' }) : copy.id}</strong><small>{copy.files.join(', ')}</small></div>
                  <button className="secondary" disabled={!canWrite} onClick={() => { setError(undefined); setRestoring(copy); }}><RotateCcw size={16}/>{t('restore')}</button></div>;
              })}</>}
          </fieldset>
        </div>
      </section>}
    <Jobs mode={mode} refresh={taskRefresh} finished={finished}/>
    {diff && <Modal title={t('changeSummary')} close={() => { if (!busy) { setDiff(undefined); setError(undefined); } }}>
      {diff.length ? <><div className="change-list">{diff.map(change => <div className="asset-row" key={change.key}><strong>{field(change.key, t)}</strong><span>{valueName(change.key, change.before, t)} → {valueName(change.key, change.after, t)}</span></div>)}</div>
        <Notice>{t('settingsRestartWarning')}</Notice></> : <p>{t('noChanges')}</p>}
      {error && <Notice error>{t.error(error)}</Notice>}
      <div className="actions"><button className="secondary" disabled={busy} onClick={() => setDiff(undefined)}>{t('close')}</button><button className="primary" disabled={busy || !diff.length} onClick={() => void perform(async () => {
        await call('apply_settings', { mode, changes, expected: Object.fromEntries(diff.map(change => [change.key, change.before])), confirmed: true });
        setTaskRefresh(value => value + 1); setDiff(undefined); setChanges({});
      })}>{t('saveAndRestart')}</button></div>
    </Modal>}
    {restoring && <Modal title={t('restoreSettingsBackup')} close={() => { if (!busy) setRestoring(undefined); }}>
      <p>{t('restoreSettingsWarning')}</p>
      {error && <Notice error>{t.error(error)}</Notice>}
      <div className="actions"><button className="secondary" disabled={busy} onClick={() => setRestoring(undefined)}>{t('cancel')}</button><button className="primary" disabled={busy} onClick={() => void perform(async () => {
        await call('restore_settings', { mode, id: restoring.id, confirmed: true });
        setTaskRefresh(value => value + 1); setRestoring(undefined); setChanges({});
      })}>{t('restoreAndRestart')}</button></div>
    </Modal>}
  </>;
}
