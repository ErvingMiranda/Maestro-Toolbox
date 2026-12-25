'use strict';
// Tema, estilo de lectura y atajo de teclado.

const LETTERS = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'];

async function applyTheme(theme) {
  try {
    await invoke('act', { text: `tema ${theme}` });
    await refresh();
    markTheme();
  } catch (e) {
    problem(e);
  }
}

function markTheme() {
  const now = document.documentElement.dataset.theme;
  for (const b of document.querySelectorAll('.theme'))
    b.setAttribute('aria-pressed', String(b.dataset.name === now));
  const custom = $('own');
  if (custom) custom.closest('label').classList.toggle('on', now.startsWith('#'));
}

function themes(list) {
  const row = el('div', 'themes');
  for (const [name, seed] of list) {
    const b = button('', () => applyTheme(name), 'theme');
    b.dataset.name = name;
    if (seed) b.style.setProperty('--dot', seed);
    b.append(el('i'), el('span', '', title(name)));
    row.append(b);
  }
  // Un color a medida: se prueba al moverlo y se guarda al soltarlo.
  const own = el('label', 'own'),
    input = el('input'),
    seed = document.documentElement.style.getPropertyValue('--seed');
  input.type = 'color';
  input.id = 'own';
  input.value = seed || '#7d9f88';
  input.oninput = () => dress(input.value, input.value);
  input.onchange = () => applyTheme(input.value);
  own.append(input, el('span', '', 'Tu color'));
  row.append(own);
  return row;
}

function styles(list) {
  const row = el('div', 'themes');
  for (const name of list) {
    const b = button('', async () => {
      await restyle(name);
      mark();
    });
    b.className = 'style';
    b.dataset.name = name;
    b.append(el('i', '', 'Aa'), el('span', '', title(name)));
    row.append(b);
  }
  const mark = () => {
    for (const b of row.children) b.setAttribute('aria-pressed', String(b.dataset.name === $('style').value));
  };
  mark();
  return row;
}

function shortcut({ shortcut: key, can_shortcut }) {
  if (!can_shortcut)
    return el('p', 'muted', 'En tu sistema, crea el atajo en los ajustes de teclado y apúntalo a Maestro.');
  const row = el('div', 'row shortcut'),
    pick = el('select'),
    said = el('span', 'muted');
  pick.setAttribute('aria-label', 'Letra del atajo');
  pick.append(new Option('Sin atajo', ''), ...LETTERS.map(l => new Option(`Ctrl + Alt + ${l}`, l)));
  pick.value = key ?? '';
  said.setAttribute('role', 'status');
  const tell = () => (said.textContent = pick.value ? 'Abre Maestro desde cualquier programa.' : '');
  let saved = pick.value;
  pick.onchange = async () => {
    try {
      await invoke('set_shortcut', { key: pick.value || null });
      saved = pick.value;
      tell();
    } catch (e) {
      pick.value = saved;
      problem(e);
    }
  };
  tell();
  row.append(pick, said);
  return row;
}

VIEWS.ajustes = async () => {
  view('settings');
  const mine = opening,
    s = await invoke('settings');
  if (mine !== opening) return;
  $('settings-body').replaceChildren(
    el('h3', '', 'Tema'),
    themes(s.themes),
    el('h3', '', 'Estilo de lectura'),
    styles(s.styles),
    el('h3', '', 'Atajo de teclado'),
    shortcut(s),
  );
  markTheme();
};
$('go-settings').onclick = VIEWS.ajustes;
