'use strict';
// Procesador, memoria, discos y programas, en vivo mientras la vista está abierta.

const PULSE = 2000;
const percent = u => (u.total ? (u.used / u.total) * 100 : 0);

function gauge(name) {
  const box = el('div', 'gauge'),
    value = el('b'),
    detail = el('small', 'muted'),
    bar = el('progress'),
    history = [];
  const line = document.createElementNS('http://www.w3.org/2000/svg', 'svg'),
    path = document.createElementNS('http://www.w3.org/2000/svg', 'polyline');
  line.setAttribute('viewBox', '0 0 59 100');
  line.setAttribute('preserveAspectRatio', 'none');
  line.setAttribute('aria-hidden', 'true');
  line.append(path);
  bar.max = 100;
  bar.setAttribute('aria-label', name);
  box.append(el('span', '', name), value, detail, line, bar);
  box.set = (now, text) => {
    value.textContent = `${Math.round(now)}%`;
    detail.textContent = text;
    bar.value = now;
    history.push(now);
    if (history.length > 60) history.shift();
    const start = 60 - history.length;
    path.setAttribute('points', history.map((v, i) => `${start + i},${98 - v * 0.96}`).join(' '));
  };
  // Mientras no se miraba no hubo lecturas: la línea empieza de nuevo.
  box.restart = () => (history.length = 0);
  return box;
}

function diskRow(d) {
  const row = button('', () => VIEWS.espacio(d.path), 'disk'),
    bar = el('progress'),
    free = d.usage.total - d.usage.used;
  bar.max = 100;
  bar.value = percent(d.usage);
  bar.setAttribute('aria-hidden', 'true');
  row.append(
    el('b', '', d.path),
    el('span', 'muted', `${size(free)} libres de ${size(d.usage.total)}`),
    bar,
    el('span', 'go', 'Ver qué lo ocupa'),
  );
  return row;
}

function appRow(a, most) {
  const row = el('li'),
    bar = el('i');
  bar.style.width = `${(a.memory / most) * 100}%`;
  const many = a.processes > 1 ? ` (${a.processes} procesos)` : '';
  row.append(bar, el('span', '', a.name + many), el('span', 'muted', `${Math.round(a.cpu)}% CPU`));
  row.append(el('b', '', size(a.memory)));
  return row;
}

const cpu = gauge('Procesador'),
  memory = gauge('Memoria'),
  gauges = el('div', 'gauges'),
  disks = el('div', 'disks'),
  apps = el('ol', 'apps-use');
gauges.append(cpu, memory);

VIEWS.equipo = async () => {
  view('equipo');
  const mine = opening;
  cpu.restart();
  memory.restart();
  // Al volver se ve la última lectura en lugar de una pantalla vacía.
  if (!gauges.isConnected) $('eq-body').replaceChildren(el('p', 'muted busy', 'Midiendo…'));
  let timer = 0,
    seen = '';
  leave = () => {
    clearTimeout(timer);
    invoke('machine_done');
  };
  const read = async () => {
    try {
      const m = await invoke('machine');
      if (opening !== mine) return;
      if (!gauges.isConnected)
        $('eq-body').replaceChildren(
          gauges,
          el('h3', '', 'Discos'),
          disks,
          el('h3', '', 'Lo que más memoria usa'),
          apps,
        );
      cpu.set(m.cpu, `${m.cores} núcleos`);
      memory.set(percent(m.memory), `${size(m.memory.used)} de ${size(m.memory.total)}`);
      // Los discos son botones: se rehacen solo si cambian, para no quitarles el foco.
      const now = JSON.stringify(m.disks);
      if (now !== seen) disks.replaceChildren(...m.disks.map(diskRow));
      seen = now;
      apps.replaceChildren(...m.apps.map(a => appRow(a, m.apps[0].memory)));
      const h = Math.floor(m.uptime / 3600);
      $('eq-uptime').textContent =
        `Encendido hace ${h >= 24 ? `${Math.floor(h / 24)} d ${h % 24} h` : `${h} h ${Math.floor((m.uptime % 3600) / 60)} min`}`;
    } catch (e) {
      if (opening === mine) $('eq-body').replaceChildren(el('p', 'notice', String(e)));
      return;
    }
    timer = setTimeout(read, document.hidden ? PULSE * 5 : PULSE);
  };
  // La primera lectura del procesador necesita otra con la que compararse.
  await invoke('machine').catch(() => {});
  if (opening !== mine) return $('equipo').hidden && invoke('machine_done');
  timer = setTimeout(read, 300);
};
$('go-equipo').onclick = VIEWS.equipo;
