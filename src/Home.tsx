import { useT } from './i18n';
import { BatteryMedium, BookOpen, BookPlus, Cable, Images, MonitorSmartphone, ChevronRight, Clock3, Eye, EyeOff, HardDrive, PencilLine, RefreshCw, Thermometer, Wifi } from 'lucide-react';
import { Kindle } from './Kindle';
import type { Preferences, Status } from './types';

interface Props {
  preferences: Preferences;
  status: Status;
  scanning: boolean;
  search: () => void;
  change: (preferences: Partial<Preferences>) => void;
  edit: () => void;
  openLibrary: () => void;
  openScreen: () => void;
  openManga: () => void;
  openSetup: () => void;
}

export function Home({ preferences, status, scanning, search, change, edit, openLibrary, openScreen, openManga, openSetup }: Props) {
  const t = useT();
  const connected = status.usb || status.ssh;
  const link = status.usb && status.ssh ? t('usbAndWifi') : status.usb ? 'USB' : status.ssh ? t('wifi') : t('offline');
  const used = status.total && status.free !== undefined && status.free !== null ? Math.round((1 - status.free / status.total) * 100) : undefined;
  const serial = status.serial && preferences.hide_serial ? status.serial.slice(0, 6) + ' ••••••' : status.serial;
  return <>
    <div className="page-title">
      <div><h1>{t('home')}</h1><p>{connected ? t('homeConnected') : t('homeDisconnected')}</p></div>
      <button className="secondary" onClick={search} disabled={scanning}><RefreshCw size={17} className={scanning ? 'spin' : ''}/>{scanning ? t('searching') : connected ? t('refreshStatus') : t('findKindle')}</button>
    </div>
    {connected ? <nav className="quick" aria-label={t('quickActions')}>
      <button onClick={openLibrary}><BookPlus size={20}/><span><strong>{t('addBooks')}</strong><small>{t('bookTypes')}</small></span></button>
      <button onClick={openManga}><Images size={20}/><span><strong>{t('convertManga')}</strong><small>{t('mangaDimensions')}</small></span></button>
      <button onClick={openScreen}><MonitorSmartphone size={20}/><span><strong>{t('viewScreen')}</strong><small>{t('viewScreenDescription')}</small></span></button>
    </nav> : <section className="connect-panel" aria-label={t('connectTheKindle')}>
      <Cable size={22}/>
      <div><h2>{t('kindleNotFound')}</h2>
        <ol><li><strong>{t('byCable')}</strong> {t('exitAndConnect')}</li><li><strong>{t('byWifi')}</strong> {t('openSshMenu')}</li></ol></div>
      <button className="primary" onClick={openSetup}>{t('openSetup')}</button>
    </section>}
    <div className="dashboard">
      <section className="card device-card" aria-label={t('device')}>
        <div className="artwork">
          <div className={'connection' + (connected ? ' online' : '')}><span/>{connected ? t('connectedVia', { link }) : link}</div>
          <Kindle/>
        </div>
        <div className="device-caption">
          <div><h2>{preferences.name ?? t('home')}</h2><p>{status.model ? t.model(status.model) : t('kindleWithKOReader')}</p></div>
          <button type="button" className="icon-btn" onClick={edit} aria-label={t('changeName')}><PencilLine size={17}/></button>
        </div>
        <div className="device-identifiers">
          <div><span>{t('modelCode')}</span><strong>{status.code || '—'}</strong></div>
          <div><span>{t('serialNumber')}</span><strong>{serial || '—'}{status.serial && <button type="button" className="bare icon-btn" aria-label={preferences.hide_serial ? t('showSerial') : t('hideSerial')} onClick={() => change({ hide_serial: !preferences.hide_serial })}>{preferences.hide_serial ? <Eye size={16}/> : <EyeOff size={16}/>}</button>}</strong></div>
        </div>
      </section>
      <div className="status-stack">
        <section className="card card-body" aria-label={t('deviceStatus')}>
          <h2>{t('deviceStatus')}</h2>
          <div className="health-grid">
            <div className="health"><span><BatteryMedium/> {t('battery')}</span><strong>{status.battery == null ? '—' : t.percentage(status.battery)}</strong><progress aria-label={t('battery')} value={status.battery ?? 0} max={100}/></div>
            <div className="health"><span><HardDrive/> {t('freeSpace')}</span><strong>{t.size(status.free)}</strong><progress aria-label={t('usedSpace')} value={used ?? 0} max={100}/><small>{status.total ? t('ofTotal', { size: t.size(status.total) }) : ''}</small></div>
            <div className="health compact"><span><Wifi/> {t('wifi')}</span><strong>{status.wifi === 'connected' ? t('wifiStateConnected') : status.wifi === 'disconnected' ? t('wifiStateDisconnected') : status.wifi || '—'}</strong>{status.ip && <small>{status.ip}</small>}</div>
            <div className="health compact"><span><Clock3/> {t('uptime')}</span><strong>{status.uptime == null ? '—' : t.duration(status.uptime)}</strong>{status.temperature != null && <small className="inline"><Thermometer size={14}/>{t('celsius', { value: t.number(status.temperature, { maximumFractionDigits: 2 }) })}</small>}</div>
          </div>
        </section>
        <section className="card card-body software" aria-label={t('systemAndKOReader')}>
          <h2>{t('systemAndKOReader')}</h2>
          <dl>
            <div><dt>Firmware</dt><dd>{status.firmware || '—'}</dd></div>
            <div><dt>KOReader</dt><dd>{status.koreader || (status.running ? t('running') : '—')}</dd></div>
            <div><dt>Jailbreak</dt><dd><Tag value={status.jailbreak} yes={t('active')} no={t('notDetected')} hint={t('jailbreakHint')}/></dd></div>
            <div><dt>{t('autostart')}</dt><dd><Tag value={status.autostart} yes={t('enabled')} no={t('disabled')} hint={t('autostartHint')}/></dd></div>
            <div><dt>{t('amazonBlock')}</dt><dd><Tag value={status.amazon_blocks == null ? undefined : status.amazon_blocks > 0} yes={t.plural('serverCount', status.amazon_blocks ?? 0)} no={t('disabled')} hint={t('amazonBlockHint')}/></dd></div>
            <div><dt>{t('sshServer')}</dt><dd><Tag value={status.ssh} yes={t('online')} no={t('offline')}/></dd></div>
          </dl>
        </section>
      </div>
      <section className="card card-body reading-card">
        <div className="cover">{status.reading?.cover ? <img alt="" src={status.reading.cover}/> : <BookOpen size={24}/>}</div>
        <div className="reading-copy">
          <h2>{t('nowReading')}</h2>
          <strong>{status.reading?.title || t('noRecentReading')}</strong>
          {status.reading?.author && <span>{status.reading.author}</span>}
        </div>
        {status.reading?.progress != null && <div className="reading-progress"><span>{t('percentRead', { progress: t.percentage(status.reading.progress) })}</span><progress aria-label={t('readingProgress')} value={status.reading.progress} max={100}/></div>}
        <button className="secondary reading-link" onClick={openLibrary}>{t('goToLibrary')} <ChevronRight size={16}/></button>
      </section>
    </div>
  </>;
}

function Tag({ value, yes, no, hint }: {value?: boolean; yes: string; no: string; hint?: string}) {
  const t = useT();
  if (value == null) return <span className="unknown" title={t('checkViaWifi')}>{t('unchecked')}</span>;
  return <span className={'tag' + (value ? ' enabled' : '')} title={hint}><i/>{value ? yes : no}</span>;
}
