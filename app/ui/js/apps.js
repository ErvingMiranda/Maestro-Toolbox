'use strict';
// Tus aplicaciones: todas las del menú Inicio, y las favoritas también en la pantalla de inicio.

const ICON = 64;
const icons = new Map(); // id → promesa con los puntos del icono

// Solo se piden los iconos que se ven: con cientos a la vez, lo demás tendría que esperar.
const seen = new IntersectionObserver(list => {
  for (const { isIntersecting, target } of list)
    if (isIntersecting) {
      seen.unobserve(target);
      paintIcon(target);
    }
});

async function paintIcon(canvas) {
  const { id } = canvas.dataset;
  if (!icons.has(id)) icons.set(id, invoke('app_icon', { id, side: ICON }));
  const px = await icons.get(id).catch(() => null); // sin icono sigue estando el nombre
  if (px?.byteLength === ICON * ICON * 4)
    canvas.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(px), ICON, ICON), 0, 0);
}

function appIcon(app) {
  const c = el('canvas');
  c.width = c.height = ICON;
  c.dataset.id = app.id;
  c.setAttribute('aria-hidden', 'true');
  seen.observe(c);
  return c;
}

const launch = app =>
  invoke('app_open', { id: app.id }).then(said => {
    bounce();
    card('Listo', said);
  }, problem);

function appTile(app) {
  const b = button('', () => launch(app), 'app');
  b.title = app.name;
  b.append(appIcon(app), el('span', '', app.name));
  return b;
}

// La estrella va al lado del botón, no dentro: son dos acciones distintas.
function appCell(app, favorite) {
  const cell = el('div', 'cell'),
    star = button(favorite ? '★' : '☆', async () => {
      try {
        await invoke('app_favorite', { id: app.id });
        await showApps(false);
        [...document.querySelectorAll('#apps-body .star')].find(s => s.dataset.id === app.id)?.focus();
      } catch (e) {
        problem(e);
      }
    });
  star.className = 'star';
  star.dataset.id = app.id;
  star.setAttribute('aria-pressed', String(favorite));
  star.setAttribute('aria-label', `Favorita: ${app.name}`);
  cell.append(appTile(app), star);
  return cell;
}

async function showApps(fresh) {
  const mine = opening,
    { all, favorites } = await invoke('apps', { fresh });
  if (mine !== opening) return all.length;
  const ids = new Set(favorites.map(a => a.id)),
    grid = list => {
      const g = el('div', 'app-grid');
      g.append(...list.map(a => appCell(a, ids.has(a.id))));
      return g;
    };
  const rest = grid(all.filter(a => !ids.has(a.id))),
    top = grid(favorites),
    body = $('apps-body'),
    at = body.scrollTop;
  body.replaceChildren(
    ...(favorites.length
      ? [el('h3', '', 'Favoritas'), top]
      : [el('p', 'muted', 'Marca una estrella y esa aplicación aparecerá también en el inicio.')]),
    el('h3', '', 'Todas'),
    rest,
  );
  body.scrollTop = at;
  filterApps();
  return all.length;
}

function filterApps() {
  const plain = s => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase(),
    q = plain($('apps-q').value.trim());
  for (const c of document.querySelectorAll('#apps-body .cell')) c.hidden = !plain(c.textContent).includes(q);
}

VIEWS.apps = async () => {
  view('apps');
  const mine = opening;
  $('apps-q').value = '';
  $('apps-q').focus();
  try {
    if (!(await showApps(false)))
      $('apps-body').replaceChildren(el('p', 'muted busy', 'Buscando tus aplicaciones…'));
    if (mine === opening) await showApps(true);
  } catch (e) {
    if (mine === opening) $('apps-body').replaceChildren(el('p', 'notice', String(e)));
  }
};
$('go-apps').onclick = VIEWS.apps;
$('apps-q').oninput = filterApps;
$('apps-q').onkeydown = e => {
  if (e.key === 'Enter') document.querySelector('#apps-body .cell:not([hidden]) .app')?.click();
};
