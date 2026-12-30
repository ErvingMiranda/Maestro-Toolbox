'use strict';
// Rutinas que salen de este equipo y rutinas que llegan. Recibir una solo la lee: guardarla y ejecutarla son otros pasos.

const GAP = { folder: 'Carpeta', file: 'Archivo', text: 'Dato', secret: 'Contraseña' };
const many = (n, one, more) => `${n} ${n === 1 ? one : more}`;
const hasGap = r => /\{falta:(carpeta|archivo|texto|secreto):/.test(JSON.stringify(r));
async function copyText(b, text) {
  const was = (b.dataset.was ??= b.textContent); // al pulsar dos veces, la segunda ya dice «Copiado»
  try {
    await navigator.clipboard.writeText(await text());
    b.textContent = 'Copiado';
  } catch (e) {
    b.textContent = 'No se pudo copiar';
  }
  setTimeout(() => (b.textContent = was), 2000);
}

// --- Compartir ---

const PACKS = [
  {
    name: 'Compartir como plantilla',
    about: 'Para otra persona. Sin tus carpetas ni tus datos: quien la reciba elige los suyos.',
  },
  {
    name: 'Guardar como respaldo',
    about: 'Para recuperarla tú. Conserva tus carpetas y tus configuraciones guardadas.',
  },
];
function shareRoutine(s) {
  const d = $('copies'),
    modes = el('div', 'modes'),
    body = el('div', 'pack'),
    said = el('p', 'muted'),
    row = el('div', 'row end');
  let backup = false,
    keep = [],
    now = null, // lo que se vería en el archivo ahora mismo
    turn = 0;
  said.setAttribute('role', 'status');
  const save = button(
      'Guardar archivo',
      async () => {
        try {
          const name = await invoke('routine_export_save', { id: s.id, backup, keep });
          if (name) said.textContent = `Guardado como ${name}`;
        } catch (e) {
          said.textContent = String(e);
        }
      },
      'solid',
    ),
    copy = button('Copiar', () => copyText(copy, () => now.text));
  const paint = async () => {
    const mine = ++turn;
    modes.replaceChildren(
      ...PACKS.map((p, i) => {
        const b = button('', () => {
          backup = i === 1;
          keep = [];
          said.textContent = '';
          paint();
          modes.children[i].focus();
        });
        b.className = 'version big';
        b.append(el('b', '', p.name), el('span', '', p.about));
        b.setAttribute('aria-pressed', String(backup === (i === 1)));
        return b;
      }),
    );
    save.disabled = copy.disabled = true;
    try {
      const e = await invoke('routine_export', { id: s.id, backup, keep });
      if (mine !== turn) return;
      now = e;
      save.disabled = copy.disabled = false;
      body.replaceChildren(...packed(e, backup, setKeep));
    } catch (e) {
      if (mine === turn) body.replaceChildren(el('p', 'notice bad', String(e)));
    }
  };
  const setKeep = async (i, on) => {
    keep = on ? keep.filter(k => k !== i) : [...keep, i];
    await paint();
    body.querySelectorAll('.one')[i]?.querySelector('input')?.focus();
  };
  row.append(
    said,
    button('Cerrar', () => d.close()),
    copy,
    save,
  );
  d.replaceChildren(el('h2', '', `Compartir ${s.routine.name}`), modes, body, row);
  d.showModal();
  paint();
  modes.firstChild.focus();
}

// Qué se quita y por qué, para decidir con el resultado delante.
function packed({ taken, notes, text }, backup, setKeep) {
  const out = [],
    list = el('div', 'taken');
  taken.forEach((t, i) => {
    const line = el('div', 'one'),
      words = el('div'),
      left = t.by_hand
        ? 'habrá que completarla a mano al editar ese script'
        : t.kind === 'secret'
          ? 'pasará a pedirse como contraseña'
          : `se pedirá «${t.name}»`;
    words.append(
      el('b', '', t.kind === 'secret' ? `${GAP.secret}: ${t.name}` : t.was),
      el('small', '', `${t.places.join('. ')}. ${t.kept ? 'Se queda en el archivo' : `Se quita y ${left}`}.`),
    );
    line.append(words);
    if (t.can_keep) {
      const c = { id: '', label: '', help: '', kind: 'switch' },
        box = optionField('', c, String(!t.kept), v => setKeep(i, v === 'true'));
      box.querySelector('input').setAttribute('aria-label', `Quitar ${t.name}`);
      line.append(box);
    }
    list.append(line);
  });
  if (taken.length)
    out.push(
      el(
        'h3',
        '',
        backup
          ? 'No se guardan las contraseñas'
          : taken.every(t => t.kept)
            ? 'Se queda en el archivo'
            : `Se ${taken.length === 1 ? 'quita' : 'quitan'} del archivo`,
      ),
      list,
    );
  // Con algún aviso, decir que no hay nada sería mentira.
  else if (!notes.length)
    out.push(
      el(
        'p',
        'muted',
        backup ? 'No reconocí contraseñas escritas en ella.' : 'No reconocí carpetas ni datos tuyos en ella.',
      ),
    );
  out.push(...notes.map(n => el('p', 'notice', n)));
  if (backup)
    out.push(
      el(
        'p',
        'notice',
        'Lleva tus carpetas y tu nombre de usuario. Guárdalo para ti; para dárselo a alguien, usa la plantilla.',
      ),
    );
  else
    out.push(
      el(
        'p',
        'muted',
        'Maestro busca carpetas, correos y contraseñas, pero no puede reconocerlo todo. Antes de compartirla, repasa sus órdenes, sus scripts y lo que escribiste con tus palabras.',
      ),
    );
  const file = el('details');
  file.append(el('summary', '', 'Ver el archivo'), el('pre', 'inside', text));
  out.push(file);
  return out;
}

// --- Importar ---

function importDialog() {
  const d = $('copies'),
    wrong = el('p', 'notice bad'),
    row = el('div', 'row end'),
    help = el('div', 'examples');
  wrong.setAttribute('role', 'alert');
  wrong.hidden = true;
  const say = e => {
    wrong.textContent = String(e);
    wrong.hidden = false;
  };
  const read = async what => {
    try {
      const a = await invoke('routine_arrive', what);
      d.close();
      await review(a);
    } catch (e) {
      say(e);
    }
  };
  const text = textInput('', () => (go.disabled = !text.value.trim()), {
      lines: 6,
      hint: '{ "maestro": 1, "name": "…" }',
    }),
    go = button('Revisar lo pegado', () => read({ text: text.value }));
  go.disabled = true;
  const sample = (b, schema) =>
    invoke('routine_sample', { schema }).then(n => n && (b.textContent = `Guardado: ${n}`), say);
  const example = button('Guardar un ejemplo', () => sample(example, false)),
    schema = button('Guardar el esquema', () => sample(schema, true)),
    ai = button('Copiar la guía para una IA', () =>
      copyText(ai, () => invoke('routine_guide', { ai: true })),
    );
  schema.title = 'Un JSON Schema: con él, tu editor completa los campos y marca los errores';
  help.append(
    button('Cómo se escribe', () => (d.close(), showFormat())),
    example,
    ai,
    schema,
  );
  row.append(
    button('Cancelar', () => d.close()),
    go,
    button('Elegir archivo', () => invoke('pick').then(path => path && read({ path })), 'solid'),
  );
  d.replaceChildren(
    el('h2', '', 'Importar una rutina'),
    el(
      'p',
      '',
      'Un archivo .maestro.json, o cualquier .json con una rutina. También puedes soltarlo en esta pantalla. Primero la revisas: no se guarda ni se ejecuta nada.',
    ),
    wrong,
    labeled('O pega aquí su texto', text),
    el('h3', '', '¿Todavía no tienes una?'),
    help,
    row,
  );
  d.showModal();
}

async function importFile(path) {
  try {
    await review(await invoke('routine_arrive', { path }));
  } catch (e) {
    problem(e);
  }
}

async function showFormat() {
  const html = await invoke('routine_guide', { ai: false });
  await show({ path: '', name: 'Cómo se escribe una rutina', kind: 'doc', html, stamp: '' });
  $('hint').textContent = 'También está en la wiki';
  current = null; // no hay un archivo que vigilar
}

// --- Revisar lo que llegó, o adaptar una que ya tienes ---

let reviewing = null; // { arrival, answers, replace, memory, id }
async function review(arrival, id = null) {
  if (!(await giveUp())) return view('ru-editor');
  draft = null;
  tellDraft();
  // Otra que llegó y dejaste a medias solo está aquí.
  if (reviewing && !reviewing.id) {
    const about = `«${reviewing.arrival.routine.name}» todavía no está guardada. Si sigues con otra, tendrás que importarla de nuevo.`,
      sure = await askToLeave('¿Dejar la que estabas revisando?', [el('p', '', about)], 'Dejarla');
    if (!sure) return view('ru-review');
  }
  reviewing = { arrival, id, answers: {}, replace: null, memory: !!arrival.memory };
  view('ru-review');
  $('rv-save').disabled = false;
  $('rv-title').textContent = id ? `Adaptar ${arrival.routine.name}` : 'Revisar antes de guardar';
  $('rv-say').textContent = arrival.problem ? `Así no se puede guardar: ${arrival.problem}` : '';
  $('rv-edit').hidden = !!id;
  $('rv-body').replaceChildren(...reviewParts(reviewing));
  $('rv-body').scrollTop = 0;
  ($('rv-body').querySelector('.need input') ?? $('rv-title')).focus({ preventScroll: true });
}
const adaptRoutine = id => invoke('routine_adapt', { id }).then(a => review(a, id), problem);

function reviewParts(rv) {
  const { arrival: a, id } = rv,
    r = a.routine,
    out = [],
    head = el('div', 'who');
  if (!id) {
    const words = el('div');
    words.append(el('b', '', r.name), el('p', 'muted', r.about || 'Sin descripción'));
    head.append(sigil(r.name || '?', r.icon), words);
    out.push(head);
  }
  for (const n of a.notes) out.push(el('p', 'notice bad', n));
  if (a.twins.length) out.push(twinBox(rv));
  if (a.needs.length)
    out.push(
      el('h3', '', 'Adáptala a tu equipo'),
      ...a.needs.map(n => needField(n, rv.answers)),
      el('p', 'muted', 'Lo que dejes vacío lo puedes elegir después.'),
    );
  else if (id)
    out.push(el('p', 'muted', 'No le falta nada: todas sus carpetas y archivos están en este equipo.'));
  if (a.missing.length)
    out.push(
      el(
        'p',
        'notice',
        `Usa ${a.missing.join(', ')}, que no encuentro en este equipo. Instálalo antes de ejecutarla.`,
      ),
    );
  if (id) return out;
  const choices = el('div'),
    fill = () => choices.replaceChildren(optionList(r, (rv.memory && a.memory?.last.values) || {}));
  fill();
  if (a.memory)
    out.push(
      check(
        'Recuperar también lo que recordaba',
        rv.memory,
        v => {
          rv.memory = v;
          fill();
        },
        `Favorita, últimas opciones y ${many(a.memory.presets.length, 'configuración guardada', 'configuraciones guardadas')}`,
      ),
    );
  out.push(el('h3', '', 'Qué hará cuando la ejecutes'));
  const at = r.repo || r.folder;
  // La que falta o no existe aquí ya se pregunta arriba.
  if (at && !hasGap(at) && !a.needs.some(n => n.was === at))
    out.push(el('p', '', r.repo ? `En una copia del proyecto ${at}.` : `Directamente en la carpeta ${at}.`));
  out.push(stepList(r));
  if (r.controls.length) out.push(el('h3', '', 'Qué podrás elegir antes de empezar'), choices);
  out.push(
    el(
      'p',
      'notice',
      'Guardarla no ejecuta nada. Cuando la ejecutes, sus pasos podrán hacer lo mismo que tú en este equipo: si no conoces a quien la escribió, léelos antes.',
    ),
  );
  return out;
}

function twinBox(rv) {
  const { twins, free } = rv.arrival,
    [twin] = twins,
    box = el('fieldset', 'twin'),
    choice = (value, name, help) => {
      const l = el('label', 'check'),
        i = el('input'),
        words = el('span', '', name);
      i.type = 'radio';
      i.name = 'twin';
      i.checked = rv.replace === value;
      i.onchange = () => (rv.replace = value);
      words.append(el('small', '', help));
      l.append(i, words);
      return l;
    };
  box.append(
    el(
      'legend',
      '',
      twin.same
        ? `Ya tienes esta rutina: «${twin.name}»`
        : twins.length > 1
          ? `Ya tienes ${twins.length} que se llaman «${twin.name}»`
          : `Ya tienes otra que se llama «${twin.name}»`,
    ),
    choice(
      null,
      twins.length > 1 ? 'Guardarla como otra más' : 'Quedarme con las dos',
      `Se guardará como «${free}»`,
    ),
    // Con varias iguales de nombre, cada una dice lo suyo: reemplazar la que no era no se nota hasta que hace falta.
    ...twins.map(t =>
      choice(
        t.id,
        twins.length > 1 ? `Reemplazar «${t.name}» (${t.id})` : 'Reemplazar la mía',
        [
          ...(twins.length > 1 ? [t.about.replace(/\.$/, ''), t.place].filter(Boolean) : []),
          'La de ahora va a la Papelera. Si usa contraseñas, tendrás que escribirlas otra vez',
        ].join('. '),
      ),
    ),
  );
  return box;
}

function needField(n, answers) {
  // No se pide aquí: acabaría escrita en la rutina.
  if (n.kind === 'secret')
    return el(
      'p',
      'notice',
      `Necesita una contraseña, «${n.name}», donde no se puede guardar a salvo (${n.places.join('. ')}). Ábrela en el editor, añade una opción de tipo Secreto y pásala al paso como variable de entorno.`,
    );
  const set = v => (answers[n.key] = v),
    what = n.kind === 'folder' ? FOLDER : FILE,
    // A la vista, y no dentro del campo: ahí desaparece al empezar a escribir.
    why = n.was
      ? `Aquí no existe: ${n.was}`
      : n.required
        ? 'Hace falta para ejecutarla'
        : 'Se puede elegir más tarde';
  let field;
  if (n.kind === 'folder' || n.kind === 'file') {
    field = el('div', 'path');
    const i = textInput(answers[n.key] ?? '', set);
    field.append(
      i,
      button('Elegir', async () => {
        const p = await invoke(what[1]);
        if (p) set((i.value = p));
      }),
    );
  } else field = textInput(answers[n.key] ?? '', set);
  const l = labeled(`${GAP[n.kind]}: ${n.name}`, field, [why, ...n.places].join('. '));
  l.classList.add('need');
  return l;
}

// Entero y sin adornos: es lo que hay que leer antes de fiarse.
function stepList(r) {
  const list = el('ol', 'steps'),
    asked = w => {
      const c = r.controls.find(c => c.id === w.control),
        name = c?.label ?? w.control;
      if (c?.kind === 'switch') return `${w.is === 'true' ? 'con' : 'sin'} «${name}»`;
      return `si «${name}» es ${c?.options.find(o => o.value === w.is)?.label ?? w.is}`;
    };
  const one = (s, last) => {
    const li = el('li'),
      exact = [];
    if (s.kind === 'copy') exact.push(s.from, `→ ${s.to}`);
    else if (s.kind === 'open') exact.push(s.target);
    else {
      exact.push(...Object.entries(s.env).map(([k, v]) => `${k}=${v}`), joinWords(s.cmd));
      if (s.dir) exact.unshift(`en ${s.dir}`);
      if (s.ready)
        exact.push(
          s.ready.startsWith('dice:')
            ? `listo cuando escriba «${s.ready.slice(5).trim()}»`
            : `listo cuando responda ${s.ready}`,
        );
    }
    const when = [WORK[s.kind], ...s.when.map(asked), ...(last ? ['siempre, al terminar'] : [])];
    li.append(el('b', '', s.label), el('small', '', when.join(' · ')), el('pre', 'inside', exact.join('\n')));
    if (s.script && s.kind !== 'copy' && s.kind !== 'open') {
      const d = el('details');
      d.open = s.script.length < 600;
      d.append(
        el('summary', '', `Su script (${many(s.script.trim().split('\n').length, 'línea', 'líneas')})`),
        el('pre', 'inside', s.script),
      );
      li.append(d);
    }
    return li;
  };
  const full = whole(r);
  list.append(...full.steps.map(s => one(s, false)), ...full.finally.map(s => one(s, true)));
  return list;
}

// Con qué llega cada opción. Lo que vale se escribe tal cual en los pasos: detrás de un nombre inocente cabe una orden.
function optionList(r, values) {
  const list = el('ul', 'steps');
  for (const c of r.controls) {
    const li = el('li'),
      v = valueOf(c, values),
      said = [`{${c.id}}`, ASKED[c.kind]];
    let exact = '';
    if (c.kind === 'switch') said.push(v === 'true' ? 'viene activado' : 'viene apagado');
    else if (c.kind === 'choice') {
      const came = c.options.find(o => o.value === v)?.label || v;
      said.push(c.options.length ? `viene en «${came}»` : 'sin nada que elegir');
      exact = c.options
        .map(o => (o.label && o.label !== o.value ? `${o.label}: ${o.value}` : o.value))
        .join('\n');
    } else if (c.kind !== 'secret') {
      said.push(v ? 'viene con esto' : 'viene sin nada');
      exact = v;
    }
    li.append(el('b', '', c.label), el('small', '', said.join(' · ')));
    if (exact) li.append(el('pre', 'inside', exact));
    list.append(li);
  }
  return list;
}

const reviewed = rv => ({
  routine: rv.arrival.routine,
  memory: rv.memory ? rv.arrival.memory : null,
  answers: rv.answers,
});
// `still` dice si sigue haciendo falta cuando le llega el turno.
async function receive(reviewed, replace, still) {
  // En fila: una contraseña que se esté guardando es de la anterior y no puede llegar a la nueva.
  const go = async () => (await still()) && invoke('routine_receive', { reviewed, replace }),
    id = await (replace ? inLine(replace, go) : go());
  if (id) unsaved.delete(replace); // era para lo que hacía la anterior
  return id;
}
$('rv-save').onclick = async () => {
  const rv = reviewing,
    still = async () => (await decided(), reviewing === rv);
  $('rv-save').disabled = true;
  try {
    let { id } = rv;
    if (id) await invoke('routine_adapted', { id, answers: rv.answers });
    else id = await receive(reviewed(rv), rv.replace, still);
    if (!id) return;
    versions.delete(id);
    await readShelf();
    if (!(await still())) return;
    reviewing = null;
    openRoutine(id);
  } catch (e) {
    if (await still()) $('rv-say').textContent = String(e);
  } finally {
    if ((await still()) || !reviewing) $('rv-save').disabled = false;
  }
};
$('rv-edit').onclick = async () => {
  const rv = reviewing;
  $('rv-edit').disabled = true;
  try {
    const [r, memory] = await invoke('routine_settle', { reviewed: reviewed(rv) }),
      { replace, arrival } = rv;
    if (reviewing !== rv) return;
    // Antes de soltarla: si prefieres seguir con la que tenías a medias, esta tiene que seguir aquí.
    if (!(await giveUp())) return view('ru-editor');
    draft = reviewing = null;
    // Lo elegido aquí sigue valiendo al guardarla desde el editor.
    const mine = arrival.twins.find(t => t.id === replace),
      note = mine
        ? `Todavía no está guardada. Al guardarla reemplaza a «${mine.name}».`
        : 'Todavía no está guardada.',
      name = mine || !arrival.twins.length ? r.name : arrival.free;
    editRoutine({ ...r, id: '', name }, note, { replace, memory });
  } catch (e) {
    $('rv-say').textContent = String(e);
  } finally {
    $('rv-edit').disabled = false;
  }
};
$('rv-cancel').onclick = () => {
  const { id } = reviewing;
  reviewing = null;
  id ? openRoutine(id) : VIEWS.rutinas();
};
