'use strict';
// Moodle: conectar, tareas, asistencia y entregas.

const STATES = {
  pending: 'Pendiente',
  draft: 'Borrador sin enviar',
  submitted: 'Entregada',
  notrequired: 'No requiere entrega',
  unknown: 'Estado sin confirmar',
};

const RECENT = 30 * 6e4;
let turnAc = 0, // cada pantalla nueva invalida las respuestas que lleguen tarde
  staged = 0; // cuándo se abrió la pantalla actual; a cero, hay que consultarla otra vez

function stage(title, tools = []) {
  view('academia');
  $('ac-title').textContent = title;
  $('ac-tools').replaceChildren(...tools);
  $('ac-body').replaceChildren(el('p', 'muted busy', 'Consultando Moodle…'));
  $('ac-body').scrollTop = 0;
  $('ac-title').focus();
  staged = Date.now();
  return ++turnAc;
}
const put = (mine, ...nodes) => {
  if (mine === turnAc) $('ac-body').replaceChildren(...nodes);
};
const failed = (mine, e) =>
  put(mine, el('p', 'notice', String(e)), button('Conectar de nuevo', connect, 'solid'));

VIEWS.academia = async () => {
  const mine = opening,
    s = await invoke('session');
  if (mine !== opening) return; // ya se fue a otra sección
  s ? agenda(false) : connect();
};
VIEWS.conectar = connect;
VIEWS.demo = () => agenda(true);
VIEWS.asistencia = attendance;

async function connect() {
  const before = opening,
    s = await invoke('session').catch(() => null);
  if (before !== opening) return;
  const mine = stage('Conectar Moodle', [button('Ver ejemplo', () => agenda(true))]);
  const f = el('form');
  f.id = 'connect';
  const field = (name, label, type, hint) => {
    const l = el('label', '', label),
      i = el('input');
    i.name = name;
    i.type = type;
    i.autocomplete = 'off';
    i.spellcheck = false;
    l.append(i);
    if (hint) l.append(el('small', '', hint));
    return l;
  };
  const keep = el('label', 'check'),
    k = el('input');
  k.type = 'checkbox';
  k.name = 'remember';
  k.checked = true;
  keep.append(k, 'Recordar la sesión en este equipo');
  const ok = el('button', 'solid', 'Conectar');
  ok.type = 'submit';
  const note = el('p', 'notice');
  note.hidden = true;
  note.setAttribute('role', 'alert');
  f.append(
    note,
    field('site', 'Dirección de tu Moodle', 'url', 'Por ejemplo, https://moodle.example.test'),
    field('account', 'Usuario', 'text'),
    field(
      'password',
      'Contraseña',
      'password',
      'No se guarda. Si ya conectaste Maestro 0.9 en este equipo, déjala vacía.',
    ),
    keep,
    ok,
  );
  if (s) {
    f.site.value = s.site;
    f.account.value = s.account;
  }
  f.onsubmit = async e => {
    e.preventDefault();
    ok.disabled = true;
    ok.textContent = 'Conectando…';
    note.hidden = true;
    const data = {
      site: f.site.value,
      account: f.account.value,
      password: f.password.value,
      remember: k.checked,
    };
    f.password.value = '';
    try {
      await invoke('login', data);
      if ($('academia').hidden) staged = 0;
      else if (mine === turnAc) agenda(false);
    } catch (err) {
      note.textContent = String(err);
      note.hidden = false;
    }
    ok.disabled = false;
    ok.textContent = 'Conectar';
  };
  put(mine, f);
  (s ? f.password : f.site).focus();
}

async function agenda(demo) {
  const tools = demo
    ? [button('Conectar Moodle', connect)]
    : [
        button('Actualizar', () => agenda(false)),
        button('Asistencia', attendance),
        button('Cerrar sesión', forget),
      ];
  const mine = stage(demo ? 'Tareas de ejemplo' : 'Tus tareas', tools);
  try {
    const a = await invoke('agenda', { demo }),
      now = Date.now() / 1e3,
      out = [];
    const open = a.tasks.filter(t => t.state === 'pending' || t.state === 'draft'),
      late = open.filter(t => t.due && t.due < now),
      next = open.filter(t => !late.includes(t));
    const unsure = a.tasks.filter(t => t.state === 'unknown'),
      done = a.tasks.filter(t => t.state === 'submitted');
    if (a.warning) out.push(el('p', 'notice', a.warning));
    out.push(
      el('h3', '', next.length ? `Pendientes (${next.length})` : 'No veo tareas pendientes'),
      ...next.map(t => row(t, demo)),
    );
    const fold = (title, list, cls) => {
      if (!list.length) return;
      const d = el('details', cls);
      d.append(el('summary', '', `${title} (${list.length})`), ...list.map(t => row(t, demo)));
      out.push(d);
    };
    fold('Vencidas sin entregar', late, 'late');
    fold('Sin confirmar', unsure);
    fold('Entregadas', done);
    put(mine, ...out);
  } catch (e) {
    failed(mine, e);
  }
}
function row(t, demo) {
  const soon =
    t.due && t.due * 1e3 - Date.now() < 2 * DAY && t.due * 1e3 > Date.now() && t.state !== 'submitted';
  const b = button(
    '',
    () =>
      demo
        ? card('Es un ejemplo', 'Con tu Moodle conectado verías aquí la consigna, los adjuntos y tu entrega.')
        : detail(t.course_id, t.id),
    'task' + (soon ? ' soon' : ''),
  );
  b.append(
    el('time', '', when(t.due)),
    el('b', '', t.name),
    el('span', '', t.state === 'draft' ? `${t.course}, borrador sin enviar` : t.course),
  );
  return b;
}
async function forget() {
  if (
    !(await ask(
      '¿Cerrar la sesión de Moodle?',
      [el('p', '', 'Se borra la sesión guardada en este equipo. Tus tareas en Moodle no cambian.')],
      'Cerrar sesión',
    ))
  )
    return;
  try {
    await invoke('forget');
    if ($('academia').hidden) staged = 0;
    else connect();
  } catch (e) {
    problem(e);
  }
}
// Un registro de asistencia: el porcentaje, una barra y cuánto va del curso.
function attended({ name, sessions, percent, url }) {
  const row = el('div', 'file attended'),
    info = el('div'),
    [done, total] = sessions ?? [0, 0],
    detail = !sessions
      ? 'Consúltala en Moodle'
      : !total
        ? 'Todavía sin sesiones'
        : `${done} de ${total} sesiones registradas`;
  info.append(el('b', '', percent == null ? name : `${percent}%`));
  info.append(el('small', '', percent == null ? detail : `${name}, ${detail}`));
  if (total) {
    const bar = el('div', 'track'),
      logged = el('i'),
      present = el('i', 'on');
    bar.setAttribute('aria-hidden', 'true');
    logged.style.width = `${(done / total) * 100}%`;
    present.style.width = `${((done / total) * (percent ?? 0)).toFixed(1)}%`;
    bar.append(logged, present);
    info.append(bar);
    // Moodle da 0 % tanto si faltaste como si el docente no puntúa: el resumen no los distingue.
    if (percent === 0)
      info.append(
        el('small', '', 'Moodle no te suma asistencia aquí. Revisa el detalle: quizá no se puntúa.'),
      );
  }
  row.append(info);
  if (url) row.append(link('Abrir en Moodle', url));
  return row;
}

function legend() {
  const p = el('p', 'muted legend');
  for (const [cls, text] of [
    ['on', 'Asistencia'],
    ['logged', 'Sesiones ya registradas'],
    ['', 'Por registrar'],
  ]) {
    const s = el('span');
    s.append(el('i', cls), text);
    p.append(s);
  }
  return p;
}

async function attendance() {
  const before = opening,
    s = await invoke('session');
  if (before !== opening) return;
  if (!s) return connect();
  const mine = stage('Asistencia', [button('Volver a tareas', () => agenda(false))]);
  try {
    const list = await invoke('attendance');
    put(
      mine,
      ...(list.some(a => a.sessions?.[1]) ? [legend()] : []),
      ...(list.length
        ? [...Map.groupBy(list, a => a.course)].map(([course, items]) => {
            const c = el('section', 'course');
            c.append(el('h3', '', course), ...items.map(attended));
            return c;
          })
        : [el('p', '', 'Moodle no ofrece la asistencia de tus cursos en esta conexión.')]),
      el('p', 'muted', 'El porcentaje lo calcula Moodle. Las faltas por fecha solo se ven en Moodle.'),
    );
  } catch (e) {
    failed(mine, e);
  }
}

async function detail(course, task, ready) {
  const mine = stage('Tarea', [button('Volver a tareas', () => agenda(false))]);
  try {
    const d = ready ?? (await invoke('detail', { course, task })),
      t = d.task;
    const files = (title, list) =>
      list.length
        ? [
            el('h3', '', title),
            ...list.map(f => {
              const r = el('div', 'file'),
                n = el('span', '', f.name + ' ');
              n.append(el('small', '', f.blocked ?? size(f.size)));
              r.append(n);
              if (!f.blocked)
                r.append(
                  button('Descargar', async e => {
                    const b = e.currentTarget;
                    b.disabled = true;
                    b.textContent = 'Descargando…';
                    try {
                      const p = await invoke('download', { course, task, file: f.id });
                      b.textContent = p ? 'Guardado' : 'Descargar';
                      b.title = p ?? '';
                    } catch (err) {
                      problem(err);
                      b.textContent = 'Descargar';
                    }
                    b.disabled = false;
                  }),
                );
              return r;
            }),
          ]
        : [];
    const actions = el('div', 'row');
    if ('Ok' in d.upload)
      actions.append(button('Subir archivo…', () => deliver(course, task, true), 'solid'));
    if ('Ok' in d.submit)
      actions.append(button('Enviar borrador…', () => deliver(course, task, false), 'solid'));
    if (d.url) actions.append(link('Abrir en Moodle', d.url));
    if (mine === turnAc) $('ac-title').textContent = t.name;
    const why =
      'Err' in d.upload && 'Err' in d.submit && t.state !== 'submitted'
        ? [el('p', 'muted', d.upload.Err)]
        : [];
    put(
      mine,
      el('p', 'muted', `${t.course}. ${when(t.due)}. ${STATES[t.state]}.`),
      ...(d.description ? [el('p', 'about', d.description)] : []),
      ...files('Adjuntos', d.attachments),
      ...files('Tu entrega', d.submitted),
      ...why,
      actions,
    );
  } catch (e) {
    failed(mine, e);
  }
}

// Nada se escribe en Moodle sin que esta ventana diga antes qué se envía y qué efecto tiene.
let delivering = false;
async function deliver(course, task, upload) {
  if (delivering) return;
  delivering = true;
  try {
    const p = await invoke('plan', { course, task, upload });
    if (!p) return;
    const final = !upload || p.effect === 'final',
      ul = el('ul');
    ul.append(...p.files.map(f => el('li', '', `${f.name} (${size(f.size)})`)));
    const body = [
      el('p', '', `${p.name}, ${p.course}`),
      ul,
      el(
        'p',
        '',
        final
          ? 'Contará como entrega para calificar.'
          : 'Quedará como borrador. Todavía tendrás que enviarlo.',
      ),
    ];
    let agree;
    if (p.statement) {
      const l = el('label', 'check');
      agree = el('input');
      agree.type = 'checkbox';
      l.append(agree, p.statement);
      body.push(l);
    }
    if (
      !(await ask(
        final ? '¿Entregar esta tarea?' : '¿Guardar este borrador?',
        body,
        final ? 'Entregar' : 'Guardar borrador',
        agree,
      ))
    )
      return;
    const mine = stage('Enviando a Moodle');
    const d = await invoke('confirm', { plan: p.id });
    // El resultado se dice siempre, aunque la persona ya esté en otra pantalla.
    if ($('academia').hidden) staged = 0;
    else await (mine === turnAc ? detail(course, task, d) : agenda(false));
    bounce();
    card('Listo', `Moodle confirmó el resultado de «${p.name}».`);
  } catch (e) {
    if ($('academia').hidden) staged = 0;
    else detail(course, task);
    problem(e);
  } finally {
    delivering = false;
  }
}

// La pestaña vuelve a donde estabas. Pulsarla otra vez, o tras un rato, consulta de nuevo.
$('go-academia').onclick = () =>
  $('academia').hidden && Date.now() - staged < RECENT ? view('academia') : VIEWS.academia();
