import { useId } from 'react';

export function Kindle() {
  const id = useId();
  return <svg viewBox="0 0 115 162" role="img" aria-label="Ilustración del Kindle de octava generación, con una pantalla de tinta electrónica" className="kindle">
    <defs>
      <linearGradient id={id + 'body'} x2="1" y2="1"><stop stopColor="#383d37"/><stop offset="1" stopColor="#161815"/></linearGradient>
      <linearGradient id={id + 'screen'} x2="0" y2="1"><stop stopColor="#d6d8bc"/><stop offset="1" stopColor="#a5a78c"/></linearGradient>
      <clipPath id={id + 'clip'}><rect x="12" y="12" width="91" height="121.33" rx="1.5"/></clipPath>
      <pattern id={id + 'lines'} width="2" height="2" patternUnits="userSpaceOnUse"><path d="M0 1h2" stroke="#1b2418" strokeOpacity=".09" strokeWidth=".2"/></pattern>
    </defs>
    <rect x="50" y="159" width="12" height="2" rx="1" fill="#121511"/>
    <rect x=".5" y=".5" width="114" height="159" rx="8" fill={'url(#' + id + 'body)'} stroke="#52584b"/>
    <rect x="4" y="4" width="107" height="152" rx="5.6" fill="none" stroke="#171b15" strokeWidth=".55"/>
    <rect x="11" y="11" width="93" height="123.33" rx="2" fill="#10120f"/>
    <g clipPath={'url(#' + id + 'clip)'}>
      <rect x="12" y="12" width="91" height="121.33" fill={'url(#' + id + 'screen)'}/>
      <circle cx="78" cy="47" r="13" fill="#e2e1c5"/>
      <path d="M8 105 27 81 39 85 60 59 72 69 84 78 106 64V137H8Z" fill="#8d9175"/>
      <path d="m8 113 24-17 13 3 19-17 12-4 18 13 12-5v51H8Z" fill="#686f58"/>
      <path d="m8 119 23-5 16 6 13-9 13-1 16-10 17 2v35H8Z" fill="#414b3c"/>
      <path d="m14 130 23-2 12 3 22-4 30 1v9H14Z" fill="#323b2f"/>
      <rect x="12" y="12" width="91" height="121.33" fill={'url(#' + id + 'lines)'}/>
      <path d="M19 21h23m-23 3h12m60 0h5" stroke="#555d49" strokeWidth=".6"/>
      <g fill="#e0e0cb" fontFamily="Georgia, serif"><text x="20" y="109" fontSize="7.5">Cuaderno</text><text x="20" y="117" fontSize="7.5">de viaje</text></g>
    </g>
  </svg>;
}
