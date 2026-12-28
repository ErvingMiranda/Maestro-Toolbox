'use strict';
// Crear y cambiar rutinas sin escribir código.

const WORK = {
  run: 'Ejecutar un programa o un script',
  serve: 'Dejar un programa funcionando',
  copy: 'Copiar un archivo o una carpeta',
  open: 'Abrir algo',
};
const ASKED = {
  switch: 'Interruptor',
  choice: 'Lista para elegir',
  text: 'Texto',
  file: 'Archivo',
  folder: 'Carpeta',
  secret: 'Secreto',
};
const newStep = kind => ({
  label: '',
  kind,
  when: [],
  optional: false,
  cmd: [],
  script: '',
  dir: '',
  env: {},
  inputs: [],
  outputs: [],
  ready: '',
  limit: 0,
  retries: 0,
  from: '',
  to: '',
  target: '',
});
const newOption = () => ({
  id: '',
  label: '',
  help: '',
  kind: 'switch',
  default: '',
  options: [],
  personal: false,
});
const blank = () => ({
  id: '',
  name: '',
  about: '',
  icon: '',
  repo: null,
  folder: null,
  ports: {},
  controls: [],
  steps: [newStep('run')],
  finally: [],
});

// El programa y sus argumentos en una línea. Solo las comillas dobles juntan palabras: no es una terminal.
const joinWords = list =>
  list.map(w => (/[\s"]/.test(w) || !w ? `"${w.replaceAll('"', '""')}"` : w)).join(' ');
function splitWords(text) {
  const out = [];
  let word = null,
    quoted = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (c === '"') {
      if (quoted && text[i + 1] === '"') {
        word += '"';
        i++;
      } else quoted = !quoted;
      word ??= '';
    } else if (/\s/.test(c) && !quoted) {
      if (word !== null) out.push(word);
      word = null;
    } else word = (word ?? '') + c;
  }
  if (word !== null) out.push(word);
  return out;
}
// «Con tu cuaderno» → `con_tu_cuaderno`, para nombrar la opción dentro de los pasos.
const codeName = text =>
  plain(text)
    .replace(/ñ/g, 'n')
    .replace(/[^a-z0-9]+/g, '_')
    .replace(/^_|_$/g, '')
    .slice(0, 30);

let draft = null, // la rutina que se está escribiendo
  original = '', // cómo estaba al empezar, como formulario y como texto
  written = '',
  lastField = null; // dónde escribir un marcador al pulsarlo

const labeled = (name, input, help) => {
  const l = el('label', 'field'),
    s = el('span', '', name);
  if (help) s.append(el('small', '', help));
  l.append(s, input);
  return l;
};
function textInput(value, set, { lines, hint, mark } = {}) {
  const i = el(lines ? 'textarea' : 'input');
  if (lines) i.rows = lines;
  i.spellcheck = false;
  i.autocomplete = 'off';
  i.value = value;
  if (hint) i.placeholder = hint;
  i.oninput = () => set(i.value);
  if (mark) i.onfocus = () => (lastField = i);
  return i;
}
function options(list, value, set) {
  const s = el('select');
  s.append(...Object.entries(list).map(([v, t]) => new Option(t, v)));
  s.value = value;
  s.onchange = () => set(s.value);
  return s;
}
function check(label, on, set, help) {
  const c = { id: '', label, help: help ?? '', kind: 'switch' };
  return optionField('', c, String(on), v => set(v === 'true'));
}
const lines = text => text.split('\n').map(l => l.trim()).filter(Boolean); // prettier-ignore
// Una ruta elegida, para un campo con marcadores: sus llaves son parte del nombre.
const literal = path => path.replace(/[{}]/g, '$&$&');
const pathInput = (value, set, what, more) => {
  const box = el('div', 'path'),
    i = textInput(value, set, more);
  for (const [name, cmd] of what)
    box.append(
      button(name, async () => {
        const p = await invoke(cmd);
        if (!p) return;
        set(more?.mark ? literal(p) : p);
        paintDraft(); // mientras elegías pudo rehacerse el formulario, y este campo ya no sería el que se ve
      }),
    );
  box.prepend(i);
  return box;
};
const FILE = ['Archivo', 'pick'],
  FOLDER = ['Carpeta', 'space_pick'];

// Subir, bajar y quitar, igual para pasos y opciones.
function mover(list, i) {
  const box = el('div', 'mover'),
    go = (to, name, label) => {
      const b = button(name, () => {
        const [x] = list.splice(i, 1);
        if (to !== null) list.splice(to, 0, x);
        else if (list === draft.controls)
          // Lo que dependía de ella se queda sin condición.
          for (const s of own(x) ? [...draft.steps, ...draft.finally] : [])
            s.when = s.when.filter(w => w.control !== x.id);
        paintDraft(to === null ? 0 : to - i);
      });
      b.setAttribute('aria-label', label);
      b.title = label;
      b.disabled = to !== null && (to < 0 || to >= list.length);
      return b;
    };
  box.append(go(i - 1, '↑', 'Subir'), go(i + 1, '↓', 'Bajar'), go(null, '×', 'Quitar'));
  return box;
}

// Los que ya rellena Maestro: una opción no puede llamarse igual.
const TAKEN = ['carpeta', 'datos', 'ejecucion', 'rama', 'commit', 'hoy', 'ahora'];
const used = (id, o) => TAKEN.includes(id) || draft.controls.some(c => c !== o && c.id === id);
// En un texto pegado puede haber dos opciones con el mismo nombre: ahí no se sabe a cuál se refiere cada paso.
const own = o => o.id && !used(o.id, o);
function freeName(name, o) {
  let id = name || 'opcion';
  for (let n = 2; used(id, o); n++) id = `${name || 'opcion'}_${n}`;
  return id;
}

function optionEditor(o, i) {
  const box = el('div', 'piece'),
    top = el('div', 'top'),
    auto = !o.id || o.id === codeName(o.label);
  // Al terminar de escribir, no con cada letra: a medio camino puede llamarse como otra.
  const call = id => {
    if (own(o)) rename(o.id, id);
    o.id = id;
    repaint();
  };
  const id = textInput(o.id, () => {}),
    name = textInput(o.label, v => (o.label = v), { hint: 'Lo que verás al ejecutar' });
  id.onchange = () => id.value.trim() && call(freeName(id.value.trim(), o));
  name.onchange = () => (auto ? call(freeName(codeName(o.label), o)) : repaint());
  name.setAttribute('aria-label', 'Texto de la opción');
  const kind = options(ASKED, o.kind, v => {
    o.kind = v;
    o.default = '';
    paintDraft();
  });
  kind.setAttribute('aria-label', 'Tipo de opción');
  top.append(name, kind, mover(draft.controls, i));
  box.append(top);
  if (o.kind === 'switch')
    box.append(check('Activada de entrada', o.default === 'true', v => (o.default = String(v))));
  else if (o.kind === 'choice') {
    const text = o.options
      .map(x => (x.label && x.label !== x.value ? `${x.value} = ${x.label}` : x.value))
      .join('\n');
    const read = v =>
      (o.options = lines(v).map(l => {
        const [value, ...label] = l.split('=').map(x => x.trim());
        return { value, label: label.join('=') || value };
      }));
    const choices = textInput(text, read, { lines: 3 });
    choices.onchange = repaint;
    box.append(labeled('Qué se puede elegir', choices, 'Una por línea: valor = lo que se lee'));
  } else if (o.kind === 'secret')
    box.append(
      el(
        'p',
        'muted',
        `Se guarda en el almacén de contraseñas de tu sistema. Solo llega a donde escribas {${o.id || 'nombre'}}, por ejemplo en una variable de entorno: CLAVE={${o.id || 'nombre'}}`,
      ),
    );
  else
    box.append(
      labeled(
        'Valor de entrada',
        textInput(o.default, v => (o.default = v)),
      ),
    );
  const more = el('details');
  more.append(
    el('summary', '', 'Más'),
    labeled(
      'Explicación',
      textInput(o.help, v => (o.help = v)),
    ),
    labeled('Nombre dentro de los pasos', id, 'Se escribe entre llaves: {nombre}'),
    check(
      'Da acceso a datos míos',
      o.personal,
      v => (o.personal = v),
      'Se apaga sola si el código viene de fuera.',
    ),
  );
  box.append(more);
  return box;
}

// Cambia `{antes}` por `{ahora}` donde se use la opción.
function rename(before, now) {
  if (before === now) return;
  const swap = x =>
    typeof x === 'string'
      ? x.replaceAll(`{${before}}`, `{${now}}`)
      : Array.isArray(x)
        ? x.map(swap)
        : x && typeof x === 'object'
          ? Object.fromEntries(Object.entries(x).map(([k, v]) => [k, swap(v)]))
          : x;
  for (const group of ['steps', 'finally'])
    for (const s of draft[group]) {
      const { script, ...rest } = s;
      Object.assign(s, swap(rest), { script });
      for (const w of s.when) if (w.control === before) w.control = now;
    }
}

function stepEditor(s, i, group) {
  const box = el('div', 'piece'),
    top = el('div', 'top'),
    kinds = group === draft.finally ? { run: WORK.run, copy: WORK.copy, open: WORK.open } : WORK,
    name = textInput(s.label, v => (s.label = v), { hint: 'Nombre del paso' });
  name.setAttribute('aria-label', `Nombre del paso ${i + 1}`);
  const kind = options(kinds, s.kind, v => {
    s.kind = v;
    paintDraft();
  });
  kind.setAttribute('aria-label', `Qué hace el paso ${i + 1}`);
  top.append(el('b', 'n', String(i + 1)), name, kind, mover(group, i));
  box.append(top);
  const more = el('details');
  more.append(el('summary', '', 'Más'));
  if (s.kind === 'copy') {
    const from = pathInput(s.from, v => (s.from = v), [FILE, FOLDER], { mark: true });
    box.append(
      labeled('Qué se copia', from),
      labeled(
        'A dónde',
        pathInput(s.to, v => (s.to = v), [FOLDER], { mark: true }),
      ),
    );
    box.append(
      el(
        'p',
        'muted',
        'El original no se toca. Si el destino ya existe, el paso falla en vez de sobrescribirlo.',
      ),
    );
  } else if (s.kind === 'open') {
    const hint = 'Un enlace, un documento, una carpeta o el nombre de una aplicación';
    box.append(
      labeled(
        'Qué se abre',
        pathInput(s.target, v => (s.target = v), [FILE, FOLDER], { hint, mark: true }),
      ),
    );
  } else {
    const inline = () => {
      const can = ['powershell', 'pwsh', 'python', 'python3', 'node', 'bash', 'sh'].includes(s.cmd[0]);
      script.hidden = !can && !s.script;
    };
    const write = v => {
      s.cmd = splitWords(v);
      inline();
    };
    const pick = async cmd => {
      const p = await invoke(cmd);
      if (!p) return;
      s.cmd = [literal(p)];
      paintDraft();
    };
    // Un argumento de varias líneas no cabe en un campo de una: se perdería al tocarlo.
    const tall = s.cmd.some(w => w.includes('\n')) ? 4 : 0,
      line = textInput(joinWords(s.cmd), write, { hint: 'npm run dev', mark: true, lines: tall }),
      path = el('div', 'path');
    path.append(
      line,
      button('Archivo', () => pick('pick')),
    );
    const script = labeled(
      'O escribe aquí el script',
      textInput(s.script, v => (s.script = v), { lines: 5 }),
      'Las opciones llegan como variables de entorno: MAESTRO_NOMBRE. Los secretos, no.',
    );
    box.append(labeled('Programa y argumentos', path, 'Usa comillas dobles si algo lleva espacios'), script);
    inline();
    if (s.kind === 'serve') {
      const hint = 'http://localhost:{puerto.web}/';
      box.append(
        labeled(
          'Está listo cuando responde',
          textInput(s.ready, v => (s.ready = v), { hint, mark: true }),
          'O lo que escribe al estarlo: dice:Servidor listo. Vacío: cuando se abre',
        ),
      );
    }
    const env = Object.entries(s.env).map(([k, v]) => `${k}=${v}`);
    const readEnv = v =>
      (s.env = Object.fromEntries(
        lines(v).map(l => [l.split('=')[0].trim(), l.slice(l.indexOf('=') + 1).trim()]),
      ));
    more.append(
      labeled(
        'Carpeta',
        textInput(s.dir, v => (s.dir = v), { mark: true }),
        'Dentro del proyecto. Vacía, su raíz',
      ),
      labeled(
        'Variables de entorno',
        textInput(env.join('\n'), readEnv, { lines: 2, mark: true }),
        'Una por línea: NOMBRE=valor',
      ),
    );
    // Los del final se hacen siempre, así que no se pueden saltar.
    if (s.kind === 'run' && draft.repo !== null && group === draft.steps)
      more.append(
        labeled(
          'Saltar si no cambian estos archivos',
          textInput(s.inputs.join('\n'), v => (s.inputs = lines(v)), { lines: 2, hint: 'package-lock.json' }),
        ),
        labeled(
          'Lo que deja preparado',
          textInput(s.outputs.join('\n'), v => (s.outputs = lines(v)), { lines: 2, hint: 'node_modules' }),
          'Se conserva para la próxima vez',
        ),
      );
  }
  // De qué depende: un interruptor o una lista de arriba.
  const asks = draft.controls.filter(c => c.id && (c.kind === 'switch' || c.kind === 'choice')),
    list = { '': 'Siempre' };
  for (const c of asks)
    if (c.kind === 'switch') {
      list[`${c.id}=true`] = `Con «${c.label}»`;
      list[`${c.id}=false`] = `Sin «${c.label}»`;
    } else for (const x of c.options) list[`${c.id}=${x.value}`] = `Si «${c.label}» es ${x.label}`;
  // Sin nada de qué depender todavía puede quedar una condición antigua, y hay que poder quitarla.
  if (asks.length || s.when.length) {
    const conditions = el('div', 'conditions'),
      now = s.when.map(w => `${w.control}=${w.is}`);
    [...now, ...(asks.length ? [''] : [])].forEach((value, k) => {
      const free = { ...list };
      if (k) free[''] = 'y además…';
      free[value] ??= `${value}, que ya no existe`;
      const pick = options(free, value, v => {
        now[k] = v;
        s.when = now
          .filter(Boolean)
          .map(x => ({ control: x.split('=')[0], is: x.slice(x.indexOf('=') + 1) }));
        paintDraft();
      });
      if (k) pick.setAttribute('aria-label', 'Otra condición');
      conditions.append(pick);
    });
    box.append(labeled('Cuándo', conditions));
  }
  more.append(check('Seguir aunque falle', s.optional, v => (s.optional = v)));
  if (s.kind === 'run' || s.kind === 'serve') {
    const limit = textInput(
      s.limit ? String(+(s.limit / 60).toFixed(2)) : '',
      v => (s.limit = Math.round(Math.max(0, Number(v) || 0) * 60)),
    );
    limit.type = 'number';
    limit.min = 0;
    limit.step = 'any';
    const usual = group === draft.finally ? '1' : s.kind === 'serve' ? '5 para estar listo' : '30';
    more.append(labeled('Minutos de paciencia', limit, `Vacío: ${usual}`));
    const tries = textInput(
      s.retries ? String(s.retries) : '',
      v => (s.retries = Math.min(10, Math.max(0, Math.round(Number(v) || 0)))),
    );
    tries.type = 'number';
    tries.min = 0;
    tries.max = 10;
    more.append(
      labeled(
        'Si falla, repetirlo',
        tries,
        s.kind === 'serve'
          ? 'Cuántas veces, si no llega a arrancar. Vacío: ninguna'
          : 'Cuántas veces. Solo si repetirlo no estropea nada. Vacío: ninguna',
      ),
    );
  }
  box.append(more);
  return box;
}

function markers() {
  const box = el('div', 'chips marks'),
    list = { '{carpeta}': 'Donde está el proyecto', '{datos}': 'Una carpeta desechable de esta ejecución' };
  for (const p of Object.keys(draft.ports)) list[`{puerto.${p}}`] = `El puerto libre para ${p}`;
  for (const c of draft.controls) if (c.id && c.kind !== 'switch') list[`{${c.id}}`] = c.label;
  if (draft.repo !== null) Object.assign(list, { '{rama}': 'La versión elegida', '{commit}': 'Su commit' });
  Object.assign(list, { '{hoy}': 'La fecha, como 2026-01-31', '{ahora}': 'La fecha y la hora' });
  for (const [mark, what] of Object.entries(list)) {
    const b = button(mark, () => {
      if (!lastField?.isConnected) return;
      lastField.setRangeText(mark, lastField.selectionStart, lastField.selectionEnd, 'end');
      lastField.dispatchEvent(new Event('input'));
      lastField.focus();
    });
    b.title = what;
    b.onpointerdown = e => e.preventDefault(); // sin quitar el foco del campo
    box.append(b);
  }
  return box;
}

function portEditor() {
  const text = Object.entries(draft.ports).map(([k, v]) => `${k} = ${v}`);
  const readPorts = v =>
    (draft.ports = Object.fromEntries(
      lines(v)
        .map(l => l.split('=').map(x => x.trim()))
        .filter(([k]) => k)
        .map(([k, p]) => [k, Math.min(65535, Math.max(0, Number(p) || 0))]),
    ));
  const ports = textInput(text.join('\n'), readPorts, { lines: 2, hint: 'web = 5173' });
  ports.onchange = repaint;
  return labeled(
    'Puertos',
    ports,
    'Uno por línea. Si está ocupado se usa otro, y en los pasos se escribe {puerto.web}',
  );
}

// Al salir de un campo, primero tiene que llegar el foco adonde va. Y con el ratón apretado, repintar se comería
// la pulsación: se espera a que suelte.
let pressed = false;
addEventListener('pointerdown', () => (pressed = true), true);
for (const end of ['pointerup', 'pointercancel']) addEventListener(end, () => (pressed = false), true);
function repaint() {
  if (!pressed) return setTimeout(paintDraft);
  const later = () => {
    const a = document.activeElement;
    // Una lista recién abierta se cerraría. Al elegir ya se repinta y, si no eliges, al salir de ella.
    // Las condiciones no esperan: lo que ofrecen depende de lo que acabas de cambiar.
    if (a.tagName === 'SELECT' && $('ru-form').contains(a) && !a.closest('.conditions'))
      a.addEventListener('blur', repaint, { once: true });
    else paintDraft();
  };
  addEventListener('pointerup', () => setTimeout(later), { once: true, capture: true });
}

// Qué campo tiene el foco, contado dentro de su pieza, para devolvérselo al rehacer el formulario.
const pieces = () => [...$('ru-form').querySelectorAll('.piece')];
function focused() {
  const a = document.activeElement;
  if (!$('ru-form').contains(a)) return null;
  const home = a.closest('.piece'),
    same = [...(home ?? $('ru-form')).querySelectorAll(a.tagName)].filter(x => x.closest('.piece') === home);
  return {
    piece: pieces().indexOf(home),
    tag: a.tagName,
    n: same.indexOf(a),
    open: !!a.closest('details'),
    from: a.selectionStart,
    to: a.selectionEnd,
  };
}
function refocus(at, jump) {
  if (!at) return;
  const all = pieces(),
    home = at.piece < 0 ? null : all[Math.min(at.piece + jump, all.length - 1)],
    same = [...(home ?? $('ru-form')).querySelectorAll(at.tag)].filter(x => x.closest('.piece') === home),
    x = same[at.n];
  if (x && at.open) x.closest('details')?.setAttribute('open', '');
  (x && !x.disabled ? x : home?.querySelector('input'))?.focus({ preventScroll: true });
  // Solo los campos de texto tienen cursor.
  if (Number.isInteger(at.from) && Number.isInteger(x?.selectionStart)) x.setSelectionRange(at.from, at.to);
}

// `jump` es cuántos sitios se movió la pieza que tenía el foco.
function paintDraft(jump = 0) {
  if (!draft) return;
  const body = $('ru-form'),
    at = body.scrollTop,
    focus = focused(),
    who = el('div', 'who');
  const face = () => who.firstChild.replaceWith(sigil(draft.name || '?', draft.icon));
  who.append(
    sigil(draft.name || '?', draft.icon),
    labeled(
      'Nombre',
      textInput(draft.name, v => {
        draft.name = v;
        face();
      }),
    ),
    labeled(
      'Sello',
      Object.assign(
        textInput(draft.icon, v => {
          draft.icon = v;
          face();
        }),
        { maxLength: 4, placeholder: 'Mo' },
      ),
    ),
  );
  const git = draft.repo !== null,
    where = options(
      { carpeta: 'En una carpeta', git: 'En la versión que elija de un proyecto Git' },
      git ? 'git' : 'carpeta',
      v => {
        const path = draft.repo || draft.folder || '';
        draft.repo = v === 'git' ? path : null;
        draft.folder = v === 'git' ? null : path;
        paintDraft();
      },
    ),
    path = pathInput(draft.repo ?? draft.folder ?? '', v => (draft[git ? 'repo' : 'folder'] = v), [FOLDER], {
      hint: git ? 'La carpeta de tu proyecto' : 'Opcional',
    });
  path.firstChild.setAttribute('aria-label', git ? 'Carpeta del proyecto' : 'Carpeta');
  const add = (text, group, make) =>
    button(
      text,
      () => {
        group.push(make());
        paintDraft();
        // Directo a escribir en la nueva, que es la última de su grupo.
        const groups = [draft.controls, draft.steps, draft.finally],
          upTo = groups.slice(0, groups.indexOf(group) + 1);
        pieces()[upTo.flat().length - 1].querySelector('input').focus();
      },
      'add',
    );
  body.replaceChildren(
    who,
    labeled(
      'Para qué sirve',
      textInput(draft.about, v => (draft.about = v)),
    ),
    labeled('Dónde trabaja', where, git ? 'Se prepara una copia aparte: tu carpeta no cambia' : ''),
    path,
    el('h3', '', 'Qué se elige antes de ejecutar'),
    ...draft.controls.map(optionEditor),
    add('Añadir una opción', draft.controls, newOption),
    el('h3', '', 'Pasos'),
    ...draft.steps.map((s, i) => stepEditor(s, i, draft.steps)),
    add('Añadir un paso', draft.steps, () => newStep('run')),
    el('h3', '', 'Al terminar, pase lo que pase'),
    el('p', 'muted', 'También si algo falla o la detienes. Los programas que abrió se cierran solos.'),
    ...draft.finally.map((s, i) => stepEditor(s, i, draft.finally)),
    add('Añadir un paso final', draft.finally, () => newStep('run')),
    el('h3', '', 'Lo que Maestro rellena'),
    el('p', 'muted', 'Pulsa uno para escribirlo donde tengas el cursor.'),
    markers(),
    portEditor(),
  );
  body.scrollTop = at;
  refocus(focus, jump);
}

const whole = r => {
  const full = s => ({ ...newStep('run'), ...s });
  return { ...blank(), ...r, steps: r.steps.map(full), finally: (r.finally ?? []).map(full) };
};
const changed = () =>
  JSON.stringify(draft) !== original || (!$('ru-text').hidden && $('ru-text').value !== written);
const giveUp = () =>
  !draft ||
  !changed() ||
  ask(
    '¿Salir sin guardar?',
    [
      el(
        'p',
        '',
        `Perderás lo que cambiaste en ${draft.name.trim() ? `«${draft.name.trim()}»` : 'la rutina nueva'}.`,
      ),
    ],
    'Salir sin guardar',
  );

async function editRoutine(r, note = '') {
  // Quizá dejaste otra a medias para mirar algo.
  if (!(await giveUp())) return view('ru-editor');
  draft = whole(r);
  original = JSON.stringify(draft);
  view('ru-editor');
  $('ru-etitle').textContent = r.id ? `Editar ${r.name}` : 'Nueva rutina';
  $('ru-say').textContent = note;
  asText(false);
  paintDraft();
  $('ru-form').scrollTop = 0;
}

// El mismo contenido escrito, para cambiarlo de golpe. Lleva tus rutas: para darlo a alguien está Compartir.
async function asText(on) {
  if (on) {
    const routine = { ...draft, folder: draft.folder || null };
    $('ru-text').value = written = await invoke('routine_text', { routine });
  }
  $('ru-text').hidden = !on;
  $('ru-form').hidden = on;
  $('ru-swap').textContent = on ? 'Volver al formulario' : 'Ver como texto';
}
// Sin tocar el texto vale lo que ya había, aunque esté a medias.
const fromText = async () =>
  $('ru-text').value === written
    ? draft
    : whole({ ...(await invoke('routine_parse', { text: $('ru-text').value })), id: draft.id });
$('ru-swap').onclick = async () => {
  $('ru-say').textContent = '';
  try {
    if ($('ru-text').hidden) {
      await asText(true);
      return tellForm('Así se guarda en tu equipo, con tus carpetas. Para dársela a alguien, usa Compartir.');
    }
    draft = await fromText();
    asText(false);
    paintDraft();
  } catch (e) {
    tellForm(e);
  }
};
const tellForm = e => ($('ru-say').textContent = String(e));
$('ru-save').onclick = async () => {
  $('ru-save').disabled = true; // dos pulsaciones guardarían dos rutinas
  try {
    const r = $('ru-text').hidden ? draft : await fromText(),
      id = await invoke('routine_save', { routine: { ...r, folder: r.folder || null } });
    versions.delete(id);
    await readShelf();
    draft = null;
    openRoutine(id);
  } catch (e) {
    tellForm(e);
  }
  $('ru-save').disabled = false;
};
$('ru-cancel').onclick = async () => {
  const { id } = draft;
  if (!(await giveUp())) return;
  draft = null;
  id ? openRoutine(id) : VIEWS.rutinas();
};

// --- Empezar una ---

const STARTS = [
  {
    name: 'De un proyecto o un script',
    about:
      'Elige una carpeta y Maestro propone los pasos según lo que encuentre. También puedes soltarla aquí.',
    acts: [
      ['Carpeta', () => invoke('space_pick').then(p => p && suggestFrom(p))],
      ['Archivo', () => invoke('pick').then(p => p && suggestFrom(p))],
    ],
  },
  {
    name: 'Abrir varias cosas a la vez',
    about: 'Tu espacio para estudiar, trabajar o jugar: aplicaciones, documentos y enlaces de una sola vez.',
    acts: [
      [
        'Empezar',
        () =>
          editRoutine({
            ...blank(),
            name: 'Ponerme a estudiar',
            steps: [
              { ...newStep('open'), label: 'Abrir mis apuntes' },
              { ...newStep('open'), label: 'Abrir la música', optional: true },
              { ...newStep('open'), label: 'Abrir el aula virtual' },
            ],
          }),
      ],
    ],
  },
  {
    name: 'Copia de seguridad',
    about: 'Copia una carpeta a otro sitio con la fecha en el nombre, sin tocar la original.',
    acts: [
      [
        'Empezar',
        () =>
          editRoutine({
            ...blank(),
            name: 'Copia de seguridad',
            controls: [
              { ...newOption(), id: 'origen', label: 'Qué carpeta', kind: 'folder' },
              { ...newOption(), id: 'destino', label: 'Dónde guardarla', kind: 'folder' },
            ],
            steps: [
              {
                ...newStep('copy'),
                label: 'Copiar la carpeta',
                from: '{origen}',
                to: '{destino}/Copia {ahora}',
              },
            ],
          }),
      ],
    ],
  },
  {
    name: 'Desde cero',
    about:
      'Un formulario en blanco, o una rutina que ya existe: en un archivo, en un texto o escrita por una IA.',
    acts: [
      ['En blanco', () => editRoutine(blank())],
      ['Importar', () => importDialog()],
    ],
  },
];
const starters = () =>
  STARTS.map(s => {
    const c = el('section'),
      row = el('div', 'examples');
    row.append(...s.acts.map(([name, go]) => button(name, () => ($('copies').close(), go()))));
    c.append(el('h3', '', s.name), el('p', '', s.about), row);
    return c;
  });

function newRoutine() {
  const d = $('copies'),
    grid = el('div', 'guide'),
    row = el('div', 'row');
  grid.append(...starters());
  row.append(button('Cancelar', () => d.close()));
  d.replaceChildren(el('h2', '', 'Nueva rutina'), grid, row);
  d.showModal();
}

async function suggestFrom(path) {
  try {
    const r = await invoke('routine_suggest', { path });
    if (!r.steps.length) r.steps = [newStep('run')];
    const inside =
      r.repo && r.repo !== path
        ? ` Está dentro de «${folderName(r.repo)}», así que se ejecutará en una copia de todo ese proyecto.`
        : '';
    editRoutine(r, `Es una propuesta: revisa los pasos antes de guardarla.${inside}`);
  } catch (e) {
    problem(e);
  }
}
