'use strict';
// Academia y Límites. Usa los ayudantes de app.js: $, el, invoke, view, card, problem.
const button = (text, onclick, cls) => { const b = el('button', cls, text); b.type = 'button'; b.onclick = onclick; return b };
const DAY = 864e5, STATES = { pending: 'Pendiente', draft: 'Borrador sin enviar', submitted: 'Entregada', notrequired: 'No requiere entrega', unknown: 'Estado sin confirmar' };
let turnAc = 0; // cada pantalla nueva invalida las respuestas que lleguen tarde

function when(ts) {
  if (!ts) return 'Sin fecha';
  const d = new Date(ts * 1e3), midnight = x => new Date(x).setHours(0, 0, 0, 0), days = Math.round((midnight(d) - midnight(Date.now())) / DAY);
  const hour = d.toLocaleTimeString('es', { hour: '2-digit', minute: '2-digit', hour12: false });
  const day = days === -1 ? 'Ayer' : days === 0 ? 'Hoy' : days === 1 ? 'Mañana' : days > 1 && days < 7 ? d.toLocaleDateString('es', { weekday: 'long' }).replace(/^./, c => c.toUpperCase()) : d.toLocaleDateString('es', { day: 'numeric', month: 'short', year: d.getFullYear() === new Date().getFullYear() ? undefined : 'numeric' });
  return `${day} ${hour}`;
}
const size = n => n == null ? '' : n < 1024 ? `${n} B` : n < 1048576 ? `${Math.round(n / 1024)} KB` : `${(n / 1048576).toFixed(1).replace('.', ',')} MB`;

function stage(title, tools = []) {
  view('academia'); $('ac-title').textContent = title; $('ac-tools').replaceChildren(...tools);
  $('ac-body').replaceChildren(el('p', 'muted busy', 'Consultando Moodle…')); $('ac-body').scrollTop = 0; $('ac-title').focus();
  return ++turnAc;
}
const put = (mine, ...nodes) => { if (mine === turnAc) $('ac-body').replaceChildren(...nodes) };
const failed = (mine, e) => put(mine, el('p', 'notice', String(e)), button('Conectar de nuevo', connect, 'solid'));

VIEWS.academia = async () => { const s = await invoke('academia_session'); s ? agenda(false) : connect() };
VIEWS.conectar = connect;
VIEWS.demo = () => agenda(true);
VIEWS.asistencia = attendance;

async function connect() {
  const s = await invoke('academia_session').catch(() => null), mine = stage('Conectar Moodle', [button('Ver ejemplo', () => agenda(true))]);
  const f = el('form'); f.id = 'connect';
  const field = (name, label, type, hint) => { const l = el('label', '', label), i = el('input'); i.name = name; i.type = type; i.autocomplete = 'off'; i.spellcheck = false; l.append(i); if (hint) l.append(el('small', '', hint)); return l };
  const keep = el('label', 'check'), k = el('input'); k.type = 'checkbox'; k.name = 'remember'; k.checked = true; keep.append(k, 'Recordar la sesión en este equipo');
  const ok = el('button', 'solid', 'Conectar'); ok.type = 'submit';
  const note = el('p', 'notice'); note.hidden = true; note.setAttribute('role', 'alert');
  f.append(note, field('site', 'Dirección de tu Moodle', 'url', 'Por ejemplo, https://moodle.example.test'), field('account', 'Usuario', 'text'), field('password', 'Contraseña', 'password', 'No se guarda. Si ya conectaste Maestro 0.9 en este equipo, déjala vacía.'), keep, ok);
  if (s) { f.site.value = s.site; f.account.value = s.account }
  f.onsubmit = async e => {
    e.preventDefault(); ok.disabled = true; ok.textContent = 'Conectando…'; note.hidden = true;
    const data = { site: f.site.value, account: f.account.value, password: f.password.value, remember: k.checked };
    f.password.value = '';
    try { await invoke('academia_login', data); if (mine === turnAc && !$('academia').hidden) agenda(false) } catch (err) { note.textContent = String(err); note.hidden = false }
    ok.disabled = false; ok.textContent = 'Conectar';
  };
  put(mine, f); (s ? f.password : f.site).focus();
}

async function agenda(demo) {
  const tools = demo ? [button('Conectar Moodle', connect)] : [button('Actualizar', () => agenda(false)), button('Asistencia', attendance), button('Cerrar sesión', forget)];
  const mine = stage(demo ? 'Tareas de ejemplo' : 'Tus tareas', tools);
  try {
    const a = await invoke('academia_agenda', { demo }), now = Date.now() / 1e3, out = [];
    const open = a.tasks.filter(t => t.state === 'pending' || t.state === 'draft'), late = open.filter(t => t.due && t.due < now), next = open.filter(t => !late.includes(t));
    const unsure = a.tasks.filter(t => t.state === 'unknown'), done = a.tasks.filter(t => t.state === 'submitted');
    if (a.warning) out.push(el('p', 'notice', a.warning));
    out.push(el('h3', '', next.length ? `Pendientes (${next.length})` : 'No veo tareas pendientes'), ...next.map(t => row(t, demo)));
    const fold = (title, list, cls) => { if (!list.length) return; const d = el('details', cls); d.append(el('summary', '', `${title} (${list.length})`), ...list.map(t => row(t, demo))); out.push(d) };
    fold('Vencidas sin entregar', late, 'late'); fold('Sin confirmar', unsure); fold('Entregadas', done);
    put(mine, ...out);
  } catch (e) { failed(mine, e) }
}
function row(t, demo) {
  const soon = t.due && t.due * 1e3 - Date.now() < 2 * DAY && t.due * 1e3 > Date.now() && t.state !== 'submitted';
  const b = button('', () => demo ? card('Es un ejemplo', 'Con tu Moodle conectado verías aquí la consigna, los adjuntos y tu entrega.') : detail(t.course_id, t.id), 'task' + (soon ? ' soon' : ''));
  b.append(el('time', '', when(t.due)), el('b', '', t.name), el('span', '', t.state === 'draft' ? `${t.course}, borrador sin enviar` : t.course));
  return b;
}
async function forget() {
  if (!await ask('¿Cerrar la sesión de Moodle?', [el('p', '', 'Se borra la sesión guardada en este equipo. Tus tareas en Moodle no cambian.')], 'Cerrar sesión')) return;
  try { await invoke('academia_forget'); connect() } catch (e) { problem(e) }
}
async function attendance() {
  if (!await invoke('academia_session')) return connect();
  const mine = stage('Asistencia', [button('Volver a tareas', () => agenda(false))]);
  try {
    const list = await invoke('academia_attendance');
    put(mine, ...(list.length ? list.map(a => {
      const f = el('div', 'file'), d = el('div'); d.append(el('b', '', a.course), el('br'), el('small', '', a.sessions ? `${a.name}: ${a.sessions[0]} de ${a.sessions[1]} sesiones registradas` : a.name));
      f.append(d); if (a.url) f.append(link('Abrir en Moodle', a.url)); return f;
    }) : [el('p', '', 'Moodle no ofrece la asistencia de tus cursos en esta conexión.')]), el('p', 'muted', 'Las faltas por fecha solo se ven en Moodle.'));
  } catch (e) { failed(mine, e) }
}
const link = (text, url) => button(text, () => invoke('act', { text: url }).catch(problem));

async function detail(course, task, ready) {
  const mine = stage('Tarea', [button('Volver a tareas', () => agenda(false))]);
  try {
    const d = ready ?? await invoke('academia_detail', { course, task }), t = d.task;
    const files = (title, list) => list.length ? [el('h3', '', title), ...list.map(f => {
      const r = el('div', 'file'), n = el('span', '', f.name + ' '); n.append(el('small', '', f.blocked ?? size(f.size))); r.append(n);
      if (!f.blocked) r.append(button('Descargar', async e => {
        const b = e.currentTarget; b.disabled = true; b.textContent = 'Descargando…';
        try { const p = await invoke('academia_download', { course, task, file: f.id }); b.textContent = p ? 'Guardado' : 'Descargar'; b.title = p ?? '' } catch (err) { problem(err); b.textContent = 'Descargar' }
        b.disabled = false;
      }));
      return r;
    })] : [];
    const actions = el('div', 'row');
    if ('Ok' in d.upload) actions.append(button('Subir archivo…', () => deliver(course, task, true), 'solid'));
    if ('Ok' in d.submit) actions.append(button('Enviar borrador…', () => deliver(course, task, false), 'solid'));
    if (d.url) actions.append(link('Abrir en Moodle', d.url));
    if (mine === turnAc) $('ac-title').textContent = t.name;
    const why = 'Err' in d.upload && 'Err' in d.submit && t.state !== 'submitted' ? [el('p', 'muted', d.upload.Err)] : [];
    put(mine, el('p', 'muted', `${t.course}. ${when(t.due)}. ${STATES[t.state]}.`), ...(d.description ? [el('p', 'about', d.description)] : []), ...files('Adjuntos', d.attachments), ...files('Tu entrega', d.submitted), ...why, actions);
  } catch (e) { failed(mine, e) }
}

// Nada se escribe en Moodle sin que esta ventana diga antes qué se envía y qué efecto tiene.
let delivering = false;
async function deliver(course, task, upload) {
  if (delivering) return;
  delivering = true;
  try {
    const p = await invoke('academia_plan', { course, task, upload });
    if (!p) return;
    const final = !upload || p.effect === 'final', ul = el('ul'); ul.append(...p.files.map(f => el('li', '', `${f.name} (${size(f.size)})`)));
    const body = [el('p', '', `${p.name}, ${p.course}`), ul, el('p', '', final ? 'Contará como entrega para calificar.' : 'Quedará como borrador. Todavía tendrás que enviarlo.')];
    let agree;
    if (p.statement) { const l = el('label', 'check'); agree = el('input'); agree.type = 'checkbox'; l.append(agree, p.statement); body.push(l) }
    if (!await ask(final ? '¿Entregar esta tarea?' : '¿Guardar este borrador?', body, final ? 'Entregar' : 'Guardar borrador', agree)) return;
    const mine = stage('Enviando a Moodle');
    const d = await invoke('academia_confirm', { plan: p.id });
    // El resultado se dice siempre, aunque la persona ya esté en otra pantalla.
    if (!$('academia').hidden) await (mine === turnAc ? detail(course, task, d) : agenda(false));
    bounce(); card('Listo', `Moodle confirmó el resultado de «${p.name}».`);
  } catch (e) { if (!$('academia').hidden) detail(course, task); problem(e) }
  finally { delivering = false }
}

function ask(title, body, yes, agree) {
  const d = $('ask'), ok = $('ask-yes');
  $('ask-title').textContent = title; $('ask-body').replaceChildren(...body); ok.textContent = yes; ok.disabled = !!agree;
  if (agree) agree.onchange = () => ok.disabled = !agree.checked;
  d.returnValue = ''; d.showModal();
  return new Promise(done => d.addEventListener('close', () => done(d.returnValue === 'yes'), { once: true }));
}

VIEWS.limites = async () => {
  view('limits'); const body = $('limits-body'), again = $('limits-again'); again.disabled = true;
  body.replaceChildren(el('p', 'muted busy', 'Consultando…'));
  const span = s => { const m = Math.ceil(s / 60); return m < 1 ? 'ahora' : m < 60 ? `en ${m} min` : m < 1440 ? `en ${Math.floor(m / 60)} h ${m % 60} min` : `en ${Math.floor(m / 1440)} d ${Math.floor(m % 1440 / 60)} h` };
  try {
    const list = await invoke('limits_read');
    body.replaceChildren(...list.flatMap(r => [el('h3', '', r.name), ...('Err' in r.windows ? [el('p', 'notice', r.windows.Err)] : r.windows.Ok.map(w => {
      const m = el('div', 'meter'), top = el('div'), p = el('progress'); p.max = 100; p.value = w.left; p.setAttribute('aria-label', `${r.name}, ${w.label}`);
      top.append(el('b', '', w.label), el('span', '', `${w.left}% libre`)); m.append(top, p); if (w.resets) m.append(el('small', 'muted', `Se renueva ${span(w.resets - Date.now() / 1e3)}`)); return m;
    })), ...(r.measured ? [el('p', 'muted', `Medido: ${when(r.measured).toLowerCase()}`)] : [])]));
  } catch (e) { body.replaceChildren(el('p', 'notice', String(e))) }
  again.disabled = false;
};
$('limits-again').onclick = VIEWS.limites;
$('go-limits').onclick = VIEWS.limites;
$('go-academia').onclick = VIEWS.academia;
