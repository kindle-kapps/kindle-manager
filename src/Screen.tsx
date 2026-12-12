import { useT, toFailure, type Failure, type Key } from './i18n';
import { useEffect, useRef, useState } from 'react';
import { Camera, Maximize, Monitor, Pause, Play, RefreshCw, WifiOff } from 'lucide-react';
import { call, chooseSave } from './api';
import { Notice } from './ui';
import type { Mode } from './types';

export function Screen({ mode, connected, setup }: { mode: Mode; connected: boolean; setup: () => void }) {
  const t = useT();
  const [paused, setPaused] = useState(false);
  const [scale, setScale] = useState(70);
  const [frame, setFrame] = useState('');
  const [error, setError] = useState<Failure>();
  const [operation, setOperation] = useState('');
  const [message, setMessage] = useState<Key>();
  const hash = useRef<string | undefined>(undefined);

  useEffect(() => {
    hash.current = undefined;
    setFrame('');
    setError(undefined);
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
          setError(undefined);
        }
      } catch (cause) {
        failed = true;
        if (active) setError(toFailure(cause));
      }
      if (active) timer = window.setTimeout(update, failed ? 1800 : Math.max(50, 550 - (performance.now() - start)));
    }
    void update();
    return () => { active = false; window.clearTimeout(timer); };
  }, [mode, connected, paused]);

  async function perform(label: Key, operation: () => Promise<boolean>) {
    setOperation(label); setMessage(undefined); setError(undefined);
    try { if (await operation()) setMessage(label); }
    catch (cause) { setError(toFailure(cause)); }
    finally { setOperation(''); }
  }

  return <>
    <div className="page-title"><div><h1>{t('liveScreen')}</h1><p>{t('screenDescription')}</p></div></div>
    {error && <Notice error>{t.error(error)}</Notice>}
    {message && <Notice>{t(message)}</Notice>}
    <section className="card screen-card">
      <div className="screen-toolbar">
        <div className="inline"><Monitor size={18}/><strong>600 × 800</strong><span className={'tag ' + (connected && !paused ? 'enabled' : '')}><i/>{!connected ? t('noSignal') : paused ? t('paused') : t('live')}</span></div>
        <div className="inline">
          <button className="secondary" disabled={!connected || !!operation} onClick={() => void perform('refreshRequested', async () => { await call('refresh_eink', { mode }); return true; })}><RefreshCw size={16}/>{t('fullRefresh')}</button>
          <button className="secondary" disabled={!frame || !!operation} onClick={() => void perform('pngSaved', async () => {
            const destination = await chooseSave(t('screenshotFilename'), 'png');
            if (!destination) return false;
            await call('save_frame', { mode, destination, displayed: frame });
            return true;
          })}><Camera size={16}/>{t('savePng')}</button>
          <button className="primary" disabled={!connected} onClick={() => setPaused(!paused)}>{paused ? <Play size={16}/> : <Pause size={16}/>} {paused ? t('resume') : t('pause')}</button>
        </div>
      </div>
      <div className="screen-stage">
        {frame ? <img className="screen-image" src={frame} style={{ width: scale * 6 }} alt={t('screenshotAlt')}/>
          : <div className="empty-state"><WifiOff size={32}/><h2>{connected ? t('waitingForFrame') : t('screenNeedsWifi')}</h2><p>{connected ? t('framePending') : t('screenSshHint')}</p>{!connected && <button className="secondary" onClick={setup}>{t('connectionSetup')}</button>}</div>}
      </div>
      <div className="screen-toolbar scale"><label className="inline"><Maximize size={16}/>{t('scale')} <input type="range" min="35" max="125" value={scale} onChange={event => setScale(Number(event.target.value))}/><output>{t.percentage(scale)}</output></label></div>
    </section>
  </>;
}
