import { useT, toFailure, type Failure } from './i18n';
import { useEffect, useRef, useState } from 'react';
import { CircleCheck, CircleX, ListChecks, RotateCcw, X } from 'lucide-react';
import { call } from './api';
import type { Job, JobLabel, JobProgress, Mode } from './types';
import { Busy, Notice } from './ui';

function jobLabel(label: JobLabel, t: ReturnType<typeof useT>) {
  switch (label.kind) {
    case 'library_deletion': return t('jobLibraryDeletion');
    case 'save_settings': return t('jobSaveSettings');
    case 'restore_settings': return t('jobRestoreSettings');
    case 'upload_patches': return t('uploadPatches');
    case 'upload_fonts': return t('uploadFonts');
    case 'restart_kindle': return t('restartKindle');
    case 'restart_reader': return t('restartKOReader');
    case 'restore_zip': return t('jobRestoreZip');
    case 'backup': return t('jobBackup');
    case 'export_notes': return t('jobExportNotes');
    case 'install_store': return t('jobInstallStore');
    case 'upload': return t('jobUpload', { folder: label.folder });
    case 'manga': return t('jobManga', { title: label.title });
  }
}

function jobProgress(detail: JobProgress, t: ReturnType<typeof useT>) {
  switch (detail.kind) {
    case 'file': return detail.name;
    case 'backing_up': return t('jobBackingUp', { name: detail.name });
    case 'deleting': return t('jobDeleting', { name: detail.name });
    case 'reading': return t('jobReading', { name: detail.name });
    case 'transferring': return t('jobTransferring', { name: detail.name, done: Math.floor(detail.done / 1024), total: Math.floor(detail.total / 1024) });
    case 'optimizing_page': return t('jobOptimizingPage', { page: detail.page, total: detail.total });
    case 'copying_manga': return t('jobCopyingManga', { title: detail.title });
    case 'waiting_for_reader': return t('jobWaitingForReader');
    case 'validating': return t('jobValidating', { path: detail.path });
    case 'restoring': return t('jobRestoring', { path: detail.path });
  }
}

const stateDetail = { queued: 'jobWaiting', running: 'jobWaiting', done: 'jobDone', cancelled: 'jobCancelled', failed: 'error_job_interrupted' } as const;

export function Jobs({ mode, refresh, finished }: { mode: Mode; refresh: number; finished?: () => void }) {
  const t = useT();
  const [jobs, setJobs] = useState<Job[]>([]);
  const [error, setError] = useState<Failure>();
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
      } catch (cause) { if (active) setError(toFailure(cause)); }
    }
    void read();
    const timer = window.setInterval(read, 500);
    return () => { active = false; window.clearInterval(timer); };
  }, [mode, refresh, finished]);
  function run(command: string, id: string) {
    call(command, { id }).catch(cause => setError(toFailure(cause)));
  }
  if (!jobs.length && !error) return null;
  return <section className="card card-body jobs">
    <h2 className="inline"><ListChecks size={19}/>{t('jobs')}</h2>
    {error && <Notice error>{t.error(error)}</Notice>}
    {jobs.slice(0, 7).map(job => {
      const label = jobLabel(job.label, t);
      const detail = job.error ? t.error(job.error) : job.detail ? jobProgress(job.detail, t) : t(stateDetail[job.state]);
      return <div className="job" key={job.id}>
      <div className="job-state">{job.state === 'done' ? <CircleCheck size={19}/> : job.state === 'failed' || job.state === 'cancelled' ? <CircleX size={19}/> : <Busy label=""/>}</div>
      <div className="job-detail"><strong>{label}</strong><small>{detail}</small>{job.total > 0 && <progress aria-label={t('jobProgress', { label })} value={job.done} max={job.total}/>}</div>
      <div>{job.total > 0 && <small>{t.percentage(Math.min(100, Math.round(job.done / job.total * 100)))}</small>}</div>
      {job.state === 'failed' || job.state === 'cancelled' ? <button className="icon-btn" onClick={() => run('retry_job', job.id)} aria-label={t('retryJob')} title={t('retry')}><RotateCcw size={17}/></button>
        : job.state !== 'done' ? <button className="icon-btn" onClick={() => run('cancel_job', job.id)} aria-label={t('cancelJob')} title={t('cancel')}><X size={18}/></button> : null}
    </div>; })}
  </section>;
}
