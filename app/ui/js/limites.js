'use strict';
// Cuota de Codex y Claude Code.

VIEWS.limites = async () => {
  view('limits');
  const body = $('limits-body'),
    again = $('limits-again');
  again.disabled = true;
  body.replaceChildren(el('p', 'muted busy', 'Consultando…'));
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
    const list = await invoke('limits_read');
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
      ]),
    );
  } catch (e) {
    body.replaceChildren(el('p', 'notice', String(e)));
  }
  again.disabled = false;
};
$('limits-again').onclick = VIEWS.limites;
$('go-limits').onclick = VIEWS.limites;
