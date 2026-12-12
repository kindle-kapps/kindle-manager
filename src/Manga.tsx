import { useState } from 'react';
import { BookImage, FolderOpen, Image, Layers3, Scissors, Sparkles } from 'lucide-react';
import { call, chooseFiles, chooseFolder, chooseSave, errorText } from './api';
import { Jobs } from './Jobs';
import type { MangaOptions, Mode, Sample } from './types';
import { Busy, Notice } from './ui';

const nameOf = (path: string) => path.split(/[/\\]/).pop() || path;

export function Manga({ mode, connected }: { mode: Mode; connected: boolean }) {
  const [sources, setSources] = useState<string[]>([]);
  const [options, setOptions] = useState<MangaOptions>({ split: true, trim: false });
  const [series, setSeries] = useState('');
  const [title, setTitle] = useState('');
  const [samples, setSamples] = useState<Sample[]>([]);
  const [busy, setBusy] = useState('');
  const [error, setError] = useState('');
  const [refresh, setRefresh] = useState(0);

  function select(paths: string[]) {
    if (!paths.length) return;
    setSources(paths);
    setSamples([]);
    setError('');
    setTitle(paths.length === 1 ? nameOf(paths[0]).replace(/\.(cbz|cbr|mobi)$/i, '').replace(/ - KCC$/, '') : '');
  }

  async function perform(label: string, operation: () => Promise<void>) {
    setError(''); setBusy(label);
    try { await operation(); }
    catch (cause) { setError(errorText(cause)); }
    finally { setBusy(''); }
  }

  function convert(local: boolean) {
    void perform('Preparando la cola…', async () => {
      const destination = local ? await chooseSave((title || 'Manga') + '.cbz', 'cbz') : undefined;
      if (local && !destination) return;
      await call('manga_convert', { mode, sources, options, series: series.trim() || 'Manga', title: sources.length === 1 ? title : undefined, destination });
      setRefresh(value => value + 1);
    });
  }

  return <>
    <div className="page-title"><div><h1>Manga y cómics</h1><p>Prepara tomos en escala de grises para la pantalla de 600 × 800.</p></div></div>
    {error && <Notice error>{error}</Notice>}
    <div className="subgrid">
      <section className="card card-body flow"><h2 className="inline"><BookImage size={20}/>Tomos de origen</h2>
        <p>Selecciona CBZ, CBR, MOBI de KCC o una carpeta de imágenes.</p>
        <div className="inline"><button className="secondary" disabled={!!busy} onClick={() => void perform('Seleccionando…', async () => select(await chooseFiles(['cbz', 'cbr', 'mobi'])))}><Layers3 size={17}/>Elegir archivos</button>
          <button className="secondary" disabled={!!busy} onClick={() => void perform('Seleccionando…', async () => { const path = await chooseFolder(); if (path) select([path]); })}><FolderOpen size={17}/>Elegir carpeta</button></div>
        {sources.length > 0 && <ul className="source-list">{sources.map(path => <li key={path}>{nameOf(path)}</li>)}</ul>}
        <label>Serie<input disabled={!!busy} placeholder="Nombre de la serie" value={series} onChange={event => setSeries(event.target.value)} maxLength={120}/></label>
        {sources.length === 1 && <label>Título del tomo<input disabled={!!busy} value={title} onChange={event => setTitle(event.target.value)} maxLength={160}/></label>}
      </section>
      <section className="card card-body flow"><h2 className="inline"><Scissors size={20}/>Procesado</h2>
        <label className="check"><input disabled={!!busy} type="checkbox" checked={options.split} onChange={event => { setOptions({ ...options, split: event.target.checked }); setSamples([]); }}/>Dividir páginas dobles de derecha a izquierda</label>
        <label className="check"><input disabled={!!busy} type="checkbox" checked={options.trim} onChange={event => { setOptions({ ...options, trim: event.target.checked }); setSamples([]); }}/>Recortar márgenes blancos</label>
        <p>Salida CBZ con JPEG de calidad 88. Al enviar el tomo al Kindle se guardarán los ajustes de lectura de manga.</p>
        {busy && <Busy label={busy}/>}
        <div className="inline manga-actions">
          <button className="secondary" disabled={!sources.length || !!busy} onClick={() => void perform('Cargando la vista previa…', async () => setSamples(await call<Sample[]>('manga_preview', { source: sources[0], options })))}><Image size={17}/>Vista previa</button>
          <button className="secondary" disabled={sources.length !== 1 || !!busy} onClick={() => convert(true)}>Guardar CBZ en el PC</button>
          <button className="primary" disabled={!sources.length || !!busy || !connected} onClick={() => convert(false)}><Sparkles size={17}/>Convertir y enviar</button>
        </div>
      </section>
    </div>
    {samples.length > 0 && <section className="card card-body manga-preview">
      <h2>Vista previa de {nameOf(sources[0])}</h2>
      <div className="samples">{samples.map((sample, index) => <div className="sample" key={index}>
        <figure><figcaption>Original</figcaption><img src={sample.before} alt={'Página original ' + (index + 1)}/></figure>
        <figure><figcaption>Optimizado</figcaption><div>{sample.after.map((page, n) => <img src={page} key={n} alt={'Página optimizada ' + (n + 1)}/>)}</div></figure>
      </div>)}</div>
    </section>}
    <Jobs mode={mode} refresh={refresh}/>
  </>;
}
