import { useT } from './i18n';
import { useEffect, useRef, type ReactNode } from 'react';
import { X, CircleAlert, LoaderCircle } from 'lucide-react';

export function Notice({ children, error = false }: { children: ReactNode; error?: boolean }) {
  return <div className={'notice' + (error ? ' error' : '')} role={error ? 'alert' : 'status'}><CircleAlert size={18}/><span>{children}</span></div>;
}

export function Modal({ title, children, close }: { title: string; children: ReactNode; close: () => void }) {
  const t = useT();
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const element = dialog.current;
    if (element && !element.open) element.showModal();
    return () => element?.close();
  }, []);
  return <dialog ref={dialog} onCancel={event => { event.preventDefault(); close(); }} aria-label={title}>
    <div className="dialog-head"><h2>{title}</h2><button className="icon-btn" type="button" onClick={close} aria-label={t('close')}><X size={20}/></button></div>
    {children}
  </dialog>;
}

export function Busy({ label }: { label: string }) {
  return <span className="busy"><LoaderCircle size={16} className="spin"/>{label}</span>;
}
