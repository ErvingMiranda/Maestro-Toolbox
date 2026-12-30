// Lo que comparten todas las vistas: crear elementos, avisar, preguntar y cambiar de pantalla.
'use strict';
const { invoke, convertFileSrc } = window.__TAURI__.core,
  { listen } = window.__TAURI__.event;
const $ = id => document.getElementById(id);
let current = null,
  answer = null,
  turn = 0;

// Todo el texto entra con textContent. El único HTML es el que ya limpió el núcleo.
const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
};
// Para buscar sin que importen las tildes ni las mayúsculas.
const plain = s => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
const title = s => s[0].toUpperCase() + s.slice(1);
const math = (node, tex, displayMode) => katex.render(tex, node, { displayMode, throwOnError: false });
const bounce = () => {
  const l = $('logo');
  l.classList.remove('drop');
  void l.getBoundingClientRect();
  l.classList.add('drop');
};

function card(title, body, action, kind) {
  const c = el('div', 'card'),
    d = el('div');
  if (!$('answer').firstChild) c.classList.add('new');
  d.append(el('small', '', title));
  const b = el(
    kind === 'code' ? 'pre' : 'p',
    kind === 'big' || kind === 'color' ? 'big' : kind === 'formula' ? 'math' : '',
    body,
  );
  if (kind === 'formula') math(b, body, false);
  if (kind === 'color') {
    const s = el('span', 'swatch');
    s.style.background = body;
    b.prepend(s);
  }
  d.append(b);
  c.append(d);
  if (action) {
    const k = el('button', '', action);
    k.type = 'button';
    k.onclick = go;
    c.append(k);
  }
  $('answer').replaceChildren(c);
}
const problem = e => {
  answer = null;
  card('No se pudo', String(e));
};

const button = (text, onclick, cls) => {
  const b = el('button', cls, text);
  b.type = 'button';
  b.onclick = onclick;
  return b;
};

const link = (text, url) => button(text, () => invoke('act', { text: url }).catch(problem));

// Una sola vista a la vez. Cada archivo registra aquí las suyas.
const VIEWS = { inicio: () => home() };
const SECTIONS = {
  start: 'go-start',
  apps: 'go-apps',
  rutinas: 'go-rutinas',
  rutina: 'go-rutinas',
  'ru-editor': 'go-rutinas',
  'ru-review': 'go-rutinas',
  equipo: 'go-equipo',
  espacio: 'go-espacio',
  academia: 'go-academia',
  limits: 'go-limits',
  settings: 'go-settings',
  guide: 'go-guide',
};
let leave = null; // lo que la vista actual debe parar al salir
let opening = 0; // al cambiar de vista, una lectura lenta ya no debe imponerse
function view(id) {
  opening++;
  // La respuesta es de la pantalla donde se dio, y la bandeja vive en Inicio.
  if ($(id).hidden) $('answer').replaceChildren();
  const from = document.activeElement?.closest('.view');
  $('widgets').hidden = $('tray').hidden = id !== 'start';
  for (const v of document.querySelectorAll('.view')) v.hidden = v.id !== id;
  $('win').classList.toggle('reading', id === 'reader');
  const button = SECTIONS[id];
  for (const b of new Set(Object.values(SECTIONS))) $(b).removeAttribute('aria-current');
  if (button) $(button).setAttribute('aria-current', 'page');
  leave?.();
  leave = null;
  if (id !== 'reader') current = null;
  // Si pulsaste algo de la pantalla que se va, el foco se iría con ella: pasa al título de la nueva.
  if (from && from.id !== id) $(id).querySelector('h2[tabindex]')?.focus({ preventScroll: true });
}

let settle = null; // a quien espera la pregunta abierta
function ask(title, body, yes, agree) {
  const d = $('ask'),
    ok = $('ask-yes');
  settle?.(false); // si llega otra encima, aceptar la nueva no puede aceptar la anterior
  $('ask-title').textContent = title;
  $('ask-body').replaceChildren(...body);
  ok.textContent = yes;
  ok.disabled = !!agree;
  if (agree) agree.onchange = () => (ok.disabled = !agree.checked);
  d.returnValue = '';
  if (!d.open) d.showModal();
  return new Promise(done => {
    settle = done;
    d.onclose = () => {
      if (d.open) return; // el aviso de cierre de la anterior, que llega tarde
      settle = null;
      done(d.returnValue === 'yes');
    };
  });
}
// No envía el formulario: así Enter en un campo acepta, y se puede cancelar con el campo vacío.
$('ask-no').onclick = () => $('ask').close('no');

const DAY = 864e5;
function when(ts) {
  if (!ts) return 'Sin fecha';
  const d = new Date(ts * 1e3),
    midnight = x => new Date(x).setHours(0, 0, 0, 0),
    days = Math.round((midnight(d) - midnight(Date.now())) / DAY);
  const hour = d.toLocaleTimeString('es', { hour: '2-digit', minute: '2-digit', hour12: false });
  const day =
    days === -1
      ? 'Ayer'
      : days === 0
        ? 'Hoy'
        : days === 1
          ? 'Mañana'
          : days > 1 && days < 7
            ? d.toLocaleDateString('es', { weekday: 'long' }).replace(/^./, c => c.toUpperCase())
            : d.toLocaleDateString('es', {
                day: 'numeric',
                month: 'short',
                year: d.getFullYear() === new Date().getFullYear() ? undefined : 'numeric',
              });
  return `${day} ${hour}`;
}
// Como lo dice Windows: 1 GB son 1024 MB.
function size(n) {
  if (n == null) return '';
  let i = 0;
  for (; n >= 1023.5 && i < 4; i++) n /= 1024;
  const digits = i > 1 && n < 99.95 ? 1 : 0;
  return `${n.toFixed(digits).replace('.', ',')} ${['B', 'KB', 'MB', 'GB', 'TB'][i]}`;
}
