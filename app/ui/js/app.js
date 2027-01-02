'use strict';
// La bandeja, la pantalla de inicio y el arranque. Se carga la última.

// `bosque` y `atardecer` traen sus colores en la hoja de estilo; los demás salen de `seed`.
function dress(theme, seed) {
  const root = document.documentElement;
  root.dataset.theme = theme;
  seed ? root.style.setProperty('--seed', seed) : root.style.removeProperty('--seed');
}

async function refresh() {
  const s = await invoke('state');
  dress(s.theme, s.seed);
  document.documentElement.dataset.style = $('style').value = s.style;
  $('favorites').replaceChildren(...s.routines.map(routineTile), ...s.favorites.map(appTile));
  $('recents').replaceChildren(
    ...(s.recents.length
      ? s.recents.map(r => {
          const b = el('button');
          b.append(el('b', '', r.name), el('span', '', r.folder));
          b.title = r.path;
          b.onclick = () => open(r.path);
          return b;
        })
      : [el('p', 'empty', 'Suelta un archivo aquí para empezar.')]),
  );
  $('notes').replaceChildren(
    ...(s.notes.length
      ? s.notes.map(n => {
          const li = el('li'),
            x = el('button', '', 'Quitar');
          x.setAttribute('aria-label', 'Quitar nota: ' + n);
          x.onclick = async () => {
            await invoke('remove_note', { text: n }).catch(problem);
            refresh();
          };
          li.append(el('span', '', n), x);
          return li;
        })
      : [el('li', 'empty', 'Escribe una frase y Enter.')]),
  );
}

// Dice si la respuesta es la de lo que hay escrito.
async function think() {
  stopUpdate?.();
  const mine = ++turn,
    a = await invoke('think', { text: $('q').value });
  if (mine !== turn) return false; // llegó tarde: ya se escribió otra cosa
  answer = a;
  a ? card(a.title, a.body, a.action, a.kind) : $('answer').replaceChildren();
  return true;
}
const clear = () => {
  stopUpdate?.();
  $('q').value = '';
  answer = null;
  turn++;
  $('answer').replaceChildren();
};

let downloadId = Date.now(),
  stopUpdate = null;
async function showUpdate(mine, screen) {
  const here = () => mine === turn && screen === opening;
  const manual = () =>
    link('Ver versiones en GitHub', 'https://github.com/ErvingMiranda/Maestro-Toolbox/releases/latest');
  const failure = e => {
    if (!here()) return;
    problem(e);
    $('answer').firstChild.firstChild.append(manual());
  };
  card('Actualizar', 'Consultando GitHub…');
  try {
    const offer = await invoke('check_update');
    if (!here()) return;
    card('Actualizar', offer.message);
    const c = $('answer').firstChild;
    for (const p of offer.packages) {
      const get = button(`Descargar y verificar ${p.name} (${Math.ceil(p.size / 1000000)} MB)`, async () => {
        if (!here() || !get.isConnected || get.disabled) return;
        get.disabled = true;
        const id = ++downloadId;
        card('Descargando y verificando', p.name);
        let finished = false;
        const cancel = button('Cancelar', async () => {
          cancel.disabled = true;
          cancel.textContent = 'Cancelando…';
          try {
            // La orden puede llegar antes de que el núcleo registre la descarga.
            while (!finished && !(await invoke('cancel_update', { id }))) {
              await new Promise(done => setTimeout(done, 100));
            }
          } catch (e) {
            failure(e);
          }
        });
        $('answer').firstChild.append(cancel);
        const stop = () => {
          if (!cancel.disabled && !finished) cancel.onclick();
        };
        leave = stopUpdate = stop;
        cancel.focus();
        try {
          const saved = await invoke('download_update', { name: p.name, id });
          if (here()) card('Listo', saved);
        } catch (e) {
          if (here() && e === 'Descarga cancelada.') card('Actualizar', e);
          else failure(e);
        } finally {
          finished = true;
          if (leave === stop) leave = null;
          if (stopUpdate === stop) stopUpdate = null;
          if (here()) $('q').focus();
        }
      });
      c.firstChild.append(get);
    }
    c.firstChild.append(manual());
  } catch (e) {
    failure(e);
  }
}

async function go() {
  if (!(await think())) return; // la de antes ejecutaría otra cosa
  const a = answer;
  if (!a?.action) return;
  let mine = turn;
  const screen = opening;
  try {
    if (a.kind === 'update') return await showUpdate(mine, screen);
    if (a.path && !a.view) return await open(a.path);
    if (a.view) {
      clear();
      return VIEWS[a.view](a.path);
    }
    if (a.action === 'Copiar') {
      await navigator.clipboard.writeText(a.body);
      $('answer').querySelector('button').textContent = 'Copiado';
      return;
    }
    const said = await invoke('act', { text: $('q').value });
    if (mine !== turn || screen !== opening) return;
    clear();
    mine = turn;
    await refresh();
    if (mine !== turn || screen !== opening) return;
    bounce();
    card('Listo', said);
  } catch (e) {
    if (screen === opening && mine === turn) problem(e);
  }
}

// Lo que estabas escribiendo sigue ahí al volver.
function home() {
  view('start');
  refresh();
  hear();
  if ($('q').value) think();
  $('q').focus();
}

$('q').oninput = think;
$('tray').onsubmit = e => {
  e.preventDefault();
  go();
};
// Cada tecla escribe su texto. Lo que tengas seleccionado, o el cursor, queda en «|».
const KEYS = {
  'x²': ['|²', 'Al cuadrado'],
  xⁿ: ['|^()', 'Elevado a'],
  'a/b': ['(|)/()', 'Fracción'],
  '√': ['√(|)', 'Raíz cuadrada'],
  '( )': ['(|)', 'Paréntesis'],
  sen: ['sen(|)', 'Seno'],
  cos: ['cos(|)', 'Coseno'],
  tan: ['tan(|)', 'Tangente'],
  ln: ['ln(|)', 'Logaritmo natural'],
  log: ['log(|)', 'Logaritmo en base 10'],
  π: ['|π', 'Pi'],
  '±': ['|±', 'Más o menos'],
  '∫': ['∫|dx', 'Integral'],
};
function write(text) {
  const q = $('q'),
    [from, to] = [q.selectionStart, q.selectionEnd],
    [before, after] = text.split('|');
  let chosen = q.value.slice(from, to);
  // Elevar «x+1» es elevarlo entero, no solo el 1.
  if (/^[²^]/.test(after) && chosen.length > 1) chosen = `(${chosen})`;
  q.setRangeText(before + chosen + after, from, to);
  // Con el hueco ya lleno, el cursor pasa al siguiente: el exponente o el denominador.
  const next = before && !chosen ? 0 : after.endsWith('()') ? after.length - 1 : after.length;
  const at = from + before.length + chosen.length + next;
  q.setSelectionRange(at, at);
  q.focus();
  think();
}
$('keys').append(
  ...Object.entries(KEYS).map(([name, [text, label]]) => {
    const b = button(name, () => write(text));
    b.title = label;
    b.setAttribute('aria-label', label);
    return b;
  }),
);
$('math').onclick = () => {
  $('keys').hidden = !$('keys').hidden;
  $('math').setAttribute('aria-expanded', !$('keys').hidden);
  $('q').focus();
};
$('pick').onclick = async () => {
  const p = await invoke('pick');
  if (p) open(p);
};
$('home').onclick = $('go-start').onclick = home;
addEventListener('keydown', e => {
  const k = e.key.toLowerCase(),
    c = e.ctrlKey || e.metaKey;
  if (c && k === 'k') {
    e.preventDefault();
    home();
    $('q').select();
  }
  if (c && k === 'o') {
    e.preventDefault();
    $('pick').click();
  }
  // Un diálogo abierto se cierra solo, y el editor de rutinas puede tener cambios sin guardar.
  if (
    k === 'escape' &&
    !document.querySelector('dialog[open]') &&
    $('ru-editor').hidden &&
    $('ru-review').hidden
  )
    $('answer').firstChild || (!$('start').hidden && $('q').value) ? clear() : home();
});
listen('tauri://drag-enter', () => $('win').classList.add('over'));
listen('tauri://drag-leave', () => $('win').classList.remove('over'));
listen('tauri://drag-drop', e => {
  $('win').classList.remove('over');
  const [path] = e.payload.paths;
  if (!path || !$('ru-editor').hidden || !$('ru-review').hidden) return; // no quita de delante lo que estás escribiendo
  const making = !$('rutinas').hidden;
  for (const d of document.querySelectorAll('dialog[open]')) d.close();
  if (making && /\.json$/i.test(path)) importFile(path);
  else making ? suggestFrom(path) : open(path);
});

// Refracción real donde el motor es Chromium (Windows). En los demás queda el desenfoque.
if (navigator.userAgentData?.brands.some(b => b.brand === 'Chromium')) {
  const w = $('win');
  const lens = () => {
    const x = w.offsetWidth,
      y = w.offsetHeight,
      e = 26;
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${x}" height="${y}"><defs><linearGradient id="r"><stop stop-color="#f00"/><stop offset="1" stop-color="#000"/></linearGradient><linearGradient id="b" x2="0" y2="1"><stop stop-color="#00f"/><stop offset="1" stop-color="#000"/></linearGradient><filter id="f"><feGaussianBlur stdDeviation="14"/></filter></defs><path d="M0 0H${x}V${y}H0Z"/><path fill="url(#r)" d="M0 0H${x}V${y}H0Z"/><path fill="url(#b)" style="mix-blend-mode:screen" d="M0 0H${x}V${y}H0Z"/><rect x="${e}" y="${e}" width="${x - 2 * e}" height="${y - 2 * e}" rx="24" fill="#800080" filter="url(#f)"/></svg>`;
    const m = $('map');
    m.setAttribute('href', 'data:image/svg+xml,' + encodeURIComponent(svg));
    m.setAttribute('width', x);
    m.setAttribute('height', y);
    w.style.backdropFilter = 'url(#lens) saturate(1.4)';
  };
  const ro = new ResizeObserver(lens);
  ro.observe(w);
}

const STYLES = ['maestro', 'académico', 'cuaderno', 'pizarra'];
$('style').append(...STYLES.map(s => new Option(title(s), s)));
// `--ajustes` abre una vista y `--rutina=respaldo` ejecuta esa rutina.
const jump = arg => {
  const [name, what] = arg.slice(2).split('=');
  VIEWS[name]?.(what);
};
refresh().then(async () => {
  const p = await invoke('initial');
  p?.startsWith('--') ? jump(p) : p ? open(p) : $('q').focus();
});
// Se volvió a llamar a Maestro con la ventana ya abierta.
listen('again', ({ payload }) => {
  if (payload) return jump(payload);
  if (!$('reader').hidden || !$('ru-editor').hidden || !$('ru-review').hidden) return; // no quita de delante un documento ni lo que escribes
  home();
  $('q').select();
});
tick();
hear();
watch();
