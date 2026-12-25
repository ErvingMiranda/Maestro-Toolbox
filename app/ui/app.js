'use strict';
const { invoke, convertFileSrc } = window.__TAURI__.core, { listen } = window.__TAURI__.event;
const $ = id => document.getElementById(id);
const NAMES = { bosque: 'Bosque', atardecer: 'Atardecer' };
let current = null, answer = null, turn = 0;

// Todo el texto entra con textContent. El único HTML es el que ya limpió el núcleo.
const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e };
const math = (node, tex, displayMode) => katex.render(tex, node, { displayMode, throwOnError: false });
const bounce = () => { const l = $('logo'); l.classList.remove('drop'); void l.getBoundingClientRect(); l.classList.add('drop') };

function card(title, body, action, kind) {
  const c = el('div', 'card'), d = el('div');
  if (!$('answer').firstChild) c.classList.add('new');
  d.append(el('small', '', title));
  const b = el(kind === 'code' ? 'pre' : 'p', kind === 'big' || kind === 'color' ? 'big' : kind === 'formula' ? 'math' : '', body);
  if (kind === 'formula') math(b, body, false);
  if (kind === 'color') { const s = el('span', 'swatch'); s.style.background = body; b.prepend(s) }
  d.append(b); c.append(d);
  if (action) { const k = el('button', '', action); k.type = 'button'; k.onclick = go; c.append(k) }
  $('answer').replaceChildren(c);
}
const problem = e => { answer = null; card('No se pudo', String(e)) };

async function refresh() {
  const s = await invoke('state');
  document.documentElement.dataset.theme = s.theme;
  $('theme').textContent = NAMES[s.theme];
  $('recents').replaceChildren(...(s.recents.length ? s.recents.map(r => { const b = el('button'); b.append(el('b', '', r.name), el('span', '', r.folder)); b.title = r.path; b.onclick = () => open(r.path); return b }) : [el('p', 'empty', 'Suelta un archivo aquí para empezar.')]));
  $('notes').replaceChildren(...(s.notes.length ? s.notes.map(n => { const li = el('li'), x = el('button', '', 'Quitar'); x.setAttribute('aria-label', 'Quitar nota: ' + n); x.onclick = async () => { await invoke('remove_note', { text: n }).catch(problem); refresh() }; li.append(el('span', '', n), x); return li }) : [el('li', 'empty', 'Escribe una frase y Enter.')]));
}

async function think() {
  const mine = ++turn, a = await invoke('think', { text: $('q').value });
  if (mine !== turn) return; // llegó tarde: ya se escribió otra cosa
  answer = a;
  a ? card(a.title, a.body, a.action, a.kind) : $('answer').replaceChildren();
}
const clear = () => { $('q').value = ''; answer = null; turn++; $('answer').replaceChildren() };

async function go() {
  await think();
  const a = answer;
  if (!a?.action) return;
  try {
    if (a.path) return await open(a.path);
    if (a.view) { clear(); return VIEWS[a.view]() }
    if (a.action === 'Copiar') { await navigator.clipboard.writeText(a.body); $('answer').querySelector('button').textContent = 'Copiado'; return }
    const said = await invoke('act', { text: $('q').value });
    clear(); await refresh(); bounce(); card('Listo', said);
  } catch (e) { problem(e) }
}

// Una sola vista a la vez. Academia y Límites registran aquí las suyas.
const VIEWS = { inicio: () => home() };
let opening = 0; // al cambiar de vista, una lectura lenta ya no debe imponerse
function view(id) {
  opening++;
  for (const v of document.querySelectorAll('.view')) v.hidden = v.id !== id;
  $('win').classList.toggle('reading', id === 'reader');
  for (const [b, v] of [['go-academia', 'academia'], ['go-limits', 'limits']]) v === id ? $(b).setAttribute('aria-current', 'page') : $(b).removeAttribute('aria-current');
  if (id !== 'reader') current = null;
}

// Mermaid pesa 5 MB: solo se carga si el documento trae un diagrama.
let mermaidReady;
const loadMermaid = () => mermaidReady ??= new Promise((ok, no) => { const s = el('script'); s.src = 'vendor/mermaid/mermaid.min.js'; s.onload = ok; s.onerror = no; document.head.append(s) });
let diagram = 0;
async function diagrams(root) {
  const blocks = root.querySelectorAll('code.language-mermaid');
  if (!blocks.length) return;
  await loadMermaid();
  const css = getComputedStyle(document.documentElement), c = n => css.getPropertyValue(n).trim();
  mermaid.initialize({ startOnLoad: false, suppressErrorRendering: true, securityLevel: 'strict', theme: 'base', fontFamily: 'Figtree, sans-serif', themeVariables: { primaryColor: c('--code'), primaryTextColor: c('--wine'), primaryBorderColor: c('--g5'), lineColor: c('--g6'), secondaryColor: c('--quote'), tertiaryColor: c('--paper') } });
  for (const b of blocks) try {
    const { svg } = await mermaid.render('diagrama-' + ++diagram, b.textContent), d = el('div', 'mermaid');
    d.innerHTML = svg; b.parentElement.replaceWith(d);
  } catch { b.parentElement.before(el('p', '', 'Este diagrama tiene un error de sintaxis:')) }
}

const frame = on => { $('frame').hidden = !on; $('doc').hidden = on; if (on) $('frame').src = convertFileSrc('documento', 'doc') + '?' + Date.now(); else $('frame').removeAttribute('src') };

async function show(v) {
  const same = current?.path === v.path, y = $('doc').scrollTop;
  current = v;
  $('name').textContent = v.name;
  // Se prepara fuera de la vista para que al guardar no parpadee.
  const next = el('div'); next.innerHTML = v.html;
  for (const m of next.querySelectorAll('.math')) math(m, m.textContent, m.classList.contains('math-display'));
  await diagrams(next).catch(() => {});
  if (current !== v) return;
  $('doc').replaceChildren(...next.childNodes);
  frame(v.kind === 'pdf' || v.kind === 'page');
  $('compile').hidden = v.kind !== 'tex';
  $('hint').textContent = v.kind === 'tex' ? 'Compila solo documentos de confianza' : 'Se actualiza al guardar';
  view('reader');
  $('doc').scrollTop = same ? y : 0;
}
$('compile').onclick = async () => {
  const c = current, b = $('compile'); b.disabled = true; b.textContent = 'Compilando…';
  try { await invoke('compile', { path: c.path }); if (current === c) { frame(true); $('answer').replaceChildren() } } catch (e) { problem(e) }
  b.disabled = false; b.textContent = 'Compilar a PDF';
};
async function open(path) {
  const mine = ++opening;
  try {
    const v = await invoke('read', { path });
    if (mine !== opening) return;
    clear(); bounce(); await refresh();
    v ? await show(v) : card('Listo', 'Abierto con la aplicación de tu sistema.');
  } catch (e) { problem(e) }
}
function home() { clear(); view('start'); refresh(); $('q').focus() }

// Consultar la fecha del archivo es barato y funciona igual en los tres sistemas.
async function watch() {
  const c = current;
  if (c) try {
    const s = await invoke('stamp', { path: c.path });
    if (s && s !== c.stamp && current === c) { const v = await invoke('read', { path: c.path }); if (v && current === c) await show(v) }
  } catch { /* a medio guardar: se reintenta en la próxima vuelta */ }
  setTimeout(watch, 400);
}

$('q').oninput = think;
$('tray').onsubmit = e => { e.preventDefault(); go() };
$('pick').onclick = async () => { const p = await invoke('pick'); if (p) open(p) };
$('home').onclick = home;
$('theme').onclick = async () => { try { await invoke('act', { text: 'tema ' + (document.documentElement.dataset.theme === 'bosque' ? 'atardecer' : 'bosque') }); await refresh(); bounce() } catch (e) { problem(e) } };
$('doc').onclick = e => { const a = e.target.closest('a'); if (!a) return; e.preventDefault(); const h = a.getAttribute('href'); if (/^https?:/i.test(h)) invoke('act', { text: h }).catch(problem) };
addEventListener('keydown', e => {
  const k = e.key.toLowerCase(), c = e.ctrlKey || e.metaKey;
  if (c && k === 'k') { e.preventDefault(); $('q').focus(); $('q').select() }
  if (c && k === 'o') { e.preventDefault(); $('pick').click() }
  if (k === 'escape' && !$('ask').open) $('answer').firstChild || $('q').value ? clear() : home();
});
listen('tauri://drag-enter', () => $('win').classList.add('over'));
listen('tauri://drag-leave', () => $('win').classList.remove('over'));
listen('tauri://drag-drop', e => { $('win').classList.remove('over'); if (e.payload.paths[0]) open(e.payload.paths[0]) });

// Refracción real donde el motor es Chromium (Windows). En los demás queda el desenfoque.
if (navigator.userAgentData?.brands.some(b => b.brand === 'Chromium')) {
  const w = $('win');
  const lens = () => {
    const x = w.offsetWidth, y = w.offsetHeight, e = 26;
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${x}" height="${y}"><defs><linearGradient id="r"><stop stop-color="#f00"/><stop offset="1" stop-color="#000"/></linearGradient><linearGradient id="b" x2="0" y2="1"><stop stop-color="#00f"/><stop offset="1" stop-color="#000"/></linearGradient><filter id="f"><feGaussianBlur stdDeviation="14"/></filter></defs><path d="M0 0H${x}V${y}H0Z"/><path fill="url(#r)" d="M0 0H${x}V${y}H0Z"/><path fill="url(#b)" style="mix-blend-mode:screen" d="M0 0H${x}V${y}H0Z"/><rect x="${e}" y="${e}" width="${x - 2 * e}" height="${y - 2 * e}" rx="24" fill="#800080" filter="url(#f)"/></svg>`;
    const m = $('map');
    m.setAttribute('href', 'data:image/svg+xml,' + encodeURIComponent(svg)); m.setAttribute('width', x); m.setAttribute('height', y);
    w.style.backdropFilter = 'url(#lens) saturate(1.4)';
  };
  const ro = new ResizeObserver(lens); ro.observe(w);
}

refresh().then(async () => { const p = await invoke('initial'); p === '--academia' ? VIEWS.academia() : p ? open(p) : $('q').focus() });
watch();
