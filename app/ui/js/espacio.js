'use strict';
// El mapa del disco: cuanto más grande el rectángulo, más ocupa.

const count = n => (n === 1 ? '1 archivo' : `${n.toLocaleString('es')} archivos`);
let folder = null, // la carpeta que se está mirando
  chosen = null, // el archivo elegido
  measuring = null, // la ruta que se está midiendo; la medición sigue aunque cambies de sección
  turnSp = 0; // cada medición o carpeta nueva invalida las respuestas que lleguen tarde

// Reparte un rectángulo en trozos proporcionales y lo más cuadrados posible (squarified treemap).
function squarify(items, x, y, w, h) {
  const out = [],
    total = items.reduce((s, i) => s + i.size, 0),
    scale = total ? (w * h) / total : 0;
  let rest = items.map(item => ({ item, area: item.size * scale }));
  const worst = (row, sum, side) =>
    Math.max(
      ...row.map(r => Math.max((side * side * r.area) / (sum * sum), (sum * sum) / (side * side * r.area))),
    );
  while (rest.length) {
    const side = Math.min(w, h),
      row = [rest[0]];
    let sum = rest[0].area;
    while (row.length < rest.length) {
      const next = rest[row.length];
      if (worst([...row, next], sum + next.area, side) > worst(row, sum, side)) break;
      row.push(next);
      sum += next.area;
    }
    const thick = sum / side;
    let at = 0;
    for (const { item, area } of row) {
      const long = area / thick;
      out.push(w < h ? { item, x: x + at, y, w: long, h: thick } : { item, x, y: y + at, w: thick, h: long });
      at += long;
    }
    if (w < h) ((y += thick), (h -= thick));
    else ((x += thick), (w -= thick));
    rest = rest.slice(row.length);
  }
  return out;
}

function draw() {
  const map = $('sp-map'),
    { width, height } = map.getBoundingClientRect();
  if (!folder || !width) return;
  const tiles = squarify(folder.items, 0, 0, width, height).map(({ item, x, y, w, h }, i) => {
    const t = button('', () => pick(item), 'tile');
    t.classList.toggle('dir', item.dir);
    t.disabled = !item.path;
    t.style.cssText = `left:${x}px;top:${y}px;width:${w}px;height:${h}px;--n:${Math.min(i, 9)}`;
    const share = `${Math.round((item.size / folder.size) * 100)}%`;
    t.title = `${item.name}\n${size(item.size)} (${share})`;
    t.setAttribute('aria-label', `${item.name}, ${size(item.size)}, ${share}`);
    t.setAttribute('aria-pressed', String(!!item.path && item.path === chosen?.path));
    if (w > 70 && h > 34) t.append(el('b', '', item.name));
    if (w > 70 && h > 58) t.append(el('small', '', size(item.size)));
    return t;
  });
  map.replaceChildren(...tiles);
  if (!tiles.length) map.append(el('p', 'muted', 'Esta carpeta está vacía.'));
}

function paint(f) {
  folder = f;
  chosen = null;
  // La ruta, desde lo medido hasta aquí. Cada trozo lleva a su carpeta.
  const rel = f.path.slice(f.root.length).split(/[\\/]/).filter(Boolean),
    slash = f.root.includes('\\') ? '\\' : '/';
  let at = f.root.replace(/[\\/]$/, '');
  const crumbs = [button(f.root, () => enter(f.root))];
  for (const name of rel) {
    const to = (at += slash + name);
    crumbs.push(button(name, () => enter(to)));
  }
  crumbs.at(-1).setAttribute('aria-current', 'page');
  $('sp-path').replaceChildren(...crumbs);
  describe();
  draw();
}

function describe() {
  const f = folder,
    it = chosen,
    path = it?.path ?? f.path,
    tools = [button('Mostrar en su carpeta', () => invoke('space_reveal', { path }).catch(problem))];
  if (f.path !== f.root || it) tools.push(button('A la Papelera', () => recycle(path, it ?? f)));
  tools.push(
    button('Medir de nuevo', () => measure(f.root)),
    button('Medir otra', choose),
  );
  $('sp-tools').replaceChildren(...tools);
  const denied = f.denied ? ` ${f.denied} carpetas del sistema no se dejan leer y no cuentan.` : '';
  $('sp-foot').textContent = it
    ? `${it.name}: ${size(it.size)}`
    : `${size(f.size)} en ${count(f.files)}.${denied}`;
}

// Una carpeta se abre; un archivo solo se elige.
function pick(item) {
  if (item.dir) return enter(item.path);
  chosen = item.path === chosen?.path ? null : item;
  describe();
  draw();
}

async function enter(path) {
  const mine = ++turnSp,
    f = await invoke('space_folder', { path });
  if (f && mine === turnSp) paint(f);
}

async function recycle(path, item) {
  const what = [
    el('p', '', path),
    el(
      'p',
      '',
      `Ocupa ${size(item.size)}. Podrás recuperarlo desde la Papelera; el espacio se libera al vaciarla.`,
    ),
  ];
  if (!(await ask(`¿Enviar «${item.name ?? path.split(/[\\/]/).pop()}» a la Papelera?`, what, 'Enviar')))
    return;
  const mine = ++turnSp;
  try {
    const f = await invoke('space_recycle', { path });
    if (f && mine === turnSp) paint(f);
  } catch (e) {
    problem(e);
  }
}

async function choose() {
  const path = await invoke('space_pick');
  if (path) measure(path);
}

// Un punto en la pestaña: late mientras mide y se queda fijo si terminó sin que lo vieras.
function signal(state) {
  const b = $('go-espacio');
  if (!state) delete b.dataset.state;
  else b.dataset.state = state;
  b.setAttribute(
    'aria-label',
    { busy: 'Espacio, midiendo', done: 'Espacio, medición terminada' }[state] ?? 'Espacio',
  );
}

// Sin ruta o con la que ya está medida, enseña lo que hay. Lo demás se mide.
VIEWS.espacio = path => {
  if ((measuring !== null || folder) && (path == null || path === (measuring ?? folder?.root))) showSpace();
  else return measure(path);
};

function showSpace() {
  view('espacio');
  if ($('go-espacio').dataset.state === 'done') signal();
}

// La pestaña no mide por su cuenta: la primera vez pregunta qué.
async function openSpace() {
  // Con señal hay algo que ver, aunque sea que la medición falló.
  if (measuring !== null || folder || $('go-espacio').dataset.state) return showSpace();
  view('espacio');
  const mine = ++turnSp;
  $('sp-path').replaceChildren(el('h2', '', 'Espacio en disco'));
  $('sp-tools').replaceChildren(button('Elegir carpeta', choose));
  $('sp-foot').textContent = 'Elige qué medir. Puedes cambiar de sección mientras tanto.';
  const m = await invoke('machine').catch(() => null);
  if ($('equipo').hidden) invoke('machine_done');
  if (mine !== turnSp || !m) return;
  const list = el('div', 'disks');
  list.append(...m.disks.map(diskRow));
  $('sp-map').replaceChildren(list);
}
$('go-espacio').onclick = openSpace;

async function measure(path) {
  const mine = ++turnSp;
  folder = chosen = null;
  measuring = path ?? '';
  signal('busy');
  view('espacio');
  $('sp-path').replaceChildren(el('h2', '', 'Espacio en disco'));
  $('sp-map').replaceChildren(el('p', 'muted busy', 'Midiendo…'));
  $('sp-tools').replaceChildren(button('Detener', () => invoke('space_stop')));
  $('sp-foot').textContent = '';
  const timer = setInterval(async () => {
    const [files, bytes] = await invoke('space_progress');
    if (mine === turnSp && !folder) $('sp-map').firstChild.textContent = `${size(bytes)} en ${count(files)}…`;
  }, 250);
  try {
    const f = await invoke('space_scan', { path: path ?? null });
    if (mine === turnSp) paint(f);
  } catch (e) {
    if (mine !== turnSp) return;
    $('sp-map').replaceChildren(el('p', 'notice', String(e)));
    $('sp-tools').replaceChildren(button('Medir otra', choose));
  } finally {
    clearInterval(timer);
    if (mine === turnSp) {
      measuring = null;
      signal($('espacio').hidden && 'done');
    }
  }
}
new ResizeObserver(draw).observe($('sp-map'));
