import { BatteryMedium, BookOpen, Cable, ChevronRight, Clock3, Eye, EyeOff, HardDrive, PencilLine, RefreshCw, Thermometer, Wifi } from 'lucide-react';
import { Kindle } from './Kindle';
import { formatSize } from './api';
import type { Preferences, Status } from './types';
import { Notice } from './ui';

interface Props {
  preferences: Preferences;
  status: Status;
  scanning: boolean;
  search: () => void;
  change: (preferences: Preferences) => void;
  edit: () => void;
  openLibrary: () => void;
  openSetup: () => void;
}

export function Home({ preferences, status, scanning, search, change, edit, openLibrary, openSetup }: Props) {
  const connected = status.usb || status.ssh;
  const link = status.usb && status.ssh ? 'USB y wifi' : status.usb ? 'USB' : status.ssh ? 'Wifi' : 'Sin conexión';
  const used = status.total && status.free !== undefined && status.free !== null ? Math.round((1 - status.free / status.total) * 100) : undefined;
  const serial = status.serial && preferences.hide_serial ? status.serial.slice(0, 6) + ' ••••••' : status.serial;
  return <>
    <div className="page-title">
      <div><h1>Mi Kindle</h1><p>Consulta el estado de tu lector y de KOReader.</p></div>
      <button className="primary" onClick={search} disabled={scanning}><RefreshCw size={17} className={scanning ? 'spin' : ''}/>{scanning ? 'Buscando…' : 'Buscar mi Kindle'}</button>
    </div>
    <div className="dashboard">
      <section className="card device-card" aria-label="Dispositivo">
        <div className="artwork">
          <div className={'connection' + (connected ? ' online' : '')}><span/>{connected ? 'Conectado · ' + link : link}</div>
          <div className="orbital"><span/><span/><span/></div>
          <Kindle/>
        </div>
        <div className="device-caption">
          <div><h2>{preferences.name}</h2><p>{status.model || 'Kindle con KOReader'}</p></div>
          <button type="button" className="icon-btn" onClick={edit} aria-label="Cambiar nombre"><PencilLine size={17}/></button>
        </div>
        <div className="device-identifiers">
          <div><span>Código de modelo</span><strong>{status.code || '—'}</strong></div>
          <div><span>Número de serie</span><strong>{serial || '—'}{status.serial && <button type="button" className="bare icon-btn" aria-label={preferences.hide_serial ? 'Mostrar número de serie' : 'Ocultar número de serie'} onClick={() => change({ ...preferences, hide_serial: !preferences.hide_serial })}>{preferences.hide_serial ? <Eye size={16}/> : <EyeOff size={16}/>}</button>}</strong></div>
        </div>
      </section>
      <div className="status-stack">
        <section className="card card-body" aria-label="Estado del dispositivo">
          <h2>Estado del dispositivo</h2>
          <div className="health-grid">
            <div className="health"><span><BatteryMedium/> Batería</span><strong>{status.battery == null ? '—' : status.battery + '%'}</strong><progress aria-label="Batería" value={status.battery ?? 0} max={100}/></div>
            <div className="health"><span><HardDrive/> Espacio libre</span><strong>{formatSize(status.free)}</strong><progress aria-label="Espacio ocupado" value={used ?? 0} max={100}/><small>{status.total ? 'de ' + formatSize(status.total) : ''}</small></div>
            <div className="health compact"><span><Wifi/> Wifi</span><strong>{status.wifi || '—'}</strong>{status.ip && <small>{status.ip}</small>}</div>
            <div className="health compact"><span><Clock3/> Tiempo encendido</span><strong>{status.uptime || '—'}</strong>{status.temperature && <small className="inline"><Thermometer size={14}/>{status.temperature}</small>}</div>
          </div>
        </section>
        <section className="card card-body software" aria-label="Sistema y KOReader">
          <h2>Sistema y KOReader</h2>
          <dl>
            <div><dt>Firmware</dt><dd>{status.firmware || '—'}</dd></div>
            <div><dt>KOReader</dt><dd>{status.koreader || (status.running ? 'En ejecución' : '—')}</dd></div>
            <div><dt>Jailbreak</dt><dd><Tag value={status.jailbreak} yes="WinterBreak" no="Sin marcador"/></dd></div>
            <div><dt>Autoarranque</dt><dd><Tag value={status.autostart} yes="Activado" no="Desactivado"/></dd></div>
            <div><dt>Bloqueo de Amazon</dt><dd><Tag value={status.amazon_blocks == null ? undefined : status.amazon_blocks > 0} yes={status.amazon_blocks + ' servidores'} no="Desactivado"/></dd></div>
            <div><dt>Servidor SSH</dt><dd><Tag value={status.ssh} yes="En línea" no="Sin conexión"/></dd></div>
          </dl>
        </section>
      </div>
      <section className="card card-body reading-card">
        <div className="cover">{status.reading?.cover ? <img alt="" src={status.reading.cover}/> : <BookOpen size={24}/>}</div>
        <div className="reading-copy">
          <h2>Leyendo ahora</h2>
          <strong>{status.reading?.title || 'Sin lectura reciente'}</strong>
          {status.reading?.author && <span>{status.reading.author}</span>}
        </div>
        {status.reading?.progress != null && <div className="reading-progress"><span>{status.reading.progress}% leído</span><progress aria-label="Progreso de lectura" value={status.reading.progress} max={100}/></div>}
        <button className="secondary reading-link" onClick={openLibrary}>Ir a la biblioteca <ChevronRight size={16}/></button>
      </section>
    </div>
    {!connected && <div className="connect-tip"><Notice>No veo el Kindle por USB. Si KOReader está abierto, sal desde el menú y vuelve a conectar el cable. Para usar wifi, activa el servidor SSH en KOReader.</Notice><button className="secondary" onClick={openSetup}><Cable size={17}/>Configurar conexión</button></div>}
  </>;
}

function Tag({ value, yes, no }: {value?: boolean; yes: string; no: string}) {
  if (value == null) return <>—</>;
  return <span className={'tag' + (value ? ' enabled' : '')}><i/>{value ? yes : no}</span>;
}
