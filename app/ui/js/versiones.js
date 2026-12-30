'use strict';
// Elegir qué versión de un proyecto se ejecuta, y las copias de trabajo que Maestro prepara para ello.

const folderName = p => p.split(/[\\/]/).filter(Boolean).pop() ?? p;

// Una rama que está igual aquí y en el remoto es una sola cosa; si difieren, son dos versiones distintas.
function branchVersions(b) {
  const same = b.local && b.remote && b.local.sha === b.remote.sha,
    open = b.current ? ['la que tienes abierta'] : b.worktree ? [`abierta en ${folderName(b.worktree)}`] : [],
    out = [];
  if (b.remote) {
    const tags = same ? ['al día', ...open] : ['publicada'];
    out.push({ source: { from: 'remote', name: b.name }, tip: b.remote, tags, b });
  }
  if (b.local && !same) {
    const tags = ['en tu equipo'];
    if (b.ahead) tags.push(`${b.ahead} sin subir`);
    if (b.behind) tags.push(`${b.behind} por detrás`);
    if (!b.remote) tags.push('sin publicar');
    out.push({
      source: { from: 'local', name: b.name, dirty: false },
      tip: b.local,
      tags: [...tags, ...open],
      b,
    });
  }
  return out;
}

// Devuelve lo elegido, o nada si se cierra sin elegir.
async function chooseVersion(id) {
  const d = $('versions'),
    search = el('input'),
    list = el('div', 'version-list'),
    foot = el('div', 'version-foot'),
    now = JSON.stringify(saved(id).memory.last.source),
    tabs = el('div', 'chips');
  let info = versions.get(id),
    pulls = null,
    tab = 'ramas',
    typed = 0,
    listed = null, // lo que se buscaba al pintar la lista que se ve
    waiting = null; // un Enter que espera a la lista de lo que acabas de escribir
  const pick = source => d.close(JSON.stringify(source));
  search.type = 'search';
  search.placeholder = 'Busca una rama, o pega un número, un enlace o un commit';
  search.setAttribute('aria-label', 'Buscar una versión');

  const versionRow = (name, tags, tip, source, star) => {
    const line = el('div', 'version-row'),
      b = button('', () => pick(source)),
      top = el('span', 'tags');
    top.append(el('b', '', name), ...tags.map(t => el('i', '', t)));
    b.append(top, el('small', '', tip));
    if (JSON.stringify(source) === now) b.setAttribute('aria-current', 'true');
    line.append(b);
    if (star !== undefined) {
      const on = saved(id).memory.stars.includes(star),
        s = button(on ? '★' : '☆', async () => {
          await recall(id, { star });
          await paintList();
          [...list.querySelectorAll('.star')].find(x => x.dataset.id === star)?.focus();
        });
      s.className = 'star';
      s.dataset.id = star;
      s.setAttribute('aria-pressed', String(on));
      s.setAttribute('aria-label', `Rama favorita: ${star}`);
      line.append(s);
    }
    return line;
  };
  const branchRow = ({ source, tip, tags, b }) =>
    versionRow(b.name, tags, `${tip.subject} · ${tip.author}, ${when(tip.when)}`, source, b.name);
  const pullRow = p =>
    versionRow(
      `#${p.number} ${p.title}`,
      [...(p.draft ? ['borrador'] : []), ...(p.external ? ['viene de fuera'] : [])],
      `${p.branch} · ${p.author}, ${when(Date.parse(p.updated) / 1e3)}`,
      { from: 'pull', number: p.number },
    );

  async function paintList() {
    const mine = ++typed,
      text = search.value.trim(),
      q = plain(text),
      out = [],
      number = text
        ? await invoke('routine_pull', { text, repo: info?.slug ?? null }).catch(e => String(e))
        : null;
    if (mine !== typed) return;
    const { stars } = saved(id).memory,
      // La que se llama justo así va delante de todo lo que solo se le parece.
      rank = b => (b.name === text ? 0 : plain(b.name) === q ? 1 : 2),
      found = (tab === 'ramas' && info ? info.branches : [])
        .filter(b => plain(b.name).includes(q))
        .sort((a, b) => rank(a) - rank(b)),
      exact = text ? found.filter(b => rank(b) < 2) : [];
    // Lo que se pega vale aunque no esté en la lista.
    if (text) {
      if (typeof number === 'string') out.push(el('p', 'notice', number));
      else if (number && !(Array.isArray(pulls) && pulls.some(p => p.number === number)))
        out.push(versionRow(`Pull Request ${number}`, [], 'Se busca al ejecutar', { from: 'pull', number }));
      if (!number) out.push(...exact.flatMap(branchVersions).map(branchRow));
      if (/^[0-9a-f]{7,40}$/i.test(text))
        out.push(
          versionRow(`Commit ${text.slice(0, 7)}`, [], 'Se busca al ejecutar', {
            from: 'commit',
            sha: text.toLowerCase(),
          }),
        );
    }
    for (const b of tabs.children) b.setAttribute('aria-pressed', String(b.dataset.tab === tab));
    if (tab === 'prs' || (text && pulls)) {
      if (typeof pulls === 'string') out.push(el('p', 'notice', pulls));
      else if (!pulls) out.push(el('p', 'muted busy', 'Preguntando a GitHub…'));
      else {
        // Un enlace no se parece a nada de la lista: el que nombra se reconoce por su número, y va primero.
        const near = pulls
          .filter(
            p => p.number === number || plain(`#${p.number} ${p.title} ${p.branch} ${p.author}`).includes(q),
          )
          .sort((a, b) => (b.number === number) - (a.number === number));
        out.push(...near.map(pullRow));
        if (!near.length && tab === 'prs') out.push(el('p', 'muted', 'No hay ninguno abierto que coincida.'));
      }
    }
    if (tab === 'ramas' && info) {
      if (info.error) out.push(el('p', 'notice', info.error));
      const first = b =>
          b.name === info.main || b.current || ['develop', 'main'].includes(b.name) || stars.includes(b.name),
        near = q ? [] : found.filter(first),
        rest = found.filter(b => !near.includes(b) && (number || !exact.includes(b)));
      if (near.length) out.push(el('h3', '', 'A mano'), ...near.flatMap(branchVersions).map(branchRow));
      if (rest.length) {
        if (near.length) out.push(el('h3', '', 'Todas, de la más reciente a la más antigua'));
        out.push(...rest.flatMap(branchVersions).map(branchRow));
      }
      if (!found.length && !out.length) out.push(el('p', 'muted', 'Ninguna rama se llama así.'));
    } else if (tab === 'ramas') out.push(el('p', 'muted busy', 'Leyendo las ramas…'));
    list.replaceChildren(...out);
    listed = text;
    if (waiting === text) confirm();
  }
  // Enter elige la primera. Si la lista todavía es de otra búsqueda, o no ha llegado lo que se busca, espera.
  function confirm() {
    const text = search.value.trim();
    if (!text) return;
    const here = listed === text,
      first = here && list.querySelector('.version-row button');
    waiting = !first && (!here || !(tab === 'prs' ? pulls : info)) ? text : null;
    if (first) first.click();
  }
  function paintFoot() {
    const said = [];
    if (info?.fetched) said.push(`Consultado ${when(info.fetched).toLowerCase()}`);
    if (info?.pending) said.push(`en tu carpeta hay ${info.pending} a medias`);
    if (info?.changes) said.push(`${info.changes} sin confirmar`);
    if (info?.stashes) said.push(`${info.stashes} en stash`);
    const go = button('Actualizar', async () => {
      go.disabled = true;
      go.textContent = 'Actualizando…';
      await read(true);
    });
    foot.replaceChildren(
      el('span', 'muted', said.join(' · ')),
      ...(info?.remote === false ? [] : [go]),
      button('Cancelar', () => d.close('')),
    );
  }
  async function read(fresh) {
    try {
      info = await invoke('routine_versions', { id, fresh });
      versions.set(id, info);
    } catch (e) {
      info = info?.branches.length ? { ...info, error: String(e) } : { error: String(e), branches: [] };
    }
    if (fresh) pulls = null;
    if (tab === 'prs' || fresh) readPulls();
    paintList();
    paintFoot();
  }
  async function readPulls() {
    pulls = await invoke('routine_pulls', { id }).catch(String);
    paintList();
  }
  for (const [key, name] of [
    ['ramas', 'Ramas'],
    ['prs', 'Pull Requests abiertos'],
  ]) {
    const b = button(name, () => {
      tab = key;
      waiting = null;
      if (key === 'prs' && !pulls) readPulls();
      paintList();
    });
    b.dataset.tab = key;
    tabs.append(b);
  }
  search.oninput = () => {
    waiting = null;
    paintList();
  };
  search.onkeydown = e => {
    if (e.key !== 'Enter' || e.isComposing) return;
    e.preventDefault();
    if (!e.repeat) confirm(); // la tecla con la que abriste esto puede seguir apretada
  };
  d.replaceChildren(
    el('h2', '', 'Qué versión quieres ejecutar'),
    search,
    tabs,
    list,
    el(
      'p',
      'muted',
      'Se prepara en una copia aparte. Tu carpeta, tus ramas y lo que tengas abierto no cambian.',
    ),
    foot,
  );
  d.returnValue = '';
  paintList();
  paintFoot();
  d.showModal();
  search.focus();
  read(false);
  return new Promise(done =>
    d.addEventListener(
      'close',
      () => {
        typed++;
        done(d.returnValue ? JSON.parse(d.returnValue) : null);
      },
      { once: true },
    ),
  );
}

// --- Las copias de trabajo ---

async function showCopies() {
  const d = $('copies'),
    body = el('div', 'copies'),
    head = el('p', 'muted'),
    wrong = el('p', 'notice');
  wrong.setAttribute('role', 'alert');
  // Dentro del diálogo: por debajo no se vería.
  const say = e => {
    wrong.textContent = e ? String(e) : '';
    wrong.hidden = !e;
  };
  say();
  const paintCopies = async () => {
    const e = await invoke('routine_envs');
    head.textContent = `Están en ${e.root}.${e.free == null ? '' : ` Quedan ${size(e.free)} libres en ese disco.`}`;
    head.className = e.free != null && e.free < 5 * 2 ** 30 ? 'notice' : 'muted';
    body.replaceChildren(
      ...(e.list.length ? [] : [el('p', 'muted', 'Ahora mismo no hay ninguna.')]),
      ...e.list.map(x => {
        const line = el('div', 'copy'),
          words = el('div'),
          bytes = el('span', 'muted busy', 'midiendo'),
          drop = button('Borrar', async () => {
            drop.disabled = true;
            drop.textContent = 'Borrando…';
            await invoke('routine_env_drop', { name: x.name }).then(() => say(), say);
            paintCopies();
          });
        invoke('routine_env_size', { name: x.name }).then(n => {
          bytes.textContent = size(n);
          bytes.classList.remove('busy');
        });
        drop.disabled = x.busy || x.held;
        words.append(
          el('b', '', saved(x.routine)?.routine?.name ?? x.routine),
          el(
            'small',
            '',
            `${x.label} · ${x.sha.slice(0, 7)} · ${x.busy ? 'en uso' : x.held ? 'queda algo por recoger en «Anteriores»' : when(x.used)}`,
          ),
        );
        line.append(words, bytes, drop);
        return line;
      }),
    );
  };
  const move = async path => {
    const { root, list } = await invoke('routine_envs'),
      // Con su disco sin conectar no se ve ninguna, y lo que no se ve no se borra.
      now = list.length
        ? 'Las copias de ahora se borran y se preparan otra vez en la nueva cuando hagan falta.'
        : `Ahora mismo no veo ninguna copia en ${root}. Si están en un disco sin conectar, se quedan ahí ocupando sitio: conéctalo antes para que se borren.`;
    const sure = await ask(
      '¿Cambiar de carpeta?',
      [el('p', '', now), el('p', 'muted', 'Tus proyectos no se tocan.')],
      'Cambiar de carpeta',
    );
    if (!sure) return;
    await invoke('routine_envs_move', { path }).then(() => say(), say);
    paintCopies();
  };
  const row = el('div', 'row');
  row.append(
    button('Cambiar de carpeta', async () => {
      const p = await invoke('space_pick');
      if (p) move(p);
    }),
    button('Volver a la de siempre', () => move(null)),
    Object.assign(
      button('Cerrar', () => d.close(), 'solid'),
      { autofocus: true },
    ),
  );
  d.replaceChildren(
    el('h2', '', 'Copias de trabajo'),
    el(
      'p',
      '',
      'Cada versión de un proyecto se ejecuta en una copia de Maestro. Guarda las dos últimas de cada rutina para no instalar todo otra vez; las demás se borran solas.',
    ),
    head,
    wrong,
    body,
    row,
  );
  d.showModal();
  paintCopies().catch(problem);
}
