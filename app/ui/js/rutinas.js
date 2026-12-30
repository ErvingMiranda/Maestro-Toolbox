'use strict';
// Rutinas: la lista, lo que está en marcha y la señal del menú.

const SAID = {
  preparing: 'Preparando…',
  asking: 'Necesita tu permiso',
  running: 'En marcha',
  ready: 'Lista y funcionando',
  stopping: 'Deteniendo y recogiendo…',
  done: 'Terminó bien',
  unfinished: 'Hizo lo suyo, pero quedó algo por recoger',
  failed: 'No se pudo completar',
  stopped: 'La detuviste',
  interrupted: 'Maestro se cerró antes de que terminara',
};
const isOver = v => ['done', 'unfinished', 'failed', 'stopped', 'interrupted'].includes(v.state);
let shelf = { list: [], history: [] };
let runs = []; // las que están en marcha
let beating = 0;
const again = new Map(); // ejecución que se está deteniendo → con qué volver a empezar
const unseen = new Set(); // las que fallaron y aún no has mirado
const launched = new Map(); // rutina → cuándo la ejecutaste y qué salió, para que un doble clic no la lance dos veces
const sent = new Map(); // ejecuciones que aún no ha visto el pulso, y de qué rutina: pueden acabar antes de que mire

const saved = id => shelf.list.find(s => s.id === id);
const queues = new Map(); // rutina → lo que todavía se está guardando de ella
const touched = new Map(); // rutina → cuándo la cambiaste aquí por última vez, contando cambios
let touches = 0;
const unsaved = new Map(); // rutina → contraseñas que no se pudieron guardar: opción → { value, at, why }
const looks = new Map(); // campo de una contraseña → cómo ponerlo al día
const LATE =
  'La contraseña ya se había guardado cuando vaciaste el campo, así que ahora vale la nueva. Si no la quieres, escribe otra o pulsa «Quitar».';
let readings = 0; // lecturas pedidas, y cuál es la que se ve
let reading = 0;

// Lo de una misma rutina va en fila. A la vez, un guardado podría llegar después que otro más nuevo y borrarlo.
function inLine(id, work) {
  const turn = (queues.get(id) ?? Promise.resolve()).then(work);
  queues.set(
    id,
    turn.catch(() => {}),
  );
  return turn;
}

function apart(id, control, what) {
  if (!unsaved.has(id)) unsaved.set(id, new Map());
  unsaved.get(id).set(control, { ...what, at: ++touches });
}

// Al cambiar el nombre de una opción, la contraseña que quedó sin guardar sigue siendo suya. Si ya no es una, sobra.
function follow(id, names, { controls }) {
  const left = [...(unsaved.get(id) ?? [])].map(([control, what]) => [names[control] ?? control, what]),
    secret = ([control]) => controls.some(c => c.id === control && c.kind === 'secret');
  if (left.length) unsaved.set(id, new Map(left.filter(secret)));
}

// Guarda una contraseña, o la quita con `null`. Si no se puede, queda apuntada: nada se ejecuta con la de antes sin que lo sepas.
// `wanted` dice si sigue haciendo falta: pudiste arrepentirte mientras tanto.
async function storeSecret(id, control, value, wanted = () => true) {
  try {
    await invoke('routine_secret', { id, control, value });
    const still = wanted();
    unsaved.get(id)?.delete(control);
    return still;
  } catch (e) {
    if (!wanted()) return;
    apart(id, control, { value, why: e });
    throw e;
  }
}

// El aviso de una contraseña que falló se retira cuando deja de ser verdad.
let complaint = null;
function complain(e) {
  problem(e);
  complaint = $('answer').firstChild;
}
function calm() {
  if (complaint && $('answer').firstChild === complaint) $('answer').replaceChildren();
  complaint = null;
}

async function readShelf() {
  const mine = ++readings,
    since = touches;
  await Promise.all(queues.values());
  const fresh = await invoke('routines');
  if (mine < reading) return; // ya se ve una lectura más nueva
  reading = mine;
  // Lo que cambiaste mientras se leía vale más que lo leído.
  for (const s of fresh.list) if (touched.get(s.id) > since) s.memory = saved(s.id)?.memory ?? s.memory;
  shelf = fresh;
  // El núcleo no manda los campos vacíos de cada paso.
  for (const { routine: r } of shelf.list)
    if (r) for (const g of ['steps', 'finally']) r[g] = r[g].map(s => ({ ...newStep(), ...s }));
}

// --- Lo que comparten la lista y el detalle ---

// Lo elegido para una opción, con la misma regla que el núcleo.
function valueOf(c, values) {
  const v = values[c.id];
  if (c.kind === 'switch') return v === 'true' || v === 'false' ? v : String(c.default === 'true');
  if (c.kind !== 'choice') return v ?? c.default;
  const has = x => c.options.some(o => o.value === x);
  return has(v) ? v : has(c.default) ? c.default : c.options[0]?.value;
}

function sourceName(source) {
  if (!source) return 'Versión principal';
  if (source.from === 'pull') return `Pull Request ${source.number}`;
  if (source.from === 'commit') return `Commit ${source.sha.slice(0, 7)}`;
  return source.name;
}
function sourceWhere(source) {
  if (source?.from === 'remote') return 'publicada';
  if (source?.from === 'local')
    return source.dirty ? 'en tu equipo, con lo que no has confirmado' : 'en tu equipo';
  return '';
}

// Rama y commit; si se eligió un commit suelto, basta con decirlo una vez.
function versionTag({ label, sha }) {
  const short = sha.slice(0, 7);
  return label === short ? `Commit ${short}` : `${label} · ${short}`;
}

function lapse(from, to) {
  if (!to) return ''; // se cortó y no se sabe cuándo
  const s = Math.max(0, Math.round(to - from));
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  return m < 60 ? `${m} min ${s % 60} s` : `${Math.floor(m / 60)} h ${m % 60} min`;
}
const clock = () => Date.now() / 1e3;

// Un sello para reconocerla de un vistazo. El tono gira un poco según el nombre, sin salirse del tema.
function sigil(name, icon) {
  const words = name.trim().split(/\s+/),
    first = w => [...(w ?? '')][0] ?? '';
  const s = el('span', 'sigil', icon || (first(words[0]) + first(words[1])).toUpperCase());
  let turn = 0;
  for (const c of name) turn = (turn * 31 + c.codePointAt(0)) % 100;
  s.style.setProperty('--turn', turn - 50);
  s.setAttribute('aria-hidden', 'true');
  return s;
}

// La opción tal como se elige antes de ejecutar. `set` recibe siempre un texto.
function optionField(id, c, value, set) {
  const box = el('label', c.kind === 'switch' ? 'toggle' : 'field'),
    name = el('span', '', c.label);
  if (c.help) name.append(el('small', '', c.help));
  if (c.kind === 'switch') {
    const i = el('input');
    i.type = 'checkbox';
    i.setAttribute('role', 'switch');
    i.checked = value === 'true';
    i.onchange = () => set(String(i.checked));
    box.append(name, i);
    return box;
  }
  if (c.kind === 'choice') {
    const s = el('select');
    s.append(...c.options.map(o => new Option(o.label || o.value, o.value)));
    s.value = value;
    s.onchange = () => set(s.value);
    box.append(name, s);
    return box;
  }
  const i = el('input');
  i.autocomplete = 'off';
  i.spellcheck = false;
  box.append(name);
  if (c.kind === 'secret') {
    let there = false; // si hay una guardada
    const line = el('div', 'path'),
      drop = button('Quitar', () => keep(null)),
      undo = button('Dejar como estaba', () => {
        i.value = '';
        i.onchange();
        i.focus();
      }),
      waiting = () => {
        const w = unsaved.get(id)?.get(c.id);
        return w?.late ? null : w;
      },
      show = has => {
        const w = waiting();
        there = has;
        i.placeholder = w
          ? w.value === null
            ? 'No se pudo quitar. Lo intento al ejecutar'
            : 'No se guardó. Lo intento al ejecutar'
          : has
            ? 'Guardado en tu sistema'
            : 'Sin guardar';
        // Con una pendiente, primero se decide qué pasa con ella: los dos no caben.
        drop.hidden = !has || !!w;
        undo.hidden = !w;
      };
    const look = () => invoke('routine_secrets', { id }).then(l => show(l.includes(c.id)));
    looks.set(`${id}/${c.id}`, look);
    let wish = 0,
      regret = false;
    const keep = async value => {
      const mine = ++wish;
      let late = false;
      regret = false;
      try {
        // En fila: si ejecutas nada más escribirla, primero se guarda.
        await inLine(id, async () => {
          if (mine !== wish) return;
          await storeSecret(id, c.id, value, () => mine === wish);
          late = regret && mine !== wish;
          // Lo que ya estaba en la fila contaba con la anterior.
          if (late) apart(id, c.id, { value, late });
        });
        // Pudiste escribir otra mientras tanto.
        if (value === null || i.value === value) i.value = '';
        if (mine === wish) {
          show(value !== null);
          calm();
        } else await look();
        if (late) complain(LATE);
      } catch (e) {
        show(there);
        complain(e);
      }
      // Quizá se repintó mientras se guardaba, y el campo que se ve es otro.
      const seen = looks.get(`${id}/${c.id}`);
      if (seen !== look) seen();
    };
    i.type = 'password';
    show(false);
    look();
    // Vaciar el campo es arrepentirse: vuelve a valer lo que hay guardado.
    i.onchange = () => {
      if (i.value) return keep(i.value);
      wish++;
      regret = true;
      unsaved.get(id)?.delete(c.id);
      calm();
      return look();
    };
    drop.setAttribute('aria-label', `Quitar el secreto guardado: ${c.label}`);
    line.append(i, undo, drop);
    box.append(line);
    return box;
  }
  i.value = value;
  i.onchange = () => set(i.value);
  const line = el('div', 'path');
  line.append(i);
  if (c.kind !== 'text')
    line.append(
      button('Elegir', async () => {
        const p = await invoke(c.kind === 'folder' ? 'space_pick' : 'pick');
        if (p) set((i.value = p));
      }),
    );
  box.append(line);
  return box;
}

// Cambia lo que se recuerda. Lo elegido vale desde ya, sin esperar a que se guarde: es con lo que se ejecuta y de lo
// que parte el siguiente cambio.
async function recall(id, change) {
  touched.set(id, ++touches);
  if (change.setup) saved(id).memory.last = change.setup;
  try {
    const memory = await inLine(id, () => invoke('routine_remember', { id, change })),
      s = saved(id);
    // Pudo cambiar algo más mientras tanto.
    if (s) s.memory = { ...memory, last: s.memory.last };
    return memory;
  } catch (e) {
    problem(e);
  }
}
const keepValue = (id, control, value) => {
  const { last } = saved(id).memory;
  return recall(id, { setup: { ...last, values: { ...last.values, [control]: value } } });
};
const keepSource = (id, source) => recall(id, { setup: { ...saved(id).memory.last, source } });

function starButton(id, on, after) {
  const s = button(on ? '★' : '☆', async () => {
    await recall(id, { favorite: !saved(id).memory.favorite });
    await after();
    [...document.querySelectorAll('.star')].find(x => x.dataset.id === id && x.offsetParent)?.focus();
  });
  s.className = 'star';
  s.dataset.id = id;
  s.setAttribute('aria-pressed', String(on));
  s.setAttribute('aria-label', 'Favorita: también en el inicio');
  s.title = 'También en el inicio';
  return s;
}

// --- El pulso: lo que está en marcha ---

async function start(id, setup) {
  if (clock() - (launched.get(id)?.at ?? 0) < 1.5) return;
  if (saved(id)?.routine && hasGap(saved(id).routine)) return void adaptRoutine(id);
  launched.set(id, { at: Infinity }); // hasta que salga: guardar antes una contraseña puede tardar
  const pressed = touches;
  let run;
  try {
    // Detrás de lo que se esté guardando, que si no llegaría después y taparía lo que se ejecutó.
    run = await inLine(id, async () => {
      const ours = saved(id)?.routine?.controls ?? [];
      for (const [control, { value, at, why, late }] of [...(unsaved.get(id) ?? [])]) {
        // Dejaste esta como estaba mientras se guardaba otra.
        if (!unsaved.get(id)?.has(control)) continue;
        // La quitaste al editarla.
        if (!ours.some(c => c.id === control && c.kind === 'secret')) {
          unsaved.get(id).delete(control);
          continue;
        }
        if (late) {
          if (at > pressed) throw `No la ejecuté. ${LATE}`;
          unsaved.get(id).delete(control);
          continue;
        }
        const no = e =>
          `No la ejecuté, porque una contraseña no se pudo ${value === null ? 'quitar' : 'guardar'}. ${e} Vuelve a ejecutarla para intentarlo otra vez, o pulsa «Dejar como estaba» para usar lo que ya tenías.`;
        // Falló después de pulsar: esta ejecución contaba con ella.
        if (at > pressed) throw no(why);
        const entry = unsaved.get(id).get(control);
        const pending = () => unsaved.get(id)?.get(control) === entry;
        const still = await storeSecret(id, control, value, pending).catch(e => {
          throw no(e);
        });
        // Pulsaste «Dejar como estaba» mientras se guardaba.
        if (still === false) apart(id, control, { value, late: true });
        looks.get(`${id}/${control}`)?.();
        if (still === false) throw `No la ejecuté. ${LATE}`;
      }
      return invoke('routine_start', { id, setup });
    });
    launched.set(id, { at: clock(), run });
    sent.set(run, id);
    calm();
    await beat();
    return run;
  } catch (e) {
    if (!run) launched.delete(id); // no llegó a empezar, así que puedes repetirlo enseguida
    complain(e);
  }
}
const halt = run => invoke('routine_stop', { run }).then(beat);
function restart(v) {
  // Ya acabó y quieres repetirla: eso no es un doble clic.
  if (launched.get(v.routine)?.run === v.id) launched.delete(v.routine);
  if (isOver(v)) return start(v.routine, v.setup).then(run => run && openRoutine(v.routine, run));
  again.set(v.id, v.setup);
  return halt(v.id);
}

let round = 0;
async function beat() {
  clearTimeout(beating);
  const mine = ++round,
    now = await invoke('routine_runs');
  if (mine !== round) return;
  const gone = [...runs, ...[...sent].map(([id, routine]) => ({ id, routine }))].filter(
      (r, i, all) => !now.some(n => n.id === r.id) && all.findIndex(x => x.id === r.id) === i,
    ),
    asking = now.filter(n => n.state === 'asking' && runs.find(r => r.id === n.id)?.state !== 'asking');
  const settled = now.some(n => n.state === 'ready' && runs.some(r => r.id === n.id && r.state !== 'ready'));
  // Una que acaba está siempre en un sitio o en el otro: aquí hasta que se lea su resultado.
  if (gone.length) {
    await readShelf();
    if (mine !== round) return;
  }
  runs = now;
  for (const id of [...sent.keys()]) if ([...now, ...gone].some(r => r.id === id)) sent.delete(id);
  for (const g of gone) {
    const end = shelf.history.find(h => h.id === g.id);
    if (again.has(g.id)) {
      const setup = again.get(g.id);
      again.delete(g.id);
      launched.delete(g.routine);
      start(g.routine, setup).then(
        // Solo si la sigues mirando: si te fuiste a otra pantalla, no te trae de vuelta.
        run => run && shown.run === g.id && !$('rutina').hidden && openRoutine(g.routine, run),
      );
    } else if (end && end.state !== 'stopped') {
      invoke('routine_attention');
      if (end.state === 'failed' && ($('rutina').hidden || shown.run !== end.id)) unseen.add(end.id);
      if (end.state === 'done') bounce();
      else if ($('rutinas').hidden && $('rutina').hidden)
        card(end.name, `${SAID[end.state]}. ${end.problem ?? ''}`);
    }
  }
  if (asking.length || settled) invoke('routine_attention');
  if (settled) bounce();
  beacon(gone.some(g => !again.has(g.id)));
  if (!$('rutinas').hidden) paintLive(gone.length > 0);
  if (!$('rutina').hidden) paintRun(gone.length > 0);
  const watching = !$('rutinas').hidden || !$('rutina').hidden;
  clearTimeout(beating);
  if (runs.length) beating = setTimeout(beat, document.hidden ? 3000 : watching ? 400 : 1500);
}

// El punto del menú: late mientras algo se prepara y se queda fijo si hay algo en marcha o que mirar.
function beacon(ended) {
  const b = $('go-rutinas'),
    here = !$('rutinas').hidden || !$('rutina').hidden,
    busy = runs.some(r => r.state !== 'ready');
  if (runs.length) b.dataset.state = busy ? 'busy' : 'on';
  else if (ended && !here) b.dataset.state = 'done';
  else if (b.dataset.state !== 'done' || here) delete b.dataset.state;
}

// Por qué paso va la bolita.
function whereIs(v) {
  const main = v.steps.filter(s => !s.last),
    end = main.length - 1;
  if (['done', 'unfinished', 'ready'].includes(v.state)) return end;
  const at = main.findIndex(s => s.state === 'running' || s.state === 'failed');
  return at >= 0
    ? at
    : Math.max(
        0,
        main.findLastIndex(s => s.state !== 'pending'),
      );
}

function whatNow(v) {
  // En una línea cabe el motivo o la explicación entera, y lo que ayuda es el motivo.
  const left = isOver(v) && leftover(v),
    why = v.state === 'failed' && (v.problem?.split('Lo último que dijo: ').pop() ?? SAID.failed);
  if (left || why) return [left, why].filter(Boolean).join(' · ');
  const s = v.steps.find(s => s.state === 'running');
  return s && v.state !== 'asking' && v.state !== 'stopping' ? s.label : SAID[v.state];
}

// Lo que falta por hacer con una que ya acabó, acabara como acabara.
const leftover = v => (v.can_clean ? 'Quedó algo por recoger' : '');

const rows = new Map(); // ejecución → su fila, que se actualiza sin rehacerla
function liveRow(v) {
  const row = el('div', 'live'),
    open = button('', () => openRoutine(v.routine, v.id), 'open'),
    name = el('b', '', v.name),
    which = el('span'),
    beads = el('ol', 'beads'),
    ball = el('i'),
    now = el('span', 'now'),
    acts = el('div', 'acts');
  const words = el('div');
  words.append(name, which);
  open.append(sigil(v.name, v.icon), words);
  beads.setAttribute('aria-hidden', 'true');
  beads.append(...v.steps.filter(s => !s.last).map(() => el('li')), ball);
  now.setAttribute('role', 'status');
  const middle = el('div', 'middle');
  middle.append(beads, now);
  row.append(open, middle, acts);
  let had = '';
  row.set = v => {
    row.dataset.state = v.state;
    which.textContent = v.version ? versionTag(v.version) : '';
    v.steps.filter(s => !s.last).forEach((s, i) => (beads.children[i].dataset.mark = s.state));
    const n = beads.children.length - 1;
    ball.style.left = `${n > 1 ? (whereIs(v) / (n - 1)) * 100 : 50}%`;
    const text = whatNow(v);
    if (now.textContent !== text) now.textContent = text;
    // Los botones se rehacen solo si cambian, para no quitarles el foco.
    const key = `${v.state}${v.links.length}${v.can_clean}`;
    if (key === had) return;
    had = key;
    if (isOver(v)) {
      // Falló, o se cortó y dejó algo sin recoger: se queda aquí hasta que lo mires.
      const drop = async () => {
        if (v.can_clean && !(await discard(v))) return;
        unseen.delete(v.id);
        paintLive(true); // también su tarjeta, que cuenta cómo quedó
      };
      acts.replaceChildren(button('Ver qué pasó', open.onclick, 'solid'), button('Descartar', drop));
      return;
    }
    acts.replaceChildren(...(v.state === 'asking' ? [button('Revisar', open.onclick, 'solid')] : openers(v)));
    if (v.state !== 'stopping') acts.append(button('Detener', () => halt(v.id)));
  };
  return row;
}
// Dar por perdido lo que dejó una ejecución. Dice si se hizo.
async function discard(v) {
  const sure = await ask(
    '¿Descartar lo que quedó?',
    [
      el(
        'p',
        '',
        'Maestro borra la carpeta desechable de esta ejecución y la olvida, sin dar sus pasos finales.',
      ),
      el(
        'p',
        'muted',
        'Lo que dejara en otro sitio, como un contenedor, sigue ahí y tendrías que quitarlo tú.',
      ),
    ],
    'Descartar',
  );
  if (!sure) return false;
  try {
    await invoke('routine_discard', { run: v.id });
  } catch (e) {
    problem(e);
  }
  // Pudo olvidarla y no poder borrar su carpeta.
  await readShelf();
  return !shelf.history.some(h => h.id === v.id);
}
const openers = v =>
  v.state === 'ready' || v.state === 'running'
    ? v.links
        .map((l, i) =>
          button(l.label, () => invoke('routine_open', { run: v.id, link: i }).catch(problem), 'solid'),
        )
        .slice(-2)
    : [];

function paintLive(again) {
  const all = [...runs, ...shelf.history.filter(h => unseen.has(h.id) || h.can_clean)];
  for (const id of [...rows.keys()])
    if (!all.some(r => r.id === id)) {
      rows.get(id).remove();
      rows.delete(id);
    }
  for (const v of all) {
    if (!rows.has(v.id)) {
      rows.set(v.id, liveRow(v));
      again = true;
    }
    const row = rows.get(v.id);
    if (!row.isConnected) $('ru-live').append(row);
    row.set(v);
  }
  $('ru-live').hidden = !all.length;
  if (again) paintCards();
}

// --- La lista ---

function lastWords(s) {
  const now = runs.filter(r => r.routine === s.id).length;
  if (now) return now > 1 ? `${now} en marcha` : 'En marcha';
  const v = shelf.history.find(h => h.routine === s.id);
  if (!v) return 'Sin estrenar';
  const how = {
    done: 'Terminó bien',
    unfinished: 'Sin recoger',
    failed: 'Falló',
    stopped: 'Usada',
    interrupted: 'Se interrumpió',
  };
  const left = v.can_clean && v.state !== 'unfinished' ? ', sin recoger' : '';
  return `${how[v.state]}${left} · ${when(v.started)}`;
}

function routineCard(s) {
  const c = el('article', 'routine'),
    r = s.routine;
  if (!r) {
    const foot = el('div', 'foot'),
      acts = el('div', 'acts');
    if (s.draft) acts.append(button('Editar', () => editRoutine(structuredClone(s.draft), s.error), 'solid'));
    acts.append(button('Eliminar', () => removeRoutine(s.id, s.name)));
    foot.append(acts);
    c.append(el('h3', '', s.name), el('p', '', s.error), foot);
    return c;
  }
  const top = el('div', 'top'),
    name = button(r.name, () => openRoutine(s.id), 'name');
  top.append(sigil(r.name, r.icon), name, starButton(s.id, s.memory.favorite, VIEWS.rutinas));
  c.append(top);
  if (r.about) c.append(el('p', 'about', r.about));
  if (r.repo) {
    const b = button('', async () => {
      const source = await chooseVersion(s.id);
      if (!source) return;
      keepSource(s.id, source);
      keeping($('ru-list'), paintCards);
    });
    b.className = 'version';
    b.title = 'Elegir otra versión';
    b.append(
      el('b', '', sourceName(s.memory.last.source)),
      el('span', '', sourceWhere(s.memory.last.source)),
    );
    c.append(b);
  }
  // Aquí caben los interruptores; lo demás se elige dentro.
  const quick = r.controls.filter(o => o.kind === 'switch').slice(0, 3);
  for (const o of quick)
    c.append(optionField(s.id, o, valueOf(o, s.memory.last.values), v => keepValue(s.id, o.id, v)));
  const foot = el('div', 'foot'),
    // Ejecutar otra versión a la vez se hace por dentro, donde se ve qué se está eligiendo.
    go = runs.some(v => v.routine === s.id)
      ? button('Ver', () => openRoutine(s.id))
      : button('Ejecutar', () => start(s.id, saved(s.id).memory.last), 'solid');
  go.setAttribute('aria-label', `${go.textContent} ${r.name}`);
  foot.append(el('span', '', lastWords(s)), go);
  c.append(foot);
  return c;
}

function paintCards() {
  $('ru-q').hidden = shelf.list.length < 7;
  if ($('ru-q').hidden) $('ru-q').value = ''; // un filtro que no se ve escondería rutinas
  const q = plain($('ru-q').value.trim()),
    text = s => plain(`${s.name} ${s.routine?.about ?? ''}`);
  const list = shelf.list.filter(s => text(s).includes(q));
  const none = `No encuentro ninguna rutina con «${$('ru-q').value.trim()}».`;
  $('ru-list').replaceChildren(
    ...(list.length || !shelf.list.length ? list.map(routineCard) : [el('p', 'muted', none)]),
  );
  $('ru-empty').hidden = shelf.list.length > 0;
  if (!shelf.list.length && !$('ru-empty').firstChild) $('ru-empty').append(...starters());
}

VIEWS.rutinas = async () => {
  if (draft && !changed()) draft = null;
  if (reviewing?.id && !Object.values(reviewing.answers).some(Boolean)) reviewing = null;
  view('rutinas');
  $('ru-draft').hidden = !draft && !reviewing;
  if (draft || reviewing) {
    const name = (draft ?? reviewing.arrival.routine).name.trim();
    $('ru-draft').replaceChildren(
      el('span', '', `Dejaste a medias ${name ? `«${name}»` : 'una rutina nueva'}.`),
      button('Seguir', () => view(draft ? 'ru-editor' : 'ru-review')),
    );
  }
  const mine = opening;
  try {
    await readShelf();
  } catch (e) {
    return problem(e);
  }
  if (mine !== opening) return;
  shown = { id: null, run: null };
  paintLive(true);
  beat();
};
$('go-rutinas').onclick = VIEWS.rutinas;
$('ru-q').oninput = paintCards;
$('ru-new').onclick = () => newRoutine();
$('ru-import').onclick = () => importDialog();
$('ru-copies').onclick = () => showCopies();

async function removeRoutine(id, name) {
  const mine = opening;
  const sure = await ask(
    `¿Eliminar «${name}»?`,
    [
      el(
        'p',
        '',
        'La rutina va a la Papelera. Lo que Maestro guardaba de ella se borra del todo: configuraciones, secretos, historial y copias de trabajo.',
      ),
      el('p', 'muted', 'Tus proyectos y tus archivos no se tocan.'),
    ],
    'Eliminar',
  );
  if (!sure) return;
  try {
    await queues.get(id); // después de lo que se estuviera guardando, y sin que las demás esperen por ella
    await invoke('routine_delete', { id });
    unsaved.delete(id);
    // Lo que tuvieras a medias de ella ya solo se puede guardar como una nueva.
    if (draft?.id === id) {
      if (changed()) draft.id = '';
      else draft = null;
      had = new Map();
    }
    if (reviewing?.id === id) reviewing = null;
    // Ni reemplazarla: lo que estabas revisando se guarda como otra más.
    if (arriving?.replace === id) {
      arriving.replace = null;
      if (draft) tellForm('Todavía no está guardada.');
    }
    if (reviewing?.arrival.twins.some(t => t.id === id)) {
      const { arrival } = reviewing;
      arrival.twins = arrival.twins.filter(t => t.id !== id);
      if (reviewing.replace === id) reviewing.replace = null;
      $('rv-body').replaceChildren(...reviewParts(reviewing));
    }
  } catch (e) {
    return problem(e);
  }
  // Si mientras tanto te fuiste a otra pantalla, ahí te quedas.
  const gone = shown.id === id && !$('rutina').hidden;
  if (mine === opening || gone || !$('rutinas').hidden) VIEWS.rutinas();
  else await readShelf().catch(() => {});
}

// Las favoritas también están en Inicio. Pulsarlas ejecuta con lo último que elegiste.
function routineTile(r) {
  const b = button('', () => VIEWS.rutina(r.id), 'app');
  b.title = `Ejecutar ${r.name}`;
  b.append(sigil(r.name, r.icon), el('span', '', r.name));
  return b;
}

// Desde la bandeja, el inicio o la terminal: se ejecuta y se ve cómo va.
VIEWS.rutina = async id => {
  await readShelf();
  await beat();
  const s = saved(id);
  if (!s?.routine) return problem(s?.error ?? 'Esa rutina ya no existe.');
  // Si ya está en marcha se enseña, como al pulsar «Ver»: otra igual no la pidió nadie. Dentro se puede ejecutar otra.
  // Una que se está deteniendo no cuenta, salvo que vaya a empezar otra vez o que ocupe la carpeta.
  const on = runs.find(
    r => r.routine === id && (r.state !== 'stopping' || again.has(r.id) || !s.routine.repo),
  );
  // Primero la pantalla: cambiar de una a otra borraría el aviso si no se puede ejecutar.
  openRoutine(id, on?.id);
  const run = on ? null : await start(id, s.memory.last);
  if (run) openRoutine(id, run);
};

// Cerrar la ventana detiene lo que está en marcha y pierde lo que no has guardado, así que antes se pregunta.
function askToClose(names, lost) {
  const about = lost ? [willLose()] : [];
  if (names || !lost)
    about.push(
      el(
        'p',
        '',
        names ? `Al cerrar Maestro se detiene: ${names}.` : 'Maestro se cerrará cuando termine de recogerlo.',
      ),
      el(
        'p',
        'muted',
        'Se cierran sus programas y se recoge lo que dejaron. Tus otros programas siguen igual.',
      ),
    );
  if (!lost)
    return names
      ? ask('Hay rutinas en marcha', about, 'Detener y cerrar')
      : ask('Todavía estoy recogiendo', about, 'Cerrar');
  return names
    ? askToLeave('Hay cambios sin guardar y rutinas en marcha', about, 'Detener y cerrar sin guardar')
    : askToLeave('¿Cerrar sin guardar?', about, 'Cerrar sin guardar');
}
let closing = false;
invoke('routine_draft', { dirty: false }).catch(() => {}); // si se recargó la página, el borrador ya no está
listen('closing', async ({ payload }) => {
  if ($('win').classList.contains('busy')) return; // ya se está cerrando: insistir cierra sin esperar
  invoke('routines_quit', { yes: false }); // «te he oído»: hasta que contestes, otra pulsación no cierra
  if (closing) return;
  closing = true;
  // Sin esperar mucho: si algo se atasca, se pregunta con lo último que se vio.
  await Promise.race([beat().catch(() => {}), new Promise(done => setTimeout(done, 1500))]);
  const names = [...new Set(runs.map(r => r.name))].join(', '),
    lost = draft && changed();
  // Si el único motivo era el borrador y ya no lo hay, no queda nada que preguntar.
  const yes = (payload?.draft && !names && !lost) || (await askToClose(names, lost));
  if (yes) {
    $('win').classList.add('busy');
    again.clear(); // las que ibas a reiniciar ya no vuelven a empezar
    if (lost) leaving = new Promise(() => {}); // ni se guarda lo que esperaba su turno: dijiste que no
  }
  closing = false;
  if (yes) invoke('routines_quit', { yes });
});
