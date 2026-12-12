import { useT, toFailure, type Failure, type Key } from './i18n';
import { useState } from 'react';
import { BookImage, FolderOpen, Image, Layers3, Scissors, Sparkles } from 'lucide-react';
import { call, chooseFiles, chooseFolder, chooseSave } from './api';
import { Jobs } from './Jobs';
import type { MangaOptions, Mode, Sample } from './types';
import { Busy, Notice } from './ui';

const nameOf = (path: string) => path.split(/[/\\]/).pop() || path;

export function Manga({ mode, connected }: { mode: Mode; connected: boolean }) {
  const t = useT();
  const [sources, setSources] = useState<string[]>([]);
  const [options, setOptions] = useState<MangaOptions>({ split: true, trim: false });
  const [series, setSeries] = useState('');
  const [title, setTitle] = useState('');
  const [samples, setSamples] = useState<Sample[]>([]);
  const [busy, setBusy] = useState<Key>();
  const [error, setError] = useState<Failure>();
  const [refresh, setRefresh] = useState(0);

  function select(paths: string[]) {
    if (!paths.length) return;
    setSources(paths);
    setSamples([]);
    setError(undefined);
    setTitle(paths.length === 1 ? nameOf(paths[0]).replace(/\.(cbz|cbr|mobi)$/i, '').replace(/ - KCC$/, '') : '');
  }

  async function perform(label: Key, operation: () => Promise<void>) {
    setError(undefined); setBusy(label);
    try { await operation(); }
    catch (cause) { setError(toFailure(cause)); }
    finally { setBusy(undefined); }
  }

  function convert(local: boolean) {
    void perform('queueing', async () => {
      const destination = local ? await chooseSave((title || 'Manga') + '.cbz', 'cbz') : undefined;
      if (local && !destination) return;
      await call('manga_convert', { mode, sources, options, series: series.trim() || 'Manga', title: sources.length === 1 ? title : undefined, destination });
      setRefresh(value => value + 1);
    });
  }

  return <>
    <div className="page-title"><div><h1>{t('manga')}</h1><p>{t('mangaDescription')}</p></div></div>
    {error && <Notice error>{t.error(error)}</Notice>}
    <div className="subgrid">
      <section className="card card-body flow"><h2 className="inline"><BookImage size={20}/>{t('sourceVolumes')}</h2>
        <p>{t('mangaSourceHint')}</p>
        <div className="inline"><button className="secondary" disabled={!!busy} onClick={() => void perform('selecting', async () => select(await chooseFiles(['cbz', 'cbr', 'mobi'], t('compatibleFiles'))))}><Layers3 size={17}/>{t('chooseFiles')}</button>
          <button className="secondary" disabled={!!busy} onClick={() => void perform('selecting', async () => { const path = await chooseFolder(); if (path) select([path]); })}><FolderOpen size={17}/>{t('chooseFolder')}</button></div>
        {sources.length > 0 && <ul className="source-list">{sources.map(path => <li key={path}>{nameOf(path)}</li>)}</ul>}
        <label>{t('series')}<input disabled={!!busy} placeholder={t('seriesName')} value={series} onChange={event => setSeries(event.target.value)} maxLength={120}/></label>
        {sources.length === 1 && <label>{t('volumeTitle')}<input disabled={!!busy} value={title} onChange={event => setTitle(event.target.value)} maxLength={160}/></label>}
      </section>
      <section className="card card-body flow"><h2 className="inline"><Scissors size={20}/>{t('processing')}</h2>
        <label className="check"><input disabled={!!busy} type="checkbox" checked={options.split} onChange={event => { setOptions({ ...options, split: event.target.checked }); setSamples([]); }}/>{t('splitSpreads')}</label>
        <label className="check"><input disabled={!!busy} type="checkbox" checked={options.trim} onChange={event => { setOptions({ ...options, trim: event.target.checked }); setSamples([]); }}/>{t('trimMargins')}</label>
        <p>{t('mangaOutputHint')}</p>
        {busy && <Busy label={t(busy)}/>}
        <div className="inline manga-actions">
          <button className="secondary" disabled={!sources.length || !!busy} onClick={() => void perform('loadingPreview', async () => setSamples(await call<Sample[]>('manga_preview', { source: sources[0], options })))}><Image size={17}/>{t('preview')}</button>
          <button className="secondary" disabled={sources.length !== 1 || !!busy} onClick={() => convert(true)}>{t('saveCbz')}</button>
          <button className="primary" disabled={!sources.length || !!busy || !connected} onClick={() => convert(false)}><Sparkles size={17}/>{t('convertAndSend')}</button>
        </div>
      </section>
    </div>
    {samples.length > 0 && <section className="card card-body manga-preview">
      <h2>{t('mangaPreview', { name: nameOf(sources[0]) })}</h2>
      <div className="samples">{samples.map((sample, index) => <div className="sample" key={index}>
        <figure><figcaption>{t('original')}</figcaption><img src={sample.before} alt={t('originalPage', { page: index + 1 })}/></figure>
        <figure><figcaption>{t('optimized')}</figcaption><div>{sample.after.map((page, n) => <img src={page} key={n} alt={t('optimizedPage', { page: n + 1 })}/>)}</div></figure>
      </div>)}</div>
    </section>}
    <Jobs mode={mode} refresh={refresh}/>
  </>;
}
