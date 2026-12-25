'use strict';
// El visor: documentos, fórmulas, diagramas y recarga al guardar.

// Mermaid pesa 5 MB: solo se carga si el documento trae un diagrama.
let mermaidReady;
const loadMermaid = () =>
  (mermaidReady ??= new Promise((ok, no) => {
    const s = el('script');
    s.src = 'vendor/mermaid/mermaid.min.js';
    s.onload = ok;
    s.onerror = no;
    document.head.append(s);
  }));
let diagram = 0;
async function diagrams(root) {
  const blocks = root.querySelectorAll('code.language-mermaid');
  if (!blocks.length) return;
  await loadMermaid();
  const css = getComputedStyle(document.documentElement),
    c = n => css.getPropertyValue(n).trim();
  mermaid.initialize({
    startOnLoad: false,
    suppressErrorRendering: true,
    securityLevel: 'strict',
    theme: 'base',
    fontFamily: 'Figtree, sans-serif',
    themeVariables: {
      primaryColor: c('--code'),
      primaryTextColor: c('--wine'),
      primaryBorderColor: c('--g5'),
      lineColor: c('--g6'),
      secondaryColor: c('--quote'),
      tertiaryColor: c('--paper'),
    },
  });
  for (const b of blocks)
    try {
      const { svg } = await mermaid.render('diagrama-' + ++diagram, b.textContent),
        d = el('div', 'mermaid');
      d.innerHTML = svg;
      b.parentElement.replaceWith(d);
    } catch {
      b.parentElement.before(el('p', '', 'Este diagrama tiene un error de sintaxis:'));
    }
}

const frame = on => {
  $('frame').hidden = !on;
  $('doc').hidden = on;
  if (on) $('frame').src = convertFileSrc('documento', 'doc') + '?' + Date.now();
  else $('frame').removeAttribute('src');
};

async function show(v) {
  const same = current?.path === v.path,
    y = $('doc').scrollTop;
  current = v;
  $('name').textContent = v.name;
  // Se prepara fuera de la vista para que al guardar no parpadee.
  const next = el('div');
  next.innerHTML = v.html;
  for (const m of next.querySelectorAll('.math'))
    math(m, m.textContent, m.classList.contains('math-display'));
  await diagrams(next).catch(() => {});
  if (current !== v) return;
  $('doc').replaceChildren(...next.childNodes);
  frame(v.kind === 'pdf' || v.kind === 'page');
  $('compile').hidden = v.kind !== 'tex';
  $('hint').textContent =
    v.kind === 'tex' ? 'Compila solo documentos de confianza' : 'Se actualiza al guardar';
  view('reader');
  $('doc').scrollTop = same ? y : 0;
}
$('compile').onclick = async () => {
  const c = current,
    b = $('compile');
  b.disabled = true;
  b.textContent = 'Compilando…';
  try {
    await invoke('compile', { path: c.path });
    if (current === c) {
      frame(true);
      $('answer').replaceChildren();
    }
  } catch (e) {
    problem(e);
  }
  b.disabled = false;
  b.textContent = 'Compilar a PDF';
};
async function open(path) {
  const mine = ++opening;
  try {
    const v = await invoke('read', { path });
    if (mine !== opening) return;
    clear();
    bounce();
    await refresh();
    if (v?.kind === 'folder') return VIEWS.espacio(v.path);
    v ? await show(v) : card('Listo', 'Abierto con la aplicación de tu sistema.');
  } catch (e) {
    problem(e);
  }
}

// Consultar la fecha del archivo es barato y funciona igual en los tres sistemas.
async function watch() {
  const c = current;
  if (c)
    try {
      const s = await invoke('stamp', { path: c.path });
      if (s && s !== c.stamp && current === c) {
        const v = await invoke('read', { path: c.path });
        if (v && current === c) await show(v);
      }
    } catch {
      /* a medio guardar: se reintenta en la próxima vuelta */
    }
  setTimeout(watch, 400);
}

$('doc').onclick = e => {
  const a = e.target.closest('a');
  if (!a) return;
  e.preventDefault();
  const h = a.getAttribute('href');
  if (/^https?:/i.test(h)) invoke('act', { text: h }).catch(problem);
};
