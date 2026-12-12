import { useEffect, useRef, useState } from 'react';
import { Camera, Maximize, Monitor, Pause, Play, RefreshCw, WifiOff } from 'lucide-react';
import { call, chooseSave, errorText } from './api';
import { Notice } from './ui';
import type { Mode } from './types';

export function Screen({ mode, connected, setup }: { mode: Mode; connected: boolean; setup: () => void }) {
  const [paused, setPaused] = useState(false);
  const [scale, setScale] = useState(70);
  const [frame, setFrame] = useState('');
  const [error, setError] = useState('');
  const [operation, setOperation] = useState('');
  const [message, setMessage] = useState('');
  const hash = useRef<string | undefined>(undefined);

  useEffect(() => {
    hash.current = undefined;
    setFrame('');
    setError('');
  }, [mode]);

  useEffect(() => {
    if (!connected || paused) return;
    let active = true;
    let timer: number;
    async function update() {
      const start = performance.now();
      let failed = false;
      try {
        const result = await call<{ hash: string; image?: string }>('live_frame', { mode, previous: hash.current });
        if (active) {
          hash.current = result.hash;
          if (result.image) setFrame(result.image);
          setError('');
        }
      } catch (cause) {
        failed = true;
        if (active) setError(errorText(cause));
      }
      if (active) timer = window.setTimeout(update, failed ? 1800 : Math.max(50, 550 - (performance.now() - start)));
    }
    void update();
    return () => { active = false; window.clearTimeout(timer); };
  }, [mode, connected, paused]);

  async function perform(label: string, operation: () => Promise<boolean>) {
    setOperation(label); setMessage(''); setError('');
    try { if (await operation()) setMessage(label); }
    catch (cause) { setError(errorText(cause)); }
    finally { setOperation(''); }
  }

  return <>
    <div className="page-title"><div><h1>Pantalla en vivo</h1><p>Ve lo que muestra la pantalla de tinta electrónica de tu Kindle.</p></div></div>
    {error && <Notice error>{error}</Notice>}
    {message && <Notice>{message}</Notice>}
    <section className="card screen-card">
      <div className="screen-toolbar">
        <div className="inline"><Monitor size={18}/><strong>600 × 800</strong><span className={'tag ' + (connected && !paused ? 'enabled' : '')}><i/>{!connected ? 'Sin señal' : paused ? 'En pausa' : 'En directo'}</span></div>
        <div className="inline">
          <button className="secondary" disabled={!connected || !!operation} onClick={() => void perform('Refresco completo solicitado.', async () => { await call('refresh_eink', { mode }); return true; })}><RefreshCw size={16}/>Refresco completo</button>
          <button className="secondary" disabled={!frame || !!operation} onClick={() => void perform('Captura PNG guardada.', async () => {
            const destination = await chooseSave('Pantalla Kindle.png', 'png');
            if (!destination) return false;
            await call('save_frame', { mode, destination, displayed: frame });
            return true;
          })}><Camera size={16}/>Captura PNG</button>
          <button className="primary" disabled={!connected} onClick={() => setPaused(!paused)}>{paused ? <Play size={16}/> : <Pause size={16}/>} {paused ? 'Reanudar' : 'Pausar'}</button>
        </div>
      </div>
      <div className="screen-stage">
        {frame ? <img className="screen-image" src={frame} style={{ width: scale * 6 }} alt="Captura de pantalla del Kindle"/>
          : <div className="empty-state"><WifiOff size={32}/><h2>{connected ? 'Esperando la primera captura' : 'El Kindle necesita wifi'}</h2><p>{connected ? 'La imagen aparecerá cuando KOReader responda.' : 'Activa el servidor SSH en KOReader para ver la pantalla.'}</p>{!connected && <button className="secondary" onClick={setup}>Asistente de conexión</button>}</div>}
      </div>
      <div className="screen-toolbar scale"><label className="inline"><Maximize size={16}/>Escala <input type="range" min="35" max="125" value={scale} onChange={event => setScale(Number(event.target.value))}/><output>{scale}%</output></label></div>
    </section>
  </>;
}
