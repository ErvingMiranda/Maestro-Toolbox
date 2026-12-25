'use strict';
// Cuota de Codex y Claude Code. Al volver se ve la última lectura, y solo se repite si ya es vieja.

const FRESH = 5 * 6e4;
let readAt = 0;

VIEWS.limites = () => {
  view('limits');
  if (!$('limits-again').disabled && Date.now() - readAt > FRESH) readLimits();
};

// Claude Code solo entrega su cuota a su línea de estado, así que hay que pedirle que la comparta.
async function claudeLink() {
  const { on, other } = await invoke('claude_link'),
    change = async () => {
      try {
        await invoke('claude_connect', { on: !on });
        readLimits();
      } catch (e) {
        problem(e);
      }
    };
  if (on) {
    const row = el('div', 'row');
    row.append(button('Desconectar Claude Code', change));
    return row;
  }
  return button(
    'Conectar Claude Code',
    async () => {
      const body = [
        el(
          'p',
          '',
          'Maestro se añadirá a la línea de estado de Claude Code y guardará solo dos porcentajes y cuándo se renuevan. No lee tus conversaciones ni gasta cuota.',
        ),
        el(
          'p',
          '',
          other
            ? 'Ya hay otro programa en esa línea. Seguirá funcionando: Maestro le pasa los datos.'
            : 'Verás tu cuota también debajo de Claude Code.',
        ),
        el(
          'p',
          'muted',
          `Cambia settings.json de Claude Code y deja una copia al lado.${other ? ` Ahora está: ${other}` : ''}`,
        ),
      ];
      if (await ask('¿Conectar Claude Code?', body, 'Conectar')) change();
    },
    'solid',
  );
}

async function readLimits() {
  const body = $('limits-body'),
    again = $('limits-again');
  again.disabled = true;
  if (!readAt) body.replaceChildren(el('p', 'muted busy', 'Consultando…'));
  const span = s => {
    const m = Math.ceil(s / 60);
    return m < 1
      ? 'ahora'
      : m < 60
        ? `en ${m} min`
        : m < 1440
          ? `en ${Math.floor(m / 60)} h ${m % 60} min`
          : `en ${Math.floor(m / 1440)} d ${Math.floor((m % 1440) / 60)} h`;
  };
  try {
    const [list, claude] = await Promise.all([invoke('limits_read'), claudeLink()]);
    readAt = Date.now();
    body.replaceChildren(
      ...list.flatMap(r => [
        el('h3', '', r.name),
        ...('Err' in r.windows
          ? [el('p', 'notice', r.windows.Err)]
          : r.windows.Ok.map(w => {
              const m = el('div', 'meter'),
                top = el('div'),
                p = el('progress');
              p.max = 100;
              p.value = w.left;
              p.setAttribute('aria-label', `${r.name}, ${w.label}`);
              top.append(el('b', '', w.label), el('span', '', `${w.left}% libre`));
              m.append(top, p);
              if (w.resets) m.append(el('small', 'muted', `Se renueva ${span(w.resets - Date.now() / 1e3)}`));
              return m;
            })),
        ...(r.measured ? [el('p', 'muted', `Medido: ${when(r.measured).toLowerCase()}`)] : []),
        ...(r.name === 'Claude' ? [claude] : []),
      ]),
    );
  } catch (e) {
    body.replaceChildren(el('p', 'notice', String(e)));
  }
  again.disabled = false;
}
$('limits-again').onclick = readLimits;
$('go-limits').onclick = VIEWS.limites;
