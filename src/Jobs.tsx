import { useEffect, useRef, useState } from 'react';
import { CircleCheck, CircleX, ListChecks, RotateCcw, X } from 'lucide-react';
import { call, errorText } from './api';
import type { Job, Mode } from './types';
import { Busy, Notice } from './ui';

export function Jobs({ mode, refresh, finished }: { mode: Mode; refresh: number; finished?: () => void }) {
  const [jobs, setJobs] = useState<Job[]>([]);
  const [error, setError] = useState('');
  const completed = useRef<{ mode: Mode; loaded: boolean; seen: Set<string> }>({ mode, loaded: false, seen: new Set() });
  useEffect(() => {
    let active = true;
    if (completed.current.mode !== mode) completed.current = { mode, loaded: false, seen: new Set() };
    async function read() {
      try {
        const result = await call<Job[]>('list_jobs', { mode });
        if (!active) return;
        const done = result.filter(job => job.state !== 'queued' && job.state !== 'running').map(job => job.id);
        const remembered = completed.current;
        if (remembered.loaded && done.some(id => !remembered.seen.has(id))) finished?.();
        completed.current = { mode, loaded: true, seen: new Set(done) };
        setJobs(result);
      } catch (cause) { if (active) setError(errorText(cause)); }
    }
    void read();
    const timer = window.setInterval(read, 500);
    return () => { active = false; window.clearInterval(timer); };
  }, [mode, refresh, finished]);
  function run(command: string, id: string) {
    call(command, { id }).catch(cause => setError(errorText(cause)));
  }
  if (!jobs.length && !error) return null;
  return <section className="card card-body jobs">
    <h2 className="inline"><ListChecks size={19}/>Transferencias y trabajos</h2>
    {error && <Notice error>{error}</Notice>}
    {jobs.slice(0, 7).map(job => <div className="job" key={job.id}>
      <div className="job-state">{job.state === 'done' ? <CircleCheck size={19}/> : job.state === 'failed' || job.state === 'cancelled' ? <CircleX size={19}/> : <Busy label=""/>}</div>
      <div className="job-detail"><strong>{job.label}</strong><small>{job.detail}</small>{job.total > 0 && <progress aria-label={'Progreso de ' + job.label} value={job.done} max={job.total}/>}</div>
      <div>{job.total > 0 && <small>{Math.min(100, Math.round(job.done / job.total * 100))}%</small>}</div>
      {job.state === 'failed' || job.state === 'cancelled' ? <button className="icon-btn" onClick={() => run('retry_job', job.id)} aria-label="Reintentar trabajo" title="Reintentar"><RotateCcw size={17}/></button>
        : job.state !== 'done' ? <button className="icon-btn" onClick={() => run('cancel_job', job.id)} aria-label="Cancelar trabajo" title="Cancelar"><X size={18}/></button> : null}
    </div>)}
  </section>;
}
