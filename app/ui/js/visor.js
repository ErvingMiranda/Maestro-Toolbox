'use strict';
// El visor: documentos, fórmulas, diagramas y recarga al guardar.

// Lo pesado solo se carga si el documento lo necesita.
const loading = {};
const load = src =>
  (loading[src] ??= new Promise((ok, no) => {
    const s = el('script');
    s.src = `vendor/${src}`;
    s.onload = ok;
    s.onerror = no;
    document.head.append(s);
  }));

async function highlight(root) {
  const blocks = [...root.querySelectorAll('pre > code[class^="language-"]')].filter(
    b => !b.matches('.language-mermaid, .language-plaintext'),
  );
  if (!blocks.length) return;
  await load('highlight/highlight.min.js');
  for (const b of blocks) {
    const language = b.className.slice('language-'.length);
    // Se rehace a partir del texto; el resaltador escapa lo que recibe.
    if (hljs.getLanguage(language)) b.innerHTML = hljs.highlight(b.textContent, { language }).value;
  }
}

let diagram = 0;
async function diagrams(root) {
  const blocks = root.querySelectorAll('code.language-mermaid');
  if (!blocks.length) return;
  await load('mermaid/mermaid.min.js');
  const css = getComputedStyle($('doc')),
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
  await Promise.allSettled([diagrams(next), highlight(next)]);
  if (current !== v) return;
  $('doc').replaceChildren(...next.childNodes);
  frame(v.kind === 'pdf' || v.kind === 'page');
  $('compile').hidden = v.kind !== 'tex';
  $('style').hidden = $('print').hidden = !$('frame').hidden;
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
  if (/\.maestro\.json$/i.test(path)) return importFile(path);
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

// Los diagramas llevan los colores dentro: al cambiar de estilo hay que dibujarlos otra vez.
async function restyle(name) {
  try {
    await invoke('act', { text: `estilo ${name}` });
    await refresh();
    if (current) await show(current);
  } catch (e) {
    problem(e);
  }
}
$('style').onchange = () => restyle($('style').value);
$('print').onclick = () => invoke('print').catch(problem);

$('doc').onclick = e => {
  const a = e.target.closest('a');
  if (!a) return;
  e.preventDefault();
  const h = a.getAttribute('href');
  if (/^https?:/i.test(h)) invoke('act', { text: h }).catch(problem);
};
