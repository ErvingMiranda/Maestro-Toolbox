'use strict';
// Una rutina por dentro: qué versión, con qué opciones, y el hilo de pasos por el que avanza la bolita.

let shown = { id: null, run: null }; // qué rutina se ve y, si toca, qué ejecución
const versions = new Map(); // rutina → lo último que se supo de sus ramas

async function openRoutine(id, run) {
  const came = $('rutina').hidden;
  if (came) $('ru-head').replaceChildren(); // el título de la anterior no se anuncia
  view('rutina');
  const mine = opening;
  if (!saved(id) || run) await readShelf();
  if (mine !== opening) return;
  if (!saved(id)?.routine) return VIEWS.rutinas();
  shown = { id, run: run ?? runs.find(r => r.routine === id)?.id ?? null };
  unseen.delete(shown.run);
  $('ru-stage').replaceChildren();
  ahead = null;
  paintSetup();
  if (came) $('ru-name').focus({ preventScroll: true });
  paintRun(true);
  $('ru-side').scrollTop = 0;
  beacon(false);
  const { repo } = saved(id).routine;
  if (!repo || hasGap(repo)) return;
  try {
    const v = await invoke('routine_versions', { id, fresh: false });
    versions.set(id, v);
  } catch (e) {
    versions.set(id, { error: String(e), branches: [] });
  }
  // Solo la versión: rehacerlo todo borraría lo que estuvieras escribiendo en una opción.
  const which = mine === opening && $('ru-side').querySelector('.which');
  if (which) keeping($('ru-side'), () => which.replaceWith(versionBox(saved(id))));
}

// --- Lo que se elige ---

// El interruptor de los archivos sin confirmar llega después que lo demás: si tenía el foco, se le devuelve entonces.
const onChanges = () => !!document.activeElement?.closest('.which .toggle');
function versionBox(s) {
  const held = onChanges(),
    box = el('section', 'which'),
    info = versions.get(s.id),
    source = s.memory.last.source,
    pick = button('', async () => {
      const chosen = await chooseVersion(s.id);
      if (chosen) useSource(chosen);
    });
  const useSource = chosen => {
    keepSource(s.id, chosen);
    paintSetup();
    paintRun(true);
  };
  pick.className = 'version big';
  const branch = info?.branches.find(b => b.name === (source ? source.name : info.main)),
    tip = source?.from === 'local' ? branch?.local : (branch?.remote ?? branch?.local);
  pick.append(
    el('small', '', source ? sourceWhere(source) || 'versión elegida' : 'la de siempre'),
    el('b', '', source ? sourceName(source) : (info?.main ?? 'Versión principal')),
  );
  if (tip) pick.append(el('span', '', `${tip.subject} · ${tip.author}, ${when(tip.when)}`));
  pick.append(el('span', 'go', 'Elegir otra versión'));
  box.append(pick);
  if (info?.error) box.append(el('p', 'notice', info.error));

  // Las de todos los días, a un toque.
  const near = [info?.main, 'develop', 'main', ...s.memory.stars, info?.branches.find(b => b.current)?.name];
  const names = [...new Set(near)].filter(n => info?.branches.some(b => b.name === n)).slice(0, 6);
  if (names.length > 1) {
    const chips = el('div', 'chips');
    for (const name of names) {
      const has = info.branches.find(b => b.name === name).remote,
        c = button(name, () =>
          useSource(has ? { from: 'remote', name } : { from: 'local', name, dirty: false }),
        );
      c.setAttribute('aria-pressed', String((source ? source.name : info.main) === name));
      chips.append(c);
    }
    box.append(chips);
  }
  // También si se eligió la publicada y aquí está igual: lo único distinto es lo que no has confirmado. Y si no hay
  // ninguna publicada, la de siempre es la de tu equipo.
  const equal = branch?.worktree && (branch.remote ? branch.local?.sha === branch.remote.sha : !source),
    mine = source?.from === 'local' || (equal && (!source || source.from === 'remote'));
  if (mine && (source?.name ?? info?.main)) {
    const name = source?.name ?? info.main,
      dirty = source?.dirty ?? false;
    invoke('routine_changes', { id: s.id, branch: name })
      .then(n => {
        if (!n && !dirty) return;
        const label = n === 1 ? 'Incluir 1 archivo sin confirmar' : `Incluir ${n} archivos sin confirmar`,
          help = 'Se copian tal como están ahora. Tu carpeta no cambia.',
          set = v => useSource({ from: 'local', name, dirty: v === 'true' });
        const toggle = optionField(s.id, { id: '', label, help, kind: 'switch' }, String(dirty), set);
        box.append(toggle);
        // Si mientras tanto te fuiste a otro campo, se queda donde estés.
        if (held && document.activeElement === document.body) toggle.lastChild.focus({ preventScroll: true });
      })
      .catch(() => {});
  }
  return box;
}

function presetBox(s) {
  const box = el('section'),
    chips = el('div', 'chips'),
    same = p => JSON.stringify(sorted(p.setup)) === JSON.stringify(sorted(s.memory.last));
  const sorted = x => [x.source, s.routine.controls.map(c => valueOf(c, x.values))];
  for (const p of s.memory.presets) {
    const use = button(p.name, () => {
      recall(s.id, { setup: p.setup });
      paintSetup();
      paintRun(true);
    });
    use.setAttribute('aria-pressed', String(same(p)));
    const drop = button('×', async () => {
      const what = el('p', '', 'Se olvida esta combinación. Lo que tienes elegido ahora no cambia.');
      if (!(await ask(`¿Olvidar «${p.name}»?`, [what], 'Olvidar'))) return;
      await recall(s.id, { drop: p.name });
      paintSetup();
    });
    drop.setAttribute('aria-label', `Olvidar la configuración ${p.name}`);
    const pair = el('span', 'pair');
    pair.append(use, drop);
    chips.append(pair);
  }
  const keep = button('Guardar lo elegido', async () => {
    const i = el('input'),
      l = el('label', 'field');
    i.maxLength = 40;
    i.required = true;
    l.append(el('span', '', 'Nombre'), i);
    const asked = ask(
      'Guardar esta configuración',
      [l, el('p', 'muted', 'Recuerda la versión y las opciones.')],
      'Guardar',
    );
    i.focus();
    const sure = await asked,
      name = i.value.trim();
    if (!sure || !name) return;
    if (saved(s.id).memory.presets.some(p => p.name === name)) {
      const what = el(
        'p',
        '',
        'Ya tienes una configuración con ese nombre. Se cambia por lo que tienes elegido ahora.',
      );
      if (!(await ask(`¿Reemplazar «${name}»?`, [what], 'Reemplazar'))) return;
    }
    await recall(s.id, { keep: { name, setup: saved(s.id).memory.last } });
    paintSetup();
  });
  keep.className = 'quiet';
  chips.append(keep);
  box.append(el('h3', '', 'Configuraciones guardadas'), chips);
  return box;
}

function paintSetup() {
  const s = saved(shown.id),
    r = s?.routine;
  if (!r) return;
  $('ru-head').replaceChildren(
    button('‹ Rutinas', VIEWS.rutinas),
    sigil(r.name, r.icon),
    Object.assign(el('h2', '', r.name), { id: 'ru-name', tabIndex: -1 }),
    starButton(s.id, s.memory.favorite, () => paintSetup()),
  );
  $('ru-tools').replaceChildren(
    button('Editar', () => editRoutine(structuredClone(r))),
    button('Compartir', () => shareRoutine(s)),
    button('Duplicar', () => editRoutine({ ...structuredClone(r), id: '', name: `${r.name} (copia)` })),
    button('Eliminar', () => removeRoutine(s.id, r.name)),
  );
  const parts = [];
  if (hasGap(r))
    parts.push(
      el('p', 'notice', 'Llegó de otro equipo y le falta algo del tuyo. Adáptala antes de ejecutarla.'),
    );
  if (r.repo && !hasGap(r.repo)) parts.push(versionBox(s));
  if (r.controls.length) {
    const box = el('section', 'options');
    for (const c of r.controls)
      box.append(
        optionField(s.id, c, valueOf(c, s.memory.last.values), v => {
          keepValue(s.id, c.id, v);
          ahead?.paint();
        }),
      );
    parts.push(box);
  }
  if (r.repo || r.controls.length) parts.push(presetBox(s));
  keeping($('ru-side'), () => $('ru-side').replaceChildren(...parts));
  $('ru-both').classList.toggle('plain', !parts.length);
  paintGo();
}

function paintGo() {
  const s = saved(shown.id),
    on = runs.filter(r => r.routine === s.id).length,
    one = !s.routine.repo && on > 0;
  $('ru-go').textContent = hasGap(s.routine) ? 'Adaptar' : on && !one ? 'Ejecutar otra a la vez' : 'Ejecutar';
  $('ru-go').disabled = one;
}
$('ru-go').onclick = async () => {
  const { id } = shown;
  if (hasGap(saved(id).routine)) return adaptRoutine(id);
  const run = await start(id, saved(id).memory.last);
  if (run) openRoutine(id, run);
};

// --- El hilo ---

const KINDS = { serve: 'Se queda funcionando', copy: 'Copia', open: 'Abre' };
const MARKS = {
  plan: 'se hará',
  off: 'no se hará',
  pending: 'por hacer',
  running: 'en curso',
  ready: 'funcionando',
  done: 'hecho',
  skipped: 'no hizo falta',
  failed: 'falló',
  stopped: 'detenido',
};

// Cada paso es un nudo del hilo. Al pulsarlo se ve su registro o, si aún no se ejecutó, qué hará.
function thread(steps, inside) {
  const list = el('ol', 'thread'),
    ball = el('i', 'ball-on'),
    done = el('i', 'spun');
  ball.append(el('i'));
  const items = steps.map((s, i) => {
    const li = el('li'),
      b = button('', () => expand(i, !li.classList.contains('open')), 'step'),
      name = el('b', '', s.label),
      time = el('time'),
      note = el('span');
    b.setAttribute('aria-expanded', 'false');
    b.append(name, time, note);
    li.append(b);
    return { li, b, name, time, note };
  });
  const expand = (i, on) => {
    const { li, b } = items[i];
    li.classList.toggle('open', on);
    b.setAttribute('aria-expanded', String(on));
    li.querySelector('.inside')?.remove();
    if (on) li.append(inside(i));
    place();
  };
  let at = null;
  const place = () => {
    if (at === null) return;
    const y = items[at].li.offsetTop;
    ball.style.transform = `translateY(${y}px)`;
    done.style.height = `${y}px`;
  };
  list.append(done, ...items.map(x => x.li), ball);
  new ResizeObserver(place).observe(list);
  return Object.assign(list, {
    expand,
    set(i, mark, note, time) {
      const x = items[i];
      x.li.dataset.mark = mark;
      if (x.note.textContent !== note) x.note.textContent = note;
      x.time.textContent = time;
      // Mientras corre, el tiempo cambia a cada segundo y el lector no pararía de repetirlo.
      const spent = mark !== 'running' && mark !== 'ready' && time,
        said = [`${x.name.textContent}: ${MARKS[mark]}`, note, spent].filter(Boolean).join(', ');
      if (said !== x.said) x.b.setAttribute('aria-label', (x.said = said));
    },
    move(i) {
      if (i === at) return;
      const jumps = at !== null;
      at = i;
      place();
      if (!jumps) return;
      ball.classList.remove('hop');
      void ball.offsetWidth;
      ball.classList.add('hop');
    },
  });
}

// Antes de ejecutar: qué hará con lo elegido ahora mismo. Al cambiar una opción se pone al día sin rehacerse: el clic
// con el que sales de un campo puede ser en uno de sus pasos, y se perdería.
let ahead = null;
function preview(s) {
  const r = s.routine,
    all = [...r.steps, ...r.finally];
  const on = step =>
    step.when.every(w => {
      const c = r.controls.find(c => c.id === w.control);
      return c && valueOf(c, saved(s.id).memory.last.values) === w.is;
    });
  const what = step =>
    step.kind === 'copy'
      ? `${step.from}\n→ ${step.to}`
      : step.kind === 'open'
        ? step.target
        : [step.cmd.join(' '), step.script].filter(Boolean).join('\n\n');
  const t = thread(all, i => el('pre', 'inside', what(all[i])));
  t.paint = () =>
    all.forEach((step, i) => {
      const last = i >= r.steps.length;
      t.set(
        i,
        on(step) ? 'plan' : 'off',
        on(step)
          ? last
            ? 'Siempre, al terminar'
            : (KINDS[step.kind] ?? '')
          : 'No hará falta con estas opciones',
        '',
      );
    });
  t.paint();
  t.move(0); // espera en la salida
  return (ahead = t);
}

// Al corregir cómo se recoge una ejecución cambian sus últimos pasos, y el hilo pintado ya no vale.
const shape = v => [v.id, ...v.steps.map(s => s.label)].join('\n');
let stageNow = null; // lo que está pintado: { shape, box, set }
function runStage(v) {
  const box = el('div'),
    head = el('div', 'state'),
    title = el('h3'),
    time = el('time'),
    which = el('div', 'was'),
    more = el('div'),
    acts = el('div', 'acts');
  title.setAttribute('role', 'status');
  head.append(title, time, acts);
  const logs = new Map();
  const t = thread(v.steps, i => {
    const pre = el('pre', 'inside log');
    pre.tabIndex = 0;
    logs.set(i, pre);
    readLog(i, true);
    return pre;
  });
  const readLog = async (i, first) => {
    const pre = logs.get(i),
      text = await invoke('routine_log', { run: v.id, step: i }),
      low = first || pre.scrollHeight - pre.scrollTop - pre.clientHeight < 40;
    pre.textContent = text || 'Este paso no escribió nada.';
    if (low) pre.scrollTop = pre.scrollHeight;
  };
  box.append(head, which, more, t);
  let had = '';
  const marks = [];
  const set = v => {
    box.dataset.state = v.state;
    const now = isOver(v) ? v.ended : clock();
    if (title.textContent !== SAID[v.state]) title.textContent = SAID[v.state];
    time.textContent = lapse(v.started, now);
    v.steps.forEach((s, i) => {
      const spent = s.started ? lapse(s.started, s.ended ?? now) : '';
      t.set(i, s.state, s.detail || (s.last && s.state === 'pending' ? 'Siempre, al terminar' : ''), spent);
      // Una vez más al cambiar de estado: lo último que dijo suele ser lo que importa.
      const going = s.state === 'running' || s.state === 'ready' || s.state !== marks[i];
      if (logs.get(i)?.isConnected && going) readLog(i);
      marks[i] = s.state;
    });
    t.move(whereIs(v));
    const key = JSON.stringify([v.state, v.version, v.notes, v.problem, v.question, v.links, v.can_clean]);
    if (key === had) return;
    had = key;
    which.replaceChildren(...versionLine(v));
    more.replaceChildren(...details(v));
    acts.replaceChildren(...actions(v));
    const bad = v.steps.findIndex(s => s.state === 'failed');
    if (bad > 0 && !logs.has(bad)) t.expand(bad, true);
  };
  set(v);
  return { shape: shape(v), box, set };
}

function versionLine(v) {
  const out = [];
  if (v.version) {
    const { label, kind, sha, subject, author, url, changes } = v.version,
      line = el('p', 'exact'),
      where = { Remota: 'publicada', Local: 'en tu equipo' };
    line.append(el('b', '', label));
    if (label !== sha.slice(0, 7)) line.append(el('code', '', sha.slice(0, 7)));
    line.append(el('span', '', where[kind] ?? kind));
    if (changes) line.append(el('span', '', `con ${changes} sin confirmar`));
    if (url) line.append(link('Ver en GitHub', url));
    out.push(line, el('p', 'muted', `${subject} · ${author}, ${when(v.version.when)}`));
  }
  if (v.chosen.length) out.push(el('p', 'muted', v.chosen.map(([k, x]) => `${k}: ${x}`).join(' · ')));
  return out;
}

function details(v) {
  const out = [];
  if (v.question) {
    const box = el('div', 'notice question');
    box.append(el('b', '', 'Este código viene de fuera del proyecto'), el('p', '', v.question));
    if (v.version?.touched.length)
      box.append(
        el('p', '', 'De los archivos que deciden qué se ejecuta, cambia:'),
        el('pre', '', v.version.touched.join('\n')),
      );
    const row = el('div', 'row');
    row.append(
      button('No ejecutarlo', () => reply(v, false), 'solid'),
      button('Confío en este código', () => reply(v, true)),
    );
    box.append(row);
    out.push(box);
  }
  if (v.problem) out.push(el('p', 'notice bad', v.problem));
  for (const n of v.notes) out.push(el('p', 'notice', n));
  return out;
}
const reply = (v, yes) => invoke('routine_answer', { run: v.id, yes }).then(beat);

function actions(v) {
  const out = openers(v);
  if (v.state === 'stopping' || v.state === 'asking') return out;
  if (!isOver(v)) return [...out, button('Detener', () => halt(v.id)), button('Reiniciar', () => restart(v))];
  const next = v.state === 'failed' ? 'Reintentar' : 'Volver a ejecutar';
  // Con algo por recoger, lo primero es recogerlo.
  out.push(button(next, () => restart(v), v.can_clean ? '' : 'solid'));
  // La rama puede haber avanzado desde entonces.
  if (v.version && !v.version.changes && v.setup.source?.from !== 'commit')
    out.push(
      button('Repetir este mismo commit', () =>
        restart({ ...v, setup: { ...v.setup, source: { from: 'commit', sha: v.version.sha } } }),
      ),
    );
  if (v.can_clean) {
    const clean = button(
      'Recoger lo que quedó',
      async () => {
        clean.disabled = true;
        clean.textContent = 'Recogiendo…';
        const wrong = await invoke('routine_clean', { run: v.id }).then(() => null, String);
        clean.disabled = false;
        clean.textContent = 'Recoger lo que quedó';
        await readShelf();
        paintRun(true);
        // Si falló un paso final, ya queda dicho en la propia ejecución.
        if (wrong && !shelf.history.find(h => h.id === v.id)?.notes.includes(wrong)) problem(wrong);
      },
      'solid',
    );
    out.unshift(clean);
    out.push(button('Descartar', async () => (await discard(v)) && paintRun(true)));
  }
  return out;
}

function pastRow(v) {
  const li = el('li'),
    b = button('', () => {
      shown.run = v.id;
      paintRun(true);
      $('ru-stage').scrollIntoView({ block: 'start' });
    });
  b.dataset.state = v.state;
  if (shown.run === v.id) b.setAttribute('aria-current', 'true');
  b.append(el('b', '', when(v.started)));
  const left = v.state !== 'unfinished' && leftover(v).toLowerCase();
  b.append(el('span', '', [SAID[v.state], left, v.version?.label].filter(Boolean).join(' · ')));
  b.append(el('time', '', lapse(v.started, v.ended)));
  li.append(b);
  return li;
}

// `whole` rehace también lo que no cambia en cada pulso.
function paintRun(whole) {
  const s = saved(shown.id);
  if (!s?.routine) return;
  const mine = runs.filter(r => r.routine === s.id),
    past = shelf.history.filter(r => r.routine === s.id),
    v = mine.find(r => r.id === shown.run) ?? past.find(r => r.id === shown.run);
  if (!v && !sent.has(shown.run)) shown.run = null; // o acaba de empezar y aún no ha llegado
  if (v && stageNow?.shape === shape(v) && stageNow.box.isConnected) stageNow.set(v);
  else if (v) {
    stageNow = runStage(v);
    $('ru-stage').replaceChildren(stageNow.box);
  } else if (whole || stageNow) {
    stageNow = null;
    const box = el('div');
    if (s.routine.about) box.append(el('p', 'about', s.routine.about));
    box.append(el('h3', '', 'Qué hará'), preview(s));
    $('ru-stage').replaceChildren(box);
  }
  const key =
    [...mine, ...past].map(r => r.id + r.state + r.can_clean + (r.version?.sha ?? '')).join() + shown.run;
  if (!whole && $('ru-tabs').dataset.key === key) return;
  $('ru-tabs').dataset.key = key;
  $('ru-tabs').hidden = !mine.length && !v;
  const tab = (text, run) => {
    const b = button(text, () => {
      shown.run = run;
      paintRun(true);
    });
    b.setAttribute('aria-pressed', String(shown.run === run));
    return b;
  };
  const tabs = mine.map(r => {
    const b = tab(r.version ? versionTag(r.version) : 'En marcha', r.id);
    b.dataset.state = r.state;
    return b;
  });
  keeping($('ru-tabs'), () => $('ru-tabs').replaceChildren(...tabs, tab('Qué hará la próxima', null)));
  $('ru-past').hidden = !past.length;
  const list = el('ol');
  list.append(...past.map(pastRow));
  const forget = button('Olvidar el historial', async () => {
    const what = el('p', '', 'Se borran sus registros. Lo que quede por recoger se conserva.');
    if (!(await ask('¿Olvidar el historial?', [what], 'Olvidar'))) return;
    await invoke('routine_forget', { id: s.id });
    await readShelf();
    paintRun(true);
  });
  keeping($('ru-past'), () => $('ru-past').replaceChildren(el('h3', '', 'Anteriores'), list, forget));
  paintGo();
}
