'use strict';
// Cuota de los agentes que haya instalados. Al volver se ve la última lectura, y solo se repite si ya es vieja.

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

function renews(s) {
  const m = Math.ceil(s / 60);
  if (m < 1) return 'Se renueva ahora';
  if (m < 60) return `Se renueva en ${m} min`;
  if (m < 1440) return `Se renueva en ${Math.floor(m / 60)} h ${m % 60} min`;
  return `Se renueva en ${Math.floor(m / 1440)} d ${Math.floor((m % 1440) / 60)} h`;
}

function meter(name, w) {
  const m = el('div', 'meter'),
    top = el('div'),
    p = el('progress');
  p.max = 100;
  p.value = w.left;
  p.setAttribute('aria-label', `${name}, ${w.label}`);
  top.append(el('b', '', w.label), el('span', '', `${w.left}% libre`));
  m.append(top, p);
  if (w.resets) m.append(el('small', 'muted', renews(w.resets - Date.now() / 1e3)));
  return m;
}

// Cada agente aparece en cuanto responde: uno lento no retrasa a los demás.
async function readAgent(name, box) {
  const show = (...parts) => box.replaceChildren(el('h3', '', name), ...parts);
  try {
    const [r, link] = await Promise.all([
      invoke('limits_read', { name }),
      name === 'Claude' ? claudeLink() : null,
    ]);
    show(
      ...('Err' in r.windows ? [el('p', 'notice', r.windows.Err)] : r.windows.Ok.map(w => meter(name, w))),
      ...(r.measured ? [el('p', 'muted', `Medido: ${when(r.measured).toLowerCase()}`)] : []),
      ...(link ? [link] : []),
    );
  } catch (e) {
    show(el('p', 'notice', String(e)));
  }
}

async function readLimits() {
  const body = $('limits-body'),
    again = $('limits-again');
  again.disabled = true;
  try {
    const names = await invoke('limits_agents');
    // Al actualizar se conserva la lectura anterior hasta que llegue la nueva.
    const old = new Map([...body.children].map(b => [b.dataset.agent, b])),
      boxes = names.map(name => {
        if (old.has(name)) return old.get(name);
        const box = el('section');
        box.dataset.agent = name;
        box.append(el('h3', '', name), el('p', 'muted busy', 'Consultando…'));
        return box;
      });
    body.replaceChildren(
      ...(boxes.length
        ? boxes
        : [
            el(
              'p',
              'notice',
              'No encuentro ningún agente en este equipo. Aquí verás cuánto te queda de Codex, Claude Code, Antigravity, Copilot o Grok Build cuando los instales.',
            ),
          ]),
    );
    await Promise.all(names.map((name, i) => readAgent(name, boxes[i])));
    readAt = Date.now();
  } catch (e) {
    body.replaceChildren(el('p', 'notice', String(e)));
  }
  again.disabled = false;
}
$('limits-again').onclick = readLimits;
$('go-limits').onclick = VIEWS.limites;
