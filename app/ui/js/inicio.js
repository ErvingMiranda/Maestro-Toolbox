'use strict';
// Los widgets de Inicio, la hora y lo que suena, y la guía que abre «?».

const LISTEN = 3000;
let song = '', // la que ya está pintada
  listening = 0;

function tick() {
  const now = new Date();
  // Con el formato de tu sistema; si es de 12 horas, el «p. m.» va en pequeño.
  $('time').replaceChildren(
    ...new Intl.DateTimeFormat([], { hour: 'numeric', minute: '2-digit' })
      .formatToParts(now)
      .map(p => el(p.type === 'dayPeriod' ? 'small' : 'span', '', p.value)),
  );
  $('date').textContent = title(
    now.toLocaleDateString('es', { weekday: 'long', day: 'numeric', month: 'long' }),
  );
  setTimeout(tick, 60100 - (now % 6e4)); // justo después de cada cambio de minuto
}

// Solo pregunta con Inicio a la vista, y el hueco desaparece si no suena nada.
async function hear() {
  clearTimeout(listening);
  if ($('start').hidden) return;
  if (!document.hidden) {
    const p = await invoke('playing').catch(() => null),
      now = p ? `${p.title}\n${p.artist}` : '';
    if (now !== song) {
      song = now;
      $('playing').hidden = !p;
      if (p) {
        $('song').textContent = $('song').title = p.title;
        $('artist').textContent = p.artist;
        $('cover').hidden = true;
        const art = await invoke('playing_cover').catch(() => null);
        if (now === song && art) {
          $('cover').src = art;
          $('cover').hidden = false;
        }
      }
    }
  }
  clearTimeout(listening);
  listening = setTimeout(hear, LISTEN);
}
document.addEventListener('visibilitychange', () => document.hidden || hear());

// Un ejemplo se escribe en la bandeja, pero no se ejecuta: así se ve qué haría.
function attempt(text) {
  $('q').value = text;
  home();
}

VIEWS.guia = async () => {
  view('guide');
  const body = $('guide-body');
  if (body.firstChild) return;
  const list = await invoke('guide_read'),
    cards = el('div', 'guide');
  for (const e of list) {
    const c = el('section'),
      row = el('div', 'examples');
    c.append(el('h3', '', e.title), el('p', '', e.about), row);
    row.append(...e.examples.map(x => button(x, () => attempt(x))));
    if (!e.examples.length) row.append(button('Elegir un archivo', () => $('pick').click()));
    cards.append(c);
  }
  const keys = el('dl', 'keys');
  for (const [k, what] of [
    ['Enter', 'hace lo que dice el botón de la respuesta'],
    ['Ctrl + K', 'vuelve a la bandeja desde cualquier sección'],
    ['Ctrl + O', 'elige un archivo'],
    ['Esc', 'borra lo escrito y, si no hay nada, vuelve a Inicio'],
  ])
    keys.append(el('dt', '', k), el('dd', '', what));
  body.replaceChildren(
    el(
      'p',
      'lead',
      'Escribe, pega o suelta algo y Maestro lo resuelve según lo que sea. Toca un ejemplo para probarlo: no se ejecuta hasta que pulses Enter.',
    ),
    cards,
    el('p', 'notice', 'Maestro no es un chat: no responde preguntas ni busca en internet.'),
    el('h3', '', 'Teclas'),
    keys,
  );
};
$('go-guide').onclick = VIEWS.guia;
