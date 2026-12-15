import { useState, useEffect, useRef } from 'react';
import { Activity, Clipboard, Download, Gamepad2, MonitorUp, Settings2, RefreshCw, ChevronRight, LayoutGrid } from 'lucide-react';
import { call } from './api';
import { useT, toFailure } from './i18n';
import { Modal, Notice, Busy } from './ui';
import type { Mode, Status } from './types';
import './kapps.css';

type Package = {id:string; name_en:string; description:string; description_en:string; version:string; installed?:string; preview?:string};
type Stats = {cpu:number;ram:number;disk:number;processes:number;uptime:number};
function older(a:string,b:string) {
  return a.localeCompare(b,'en',{numeric:true})<0;
}
const updates=(p:Package)=>!!p.installed && older(p.installed,p.version);
const tabs=['kmPC','kmShop','kmConfig'] as const;
const filters=['kmAll','kmInstalled','kmUpdates'] as const;
const options={interval:30,status:'',columns:3,versions:false,language:'auto',sort:'default',delay:10,rotate:false};
const storage='km-options-v1';

export function KApps({mode,status,visible,setup,onActive}:{onActive:(active:boolean)=>void;mode:Mode;status:Status;visible:boolean;setup:()=>void}) {
  const t=useT(), es=t.locale==='es-ES', sim=mode==='simulator', linked=sim||status.ssh, connected=linked||status.usb;
  const [tab,setTab]=useState(0),[filter,setFilter]=useState(0),[search,setSearch]=useState('');
  const [apps,setApps]=useState<Package[]>([]),[detail,setDetail]=useState<Package>(),[removing,setRemoving]=useState(false);
  const [busy,setBusy]=useState(''),[error,setError]=useState(''),[info,setInfo]=useState('');
  const [prefs,setPrefs]=useState<typeof options>(()=>{try{return {...options,...JSON.parse(localStorage.getItem(storage+mode)||'{}')}}catch{return options}});
  const [stats,setStats]=useState<Stats>(),[monitor,setMonitor]=useState(false),[remote,setRemote]=useState(false),[dry,setDry]=useState(true);
  const [last,setLast]=useState(''),[text,setText]=useState(''),[refresh,setRefresh]=useState(0);
  const [stream,setStream]=useState<MediaStream>(),[picture,setPicture]=useState('');
  const cancel=useRef(false),pending=useRef(Promise.resolve()),frame=useRef(Promise.resolve()),mounted=useRef(true);
  const liveConnection=useRef(linked);
  liveConnection.current=linked;
  const [loading,setLoading]=useState(false);
  const request=<T,>(op:string,args:object={})=>call<T>('companion',{mode,request:{op,...args}});
  const fail=(e:unknown)=>setError(t.error(toFailure(e)));
  const change=(patch:Partial<typeof options>)=>{const next={...prefs,...patch};setPrefs(next);localStorage.setItem(storage+mode,JSON.stringify(next))};
  const description=(p:Package)=>es?p.description:p.description_en;
  const active=monitor||remote||!!stream;
  useEffect(()=>{onActive(active);return()=>onActive(false)},[active,onActive]);
  const launcher=apps.find(p=>p.id==='kapps');
  const ready=(id:string)=>apps.some(p=>p.id===id && p.installed && !updates(p));
  const filtered=apps.filter(p=>(filter===0||(filter===1?p.installed:updates(p))) && (p.name_en+' '+description(p)).toLowerCase().includes(search.trim().toLowerCase()));
  useEffect(()=>{mounted.current=true;return()=>{mounted.current=false;cancel.current=true}},[]);
  useEffect(()=>{
    if(!visible)return;
    let live=true;
    setLoading(true);
    call<Package[]>('catalog',{mode,connected}).then(list=>{if(live)setApps(list)}).catch(e=>{if(live)fail(e)}).finally(()=>{if(live)setLoading(false)});
    return()=>{live=false};
  },[visible,connected,refresh,mode]);
  useEffect(()=>{if(!linked){setMonitor(false);setRemote(false);setStream(undefined)}},[linked]);
  useEffect(()=>{
    if(!monitor)return;
    let live=true,timer=0;
    async function tick(){
      try {
        const sample=await request<Stats>('dashboard',{interval:prefs.interval,status:prefs.status});
        if(live){setStats(sample);timer=window.setTimeout(tick,prefs.interval*1000)}
      }catch(e){if(live){fail(e);setMonitor(false)}}
    }
    void tick();
    return()=>{live=false;clearTimeout(timer)};
  },[monitor,prefs.interval,prefs.status]);
  useEffect(()=>{
    if(!remote)return;
    let live=true,timer=0;
    const run=async(start=false)=>{
      if(!live)return;
      try{
        if(start)await request('start');
        if(!live)return;
        const key=await request<string|null>('poll',{dry});
        if(live){if(key)setLast(key+' · '+new Date().toLocaleTimeString());timer=window.setTimeout(()=>{pending.current=run()},400)}
      }catch(e){if(live){fail(e);setRemote(false)}}
    };
    pending.current=pending.current.then(()=>run(true));
    return()=>{live=false;clearTimeout(timer);pending.current=pending.current.then(()=>request<void>('stop')).catch(()=>{})};
  },[remote,dry]);
  async function share(){
    setError('');
    try{
      const media=await navigator.mediaDevices.getDisplayMedia({video:{frameRate:1},audio:false});
      if(!mounted.current || !liveConnection.current){media.getTracks().forEach(tr=>tr.stop());return}
      setStream(media);
    }catch{setError(t('kmShareError'))}
  }
  useEffect(()=>{
    if(!stream)return;
    const video=document.createElement('video'),canvas=document.createElement('canvas');
    canvas.width=600;canvas.height=800;
    const ctx=canvas.getContext('2d',{willReadFrequently:true})!;
    let live=true,timer=0,prev='';
    video.muted=true;video.srcObject=stream;
    const end=()=>setStream(undefined);
    stream.getVideoTracks()[0].onended=end;
    async function draw(){
      if(!live)return;
      try{
        const w=prefs.rotate?800:600,h=prefs.rotate?600:800;
        const scale=Math.min(w/video.videoWidth,h/video.videoHeight);
        ctx.save();ctx.fillStyle='white';ctx.fillRect(0,0,600,800);
        ctx.translate(300,400);if(prefs.rotate)ctx.rotate(Math.PI/2);
        ctx.scale(scale,scale);ctx.drawImage(video,-video.videoWidth/2,-video.videoHeight/2);ctx.restore();
        const pixels=ctx.getImageData(0,0,600,800),d=pixels.data;
        for(let i=0;i<d.length;i+=4)d[i]=d[i+1]=d[i+2]=Math.round((d[i]*.299+d[i+1]*.587+d[i+2]*.114)/17)*17;
        ctx.putImageData(pixels,0,0);
        const png=canvas.toDataURL();
        if(prev!==png){await request('frame',{png:png.split(',')[1]});prev=png;if(live)setPicture(png)}
        if(live)timer=window.setTimeout(()=>{frame.current=draw()},prefs.delay*1000);
      }catch(e){if(live){fail(e);end()}}
    }
    frame.current=frame.current.then(()=>video.play()).then(draw).catch(()=>{if(live){setError(t('kmShareError'));end()}});
    return()=>{live=false;clearTimeout(timer);stream.getTracks().forEach(tr=>tr.stop());video.srcObject=null;setPicture('');
      frame.current=frame.current.then(()=>request<void>('clear_frame')).catch(fail)};
  },[stream]);
  async function perform(label:string,fn:()=>Promise<void>){
    setError('');setInfo('');setBusy(label);
    try{await fn()}catch(e){fail(e)}finally{setBusy('')}
  }
  function manage(items:Package[],remove=false){
    cancel.current=false;setDetail(undefined);setRemoving(false);
    const queue=[...items];
    if(!remove && launcher && (!launcher.installed||updates(launcher))&&!queue.includes(launcher))queue.unshift(launcher);
    void perform(t('kmShop'),async()=>{
      try{
        for(const [i,p] of queue.entries()){
          if(cancel.current) break;
          setBusy(p.name_en+' · '+(i+1)+' / '+queue.length);
          await call('manage_package',{mode,id:p.id,remove});
          setInfo(t('kmRestart'));
        }
      }finally{setRefresh(x=>x+1)}
    });
  }
  function link(id:string,screen=false){
    const app=apps.find(a=>a.id===id);
    if(!connected || !app || (screen?ready(id):app.installed))return null;
    return <button className="secondary" disabled={!!busy} onClick={()=>manage([app])}><Download size={15}/>{app.installed?t('kmUpdate'):t('kmInstall')} {app.name_en}</button>;
  }
  const action=(running:boolean,fn:()=>void,disabled=false)=><button className={running?'secondary':'primary'} disabled={!running&&(!linked||disabled)} onClick={()=>{setError('');fn()}}>{t(running?'kmStop':'kmStart')}</button>;
  const count=apps.filter(updates).length;
  return <div className="km">
    <div className="page-title"><div><h1>K-Apps</h1><p>{t('kmSubtitle')}</p></div>
      {active?<button className="secondary" onClick={()=>{setMonitor(false);setStream(undefined);setRemote(false)}}>{t('kmStopAll')}</button>:
        <button className="secondary" onClick={()=>setRefresh(n=>n+1)} disabled={loading||!!busy}><RefreshCw size={15}/>{t('kmRefresh')}</button>}</div>
    <div className="km-tabs">{tabs.map((name,i)=>{const Icon=[MonitorUp,LayoutGrid,Settings2][i];return <button key={name} aria-pressed={tab===i} onClick={()=>setTab(i)}><Icon size={17}/>{t(name)}{i===0&&active?' ●':''}{i===1&&count?' · '+count:''}</button>})}</div>
    {(!connected||(!linked&&tab===0))&&<Notice><button className="secondary" onClick={setup}>{t('connectionSetup')}</button> {t('kmWifi')}</Notice>}
    {error&&<Notice error>{error}</Notice>}{info&&<Notice>{info}</Notice>}
    {busy&&<div className="km-line"><Busy label={busy}/>{busy.includes(' / ')&&<button className="secondary" onClick={()=>cancel.current=true}>{t('kmCancel')}</button>}</div>}
    {tab===0&&<div className="km-grid">
      <section className="card card-body flow"><h2><Activity/>K-Dashboard</h2><p>{t('kmMetrics')}</p>
        {stats&&<div className="km-meters">{(['cpu','ram','disk'] as const).map(k=><div key={k}><small>{k==='disk'?t('kmDisk'):k.toUpperCase()}</small><b>{stats[k]}%</b><progress value={stats[k]} max={100}/></div>)}</div>}
        <input aria-label={t('kmStatus')} placeholder={t('kmStatus')} maxLength={100} disabled={monitor} value={prefs.status} onChange={e=>change({status:e.target.value})}/>
        <div className="km-line">{link('kapphoy')||action(monitor,()=>setMonitor(!monitor))}<select aria-label={t('kmInterval')} disabled={monitor} value={prefs.interval} onChange={e=>change({interval:+e.target.value})}>{[10,30,60,120].map(n=><option key={n} value={n}>{n} s</option>)}</select></div>
      </section>
      <section className="card card-body flow"><h2><MonitorUp/>{t('kmMirror')}</h2><p>{t('kmMirrorHelp')}</p>
        {picture&&<img className="km-frame" src={picture} alt={t('kmMirror')}/>}
        <label className="check"><input type="checkbox" disabled={!!stream} checked={prefs.rotate} onChange={e=>change({rotate:e.target.checked})}/>{t('kmRotate')}</label>
        <div className="km-line">{link('kapphoy',true)||<button className={stream?'secondary':'primary'} disabled={!linked} onClick={()=>stream?setStream(undefined):void share()}>{t(stream?'kmStop':'kmShare')}</button>}
        <select aria-label={t('kmInterval')} disabled={!!stream} value={prefs.delay} onChange={e=>change({delay:+e.target.value})}>{[3,5,10,30,60].map(n=><option key={n} value={n}>{n} s</option>)}</select></div>
      </section>
      <section className="card card-body flow"><h2><Gamepad2/>K-Remote</h2><p>{t('kmRemoteHelp')}</p>
        <label className="check"><input type="checkbox" checked={sim||dry} disabled={sim||remote} onChange={e=>setDry(e.target.checked)}/>{t('kmDry')}</label>
        <div className="km-line">{link('kappremote')||action(remote,()=>{setLast('');setRemote(!remote)})}<small>{last||(remote?t('kmListening'):'')}</small></div>
      </section>
      <section className="card card-body flow"><h2><Clipboard/>K-Clipboard</h2><p>{t('kmClipHelp')}</p>
        <textarea value={text} aria-label="K-Clipboard" rows={3} onChange={e=>setText(e.target.value)}/>
        <div className="km-line">{link('kappclipboard')||<><button className="primary" disabled={!linked||!!busy||!text||new TextEncoder().encode(text).length>32768} onClick={()=>void perform('K-Clipboard',async()=>{await request('send',{text});setInfo(t('kmSent'))})}>{t('kmSend')}</button>
        <button className="secondary" disabled={!linked||!!busy} onClick={()=>void perform('K-Clipboard',async()=>setText(await request<string>('receive')))}>{t('kmReceive')}</button>
        <button className="secondary" disabled={!text} onClick={()=>navigator.clipboard.writeText(text).then(()=>setInfo(t('kmCopied'))).catch(fail)}>{t('kmCopy')}</button></>}</div>
      </section>
    </div>}
    {tab===1&&<>
      <div className="km-line km-tools">
        <button className="secondary" disabled={!!busy||loading} onClick={()=>void perform(t('kmOnline'),async()=>{await call('refresh_catalog');setRefresh(n=>n+1);setInfo(t('kmOnlineOk'))})}><Download size={15}/>{t('kmOnline')}</button>
        <input type="search" placeholder={t('kmSearch')} aria-label={t('kmSearch')} value={search} onChange={e=>setSearch(e.target.value)}/>
        <select value={filter} aria-label={t('kmShop')} onChange={e=>setFilter(+e.target.value)}>{filters.map((f,i)=><option key={f} value={i}>{t(f)}</option>)}</select>
        {!!count&&<button className="primary" disabled={!connected||!!busy||loading} onClick={()=>manage(apps.filter(updates))}>{t('kmUpdateAll')} · {count}</button>}
      </div>
      {loading?<Busy label={t('kmRefresh')}/>:!filtered.length?<p>{t('kmEmpty')}</p>:<div className="km-list">{filtered.map(p=><button key={p.id} className="card km-tile" onClick={()=>{setRemoving(false);setDetail(p)}}>
        {p.preview?<img loading="lazy" src={p.preview} alt=""/>:<LayoutGrid/>}
        <span><strong>{p.name_en}</strong><small className={p.installed?'km-green':''}>{!connected?'v'+p.version:updates(p)?t('kmUpdate')+' · '+p.version:p.installed?t('kmOn')+' · '+p.installed:t('kmAvailable')+' · '+p.version}</small></span><ChevronRight size={16}/>
      </button>)}</div>}
      {visible&&detail&&<Modal title={detail.name_en} close={()=>setDetail(undefined)}>
        <div className="km-detail">{detail.preview&&<img src={detail.preview} alt={detail.name_en}/>}
        <div className="flow"><p>{description(detail)}</p><small>{t('kmAvailable')} · {detail.version}</small>{detail.installed&&<small>{t('kmOn')} · {detail.installed}</small>}
        {removing?<><p>{t('kmRemoveHint')}</p><button className="secondary" onClick={()=>manage([detail],true)}>{t('kmConfirmRemove')}</button></>:<>
          {(!detail.installed||updates(detail))&&<><button className="primary" disabled={!connected||!!busy} onClick={()=>manage([detail])}>{t(detail.installed?'kmUpdate':'kmInstall')}</button>
          {detail!==launcher&&launcher&&(!launcher.installed||updates(launcher))&&<small>{t('kmDependency')}</small>}</>}
          {detail.installed&&detail.id!=='kapps'&&<button className="secondary" disabled={!connected||!!busy} onClick={()=>setRemoving(true)}>{t('kmRemove')}</button>}
        </>}</div></div></Modal>}
    </>}
    {tab===2&&<section className="card card-body flow km-config"><h2><Settings2/>{t('kmConfig')}</h2><p>{t('kmConfigHint')}</p>
      <label>{t('language')}<select value={prefs.language} onChange={e=>change({language:e.target.value})}><option value="auto">KOReader</option><option value="es">Español</option><option value="en">English</option></select></label>
      <label>{t('kmColumns')}<select value={prefs.columns} onChange={e=>change({columns:+e.target.value})}><option>3</option><option>4</option></select></label>
      <label>{t('kmOrder')}<select value={prefs.sort} onChange={e=>change({sort:e.target.value})}><option value="default">{t('kmDefault')}</option><option value="name">A – Z</option><option value="recent">{t('kmRecent')}</option></select></label>
      <label className="check"><input type="checkbox" checked={prefs.versions} onChange={e=>change({versions:e.target.checked})}/>{t('kmVersions')}</label>
      <div className="actions">{link('kapps',true)||<button className="primary" disabled={!connected||!!busy||!ready('kapps')} onClick={()=>void perform('K-Apps',async()=>{await request('configure',prefs);setInfo(t('kmConfigured'))})}>{t('kmApply')}</button>}</div>
    </section>}
  </div>
}
