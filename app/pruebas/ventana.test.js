'use strict';
// Lo que la ventana decide por su cuenta, sin ventana: todos los scripts juntos, como en la página, con un núcleo de
// mentira que contesta cuando se le dice. Se ejecuta con: node --test app/pruebas/ventana.test.js
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const UI = path.join(__dirname, '../ui');

// Un elemento que acepta cualquier cosa y recuerda lo justo para estas pruebas.
let active = null; // el que tiene el foco
let roots = new Map(); // lo que está puesto en la página
const placed = new WeakSet(); // lo que tuvo el foco estando en ella
function node(tag) {
  const plain = {
    tag,
    tagName: tag,
    focus: () => (active = self),
    closest: () => null,
    contains: x => all(self).includes(x),
    children: [],
    dataset: {},
    hidden: false,
    disabled: false,
    value: '',
    returnValue: '',
    attrs: {},
    setAttribute: (k, v) => (plain.attrs[k] = v),
    append: (...x) => plain.children.push(...x),
    prepend: (...x) => plain.children.unshift(...x),
    replaceChildren: (...x) => (plain.children = x),
    querySelector: () => null,
    querySelectorAll: () => [],
    addEventListener: (_, f) => (plain.closed = f),
  };
  const any = new Proxy(function () {}, {
    get: (_, k) => (k === Symbol.toPrimitive ? () => 0 : any),
    apply: () => any,
  });
  const self = new Proxy(plain, {
    get: (o, k) =>
      k === 'isConnected'
        ? [...roots.values()].some(r => all(r).includes(self))
        : k in o
          ? o[k]
          : k === 'firstChild'
            ? o.children[0]
            : k === 'lastChild'
              ? o.children.at(-1)
              : any,
  });
  return self;
}
const all = n => [n, ...(n?.children ?? []).flatMap(all)];
const texts = n =>
  typeof n === 'string' ? n : [n?.textContent, ...(n?.children ?? []).map(texts)].flat().join(' ');

function page(answers) {
  const ids = new Map(),
    calls = [],
    heard = {},
    clipboard = {},
    later = [];
  active = null;
  roots = ids;
  const document = {
    hidden: false,
    // Al quitar de la página lo que tiene el foco, pasa a ser de `body`.
    get activeElement() {
      if (active?.isConnected) placed.add(active);
      else if (active && placed.has(active)) active = null;
      return active ?? document.body;
    },
    documentElement: node('html'),
    body: node('body'),
    createElement: node,
    createElementNS: (_, tag) => node(tag),
    addEventListener() {},
    querySelector: () => null,
    querySelectorAll: () => [],
    getElementById: id => ids.get(id) ?? ids.set(id, node(id)).get(id),
  };
  const invoke = (name, args) =>
    new Promise((ok, fail) => {
      const call = { name, args: structuredClone(args), ok, fail };
      calls.push(call);
      if (answers[name]) ok(answers[name](call.args));
    });
  const window = {
    addEventListener() {},
    __TAURI__: {
      core: { invoke, convertFileSrc: x => x },
      event: { listen: (name, f) => (heard[name] = f) },
    },
  };
  const watcher = function () {
    return { observe() {}, unobserve() {}, disconnect() {} };
  };
  const world = vm.createContext({
    window,
    document,
    console,
    structuredClone,
    Event,
    navigator: { clipboard },
    Option: function () {
      return node('option');
    },
    ResizeObserver: watcher,
    IntersectionObserver: watcher,
    MutationObserver: watcher,
    matchMedia: () => ({ matches: false, addEventListener() {} }),
    setTimeout: f => later.push(f),
    clearTimeout() {},
    setInterval: () => 0,
    clearInterval() {},
    requestAnimationFrame: () => 0,
    addEventListener() {},
  });
  const html = fs.readFileSync(path.join(UI, 'index.html'), 'utf8');
  const list = [...html.matchAll(/<script src="(js\/[^"]+)"/g)].map(m => m[1]);
  assert.ok(list.length > 10);
  // Comparten el mismo espacio de nombres: uno repetido entre dos archivos deja la ventana en blanco.
  for (const f of list) vm.runInContext(fs.readFileSync(path.join(UI, f), 'utf8'), world, { filename: f });
  return {
    calls,
    ids,
    clipboard,
    later, // lo que espera a un temporizador: aquí el tiempo no pasa solo
    hear: (name, payload) => heard[name]({ payload }),
    run: code => vm.runInContext(code, world),
    of: name => calls.filter(c => c.name === name),
  };
}
const settle = async () => {
  for (let i = 0; i < 60; i++) await null;
};

// Una rutina con dos interruptores, y un disco que guarda lo último que se le mandó.
const control = id => ({
  id,
  label: id,
  help: '',
  kind: 'switch',
  default: 'false',
  options: [],
  personal: false,
});
function shelf(disk) {
  const routine = {
    id: 'web',
    name: 'Web',
    about: '',
    icon: '',
    repo: 'C:/web',
    folder: null,
    ports: {},
    steps: [{ kind: 'open', label: 'Abrir' }],
    finally: [],
  };
  routine.controls = [...['demo', 'otro'].map(control), { ...control('clave'), kind: 'secret' }];
  const memory = { favorite: false, stars: [], presets: [], trusted: [], last: structuredClone(disk.last) };
  return { list: [{ id: 'web', routine, error: null, memory }], history: [] };
}
async function open() {
  const disk = { last: { source: null, values: {} } };
  const p = page({ routines: () => shelf(disk), routine_runs: () => [] });
  await p.run('readShelf()');
  p.run("shown = { id: 'web', run: null }");
  // El núcleo contesta cuando la prueba quiere, y guarda en el orden en que le llega.
  p.next = async () => {
    const c = p.calls.find(
      c => ['routine_remember', 'routine_start', 'routine_secret'].includes(c.name) && !c.done,
    );
    if (!c) return false;
    c.done = true;
    // Ejecutar no guarda lo elegido: eso lo pide la ventana aparte.
    if (c.args.change?.setup) disk.last = c.args.change.setup;
    c.ok(c.name === 'routine_start' ? 'e1' : { ...shelf(disk).list[0].memory });
    await settle();
    return c.name;
  };
  p.all = async () => {
    const seen = [];
    for (let n; (n = await p.next()); ) seen.push(n);
    return seen;
  };
  p.chosen = () => JSON.parse(p.run("JSON.stringify(saved('web').memory.last)"));
  return Object.assign(p, { disk });
}
const branch = name => ({ from: 'remote', name });

test('varios cambios seguidos y ejecutar sin esperar', async () => {
  const p = await open();
  p.run("keepValue('web', 'demo', 'true')");
  p.run("keepSource('web', { from: 'remote', name: 'feat/x' })");
  p.run("keepValue('web', 'otro', 'true')");
  p.run("$('ru-go').onclick()");
  await settle();
  // De uno en uno: nada adelanta a lo anterior.
  assert.equal(p.calls.filter(c => c.name === 'routine_remember' || c.name === 'routine_start').length, 1);
  assert.deepEqual(await p.all(), [
    'routine_remember',
    'routine_remember',
    'routine_remember',
    'routine_start',
  ]);
  const want = { source: branch('feat/x'), values: { demo: 'true', otro: 'true' } };
  assert.deepEqual(p.of('routine_start')[0].args.setup, want);
  assert.deepEqual([p.disk.last, p.chosen()], [want, want]);
});

test('una respuesta que tarda no deshace lo elegido después', async () => {
  const p = await open();
  p.run("keepSource('web', { from: 'remote', name: 'una' })");
  await settle();
  p.run("keepSource('web', { from: 'remote', name: 'dos' })");
  await p.next();
  assert.deepEqual(p.chosen().source, branch('dos'));
  // Lo que cambias con la ejecución ya pedida es para la siguiente, y no se pierde.
  p.run("$('ru-go').onclick()");
  p.run("keepValue('web', 'demo', 'true')");
  await p.all();
  assert.deepEqual(p.of('routine_start')[0].args.setup, { source: branch('dos'), values: {} });
  assert.deepEqual([p.disk.last.values, p.chosen().values], [{ demo: 'true' }, { demo: 'true' }]);
  // Si no se pudo guardar, se dice, y lo que ves elegido es lo que se ejecuta.
  p.run("keepValue('web', 'otro', 'true')");
  await settle();
  const failed = p.calls.at(-1);
  failed.done = true;
  failed.fail('disco lleno');
  await settle();
  assert.match(texts(p.ids.get('answer')), /disco lleno/);
  assert.equal(p.chosen().values.otro, 'true');
});

test('leer la lista no pisa lo que se está cambiando', async () => {
  // Dos lecturas a la vez, y la primera contesta la última.
  const core = page({});
  const first = core.run('readShelf()'),
    second = core.run('readShelf()');
  await settle();
  const [a, b] = core.of('routines');
  b.ok(shelf({ last: { source: branch('nueva'), values: {} } }));
  await second;
  a.ok(shelf({ last: { source: branch('vieja'), values: {} } }));
  await first;
  assert.equal(core.run("saved('web').memory.last.source.name"), 'nueva');
  // Un cambio hecho mientras se lee.
  const slow = core.run('readShelf()');
  await settle();
  core.run("keepSource('web', { from: 'remote', name: 'elegida' })");
  core.of('routines')[2].ok(shelf({ last: { source: branch('leída'), values: {} } }));
  await slow;
  assert.equal(core.run("saved('web').memory.last.source.name"), 'elegida');
});

test('una contraseña recién escrita se guarda antes de ejecutar', async () => {
  const p = await open();
  p.run("inLine('web', () => invoke('routine_secret', { id: 'web' }))");
  p.run("$('ru-go').onclick()");
  await settle();
  assert.deepEqual(await p.all(), ['routine_secret', 'routine_start']);
});

test('un Pull Request de la lista se encuentra por número, #número o enlace', async () => {
  const pull = (number, title) => ({
    number,
    title,
    branch: 'feat/a',
    author: 'Ana',
    draft: false,
    external: false,
    updated: '2026-01-01',
    url: '',
  });
  const p = page({
    routines: () => shelf({ last: { source: null, values: {} } }),
    routine_versions: () => ({ slug: 'ejemplo/web', branches: [], main: 'main', fetched: null }),
    routine_pulls: () => [pull(123, 'Otra cosa'), pull(23, 'Nueva vista')],
    routine_pull: ({ text }) => (/(\d+)$/.exec(text) ? Number(/(\d+)$/.exec(text)[1]) : null),
  });
  await p.run('readShelf()');
  p.run("chooseVersion('web')");
  await settle();
  const [, search, tabs, list] = p.ids.get('versions').children;
  const rows = async text => {
    search.value = text;
    search.oninput();
    await settle();
    return list.children.filter(c => c.className === 'version-row').map(texts);
  };
  for (const tab of [1, 0]) {
    tabs.children[tab].onclick();
    await settle();
    for (const text of ['23', '#23', 'https://github.com/ejemplo/web/pull/23']) {
      const found = await rows(text);
      assert.match(found[0], /#23 Nueva vista/, `${text}: ${found}`);
      assert.equal(found.filter(r => r.includes('Nueva vista')).length, 1);
    }
    // Uno que no está abierto también se puede elegir.
    assert.match((await rows('https://github.com/ejemplo/web/pull/7'))[0], /Pull Request 7/);
  }
  assert.equal((await rows('nueva')).length, 1);
});

test('una ruta con llaves se escribe tal cual en un campo con marcadores', () => {
  assert.equal(page({}).run("literal('C:/{hoy}/x')"), 'C:/{{hoy}}/x');
});

test('si una contraseña no se pudo guardar o quitar, no se ejecuta con la de antes', async () => {
  for (const value of ['nueva', null]) {
    const p = await open();
    p.run(
      "field = optionField('web', { kind: 'secret', id: 'clave', label: 'Clave' }, '', () => {}); field.children[1].children",
    );
    const [input, undo, drop] = p.run('field.children[1].children');
    // Ya había una guardada.
    p.of('routine_secrets')[0].ok(['clave']);
    await settle();
    const change = () => {
      if (value === null) return drop.onclick();
      input.value = value;
      input.onchange();
    };
    const fail = async () => {
      const call = p.of('routine_secret').at(-1);
      call.done = true;
      call.fail('El almacén no contesta');
      await settle();
    };
    change();
    p.run("$('ru-go').onclick()");
    await settle();
    await fail();
    // La ejecución que contaba con ella no sale, y se explica.
    assert.equal(p.of('routine_start').length, 0);
    assert.match(texts(p.ids.get('answer')), /No la ejecuté.*contraseña.*El almacén no contesta/);
    assert.match(input.placeholder, value ? /No se guardó/ : /No se pudo quitar/);
    assert.deepEqual([undo.hidden, drop.hidden], [false, true]);
    if (value) assert.equal(input.value, value);

    // Volver a pulsar lo intenta otra vez. Mientras siga fallando, tampoco.
    p.run("$('ru-go').onclick()");
    await settle();
    await fail();
    assert.deepEqual([p.of('routine_secret').length, p.of('routine_start').length], [2, 0]);
    assert.match(texts(p.ids.get('answer')), /No la ejecuté/);
    p.run("$('ru-go').onclick()");
    await settle();
    assert.deepEqual(await p.all(), ['routine_secret', 'routine_start']);
    assert.deepEqual(
      p.of('routine_secret').map(c => c.args.value),
      [value, value, value],
    );
    // Ya no es verdad, así que el aviso se va.
    assert.equal(p.ids.get('answer').children.length, 0);
  }
});

test('arrepentirse de una contraseña que no se guardó deja usar la anterior', async () => {
  const p = await open();
  p.run("field = optionField('web', { kind: 'secret', id: 'clave', label: 'Clave' }, '', () => {})");
  const [input] = p.run('field.children[1].children');
  input.value = 'nueva';
  input.onchange();
  await settle();
  const call = p.of('routine_secret')[0];
  call.done = true;
  call.fail('no');
  await settle();
  input.value = '';
  input.onchange();
  p.run("$('ru-go').onclick()");
  await settle();
  assert.deepEqual(await p.all(), ['routine_start']);
  // Y otra escrita después reemplaza a la que falló.
  input.value = 'buena';
  input.onchange();
  await settle();
  assert.equal(p.of('routine_secret').at(-1).args.value, 'buena');
});

test('si te arrepientes cuando ya se guardaba, no se ejecuta con la nueva sin decirlo', async () => {
  const p = await open();
  p.run("field = optionField('web', { kind: 'secret', id: 'clave', label: 'Clave' }, '', () => {})");
  const [input] = p.run('field.children[1].children');
  const write = value => {
    input.value = value;
    input.onchange();
  };
  // Aún no se había enviado: no llega a salir.
  p.run("inLine('web', () => invoke('routine_remember', {}))");
  write('una');
  write('');
  await settle();
  await p.all();
  assert.equal(p.of('routine_secret').length, 0);
  // Ya estaba saliendo.
  write('otra');
  await settle();
  write('');
  p.run("$('ru-go').onclick()");
  await settle();
  await p.all();
  assert.equal(p.of('routine_start').length, 0);
  assert.match(texts(p.ids.get('answer')), /ahora vale la nueva/);
  p.run("$('ru-go').onclick()");
  await settle();
  await p.all();
  assert.equal(p.of('routine_start').length, 1);
});

test('dejarla como estaba durante el reintento tampoco ejecuta con la nueva', async () => {
  const p = await open();
  p.run("field = optionField('web', { kind: 'secret', id: 'clave', label: 'Clave' }, '', () => {})");
  const [input, undo] = p.run('field.children[1].children');
  input.value = 'nueva';
  input.onchange();
  await settle();
  const first = p.of('routine_secret')[0];
  first.done = true;
  first.fail('no');
  await settle();
  p.run("$('ru-go').onclick()");
  await settle();
  undo.onclick();
  await p.all();
  assert.deepEqual([p.of('routine_secret').length, p.of('routine_start').length], [2, 0]);
  assert.match(texts(p.ids.get('answer')), /No la ejecuté.*ahora vale la nueva/);
});

test('lo que falló al quitar una contraseña se puede deshacer', async () => {
  const p = await open();
  p.run("field = optionField('web', { kind: 'secret', id: 'clave', label: 'Clave' }, '', () => {})");
  const [input, undo, drop] = p.run('field.children[1].children');
  p.of('routine_secrets')[0].ok(['clave']);
  await settle();
  const fail = async call => {
    call.done = true;
    call.fail('no');
    await settle();
  };
  drop.onclick();
  await settle();
  await fail(p.of('routine_secret')[0]);
  undo.onclick();
  p.of('routine_secrets').at(-1).ok(['clave']);
  await settle();
  assert.deepEqual([undo.hidden, input.placeholder], [true, 'Guardado en tu sistema']);

  // Y si te arrepientes mientras se guardaba, que falle después ya no importa.
  input.value = 'nueva';
  input.onchange();
  await settle();
  input.value = '';
  input.onchange();
  await fail(p.of('routine_secret')[1]);
  p.run("$('ru-go').onclick()");
  await p.all();
  assert.deepEqual([p.of('routine_secret').length, p.of('routine_start').length], [2, 1]);
});

test('una plantilla con avisos no dice que no encontró nada tuyo', () => {
  const said = (taken, notes) =>
    page({})
      .run('(taken, notes) => packed({ taken, notes, text: "" }, false, () => {})')(taken, notes)
      .map(texts)
      .join(' ');
  assert.match(said([], []), /No reconocí/);
  assert.doesNotMatch(said([], ['Todavía dice «ana»']), /No reconocí/);
  const kept = {
    kind: 'texto',
    was: 'Ana',
    name: 'Cliente',
    places: ['Opción'],
    can_keep: false,
    kept: true,
  };
  assert.match(said([kept], []), /Se queda en el archivo/);
});

// --- El editor ---

// El editor de una rutina ya guardada, con esa forma además de lo que siempre tiene.
async function edit(extra, core = {}) {
  const routine = { ...shelf({ last: {} }).list[0].routine, repo: null, controls: [], ...extra };
  const p = page({
    routines: () => shelf({ last: { source: null, values: {} } }),
    routine_runs: () => [],
    routine_secrets: () => [],
    routine_save: () => 'web',
    ...core,
  });
  p.run('paintDraft = () => {}');
  await p.run('editRoutine')(routine);
  p.ids.get('ru-text').hidden = true;
  p.save = async () => {
    p.ids.get('ru-save').onclick();
    await settle();
    return p.of('routine_save').at(-1)?.args;
  };
  // Escribir en un campo y salir de él.
  p.type = (input, value) => {
    input.value = value;
    input.oninput?.();
    input.onchange?.();
  };
  p.option = i => p.run(`optionEditor(draft.controls[${i}], ${i})`);
  p.json = code => JSON.parse(p.run(`JSON.stringify(${code})`));
  return p;
}
const field = (box, name) => all(box).find(x => x.tag === 'label' && texts(x.children[0]).startsWith(name));
const run = extra => ({ kind: 'run', label: 'Uno', cmd: ['node'], ...extra });

test('cambiar el texto de una opción guardada no le cambia el nombre', async () => {
  const p = await edit({ controls: [{ ...control('clave'), kind: 'secret', label: 'Clave' }] });
  const label = () => p.option(0).children[0].children[0];
  p.type(label(), 'Clave local');
  assert.deepEqual(p.json('[draft.controls[0].id, draft.controls[0].label]'), ['clave', 'Clave local']);
  assert.deepEqual((await p.save()).renamed, {});
  // La que se acaba de añadir se llama como su texto, hasta que le pongas nombre tú.
  p.run('draft = blank(); had = new Map(); o = newOption(); unnamed.add(o); draft.controls.push(o)');
  for (const [text, id] of [
    ['Año', 'ano'],
    ['Año de inicio', 'ano_de_inicio'],
    ['2024', 'opcion_2024'],
    ['Home', 'home_2'],
  ]) {
    p.type(label(), text);
    assert.equal(p.run('draft.controls[0].id'), id);
  }
  p.type(field(p.option(0), 'Nombre dentro').children[1], 'propio');
  p.type(label(), 'Otra cosa');
  assert.equal(p.run('draft.controls[0].id'), 'propio');
});

test('al guardar se dice qué fue de cada opción', async () => {
  const named = ids => ids.map(id => ({ ...control(id), label: id }));
  const p = await edit({ controls: named(['a', 'b', 'c']) });
  const rename = (i, id) => p.type(field(p.option(i), 'Nombre dentro').children[1], id);
  // Dos que se cambian el nombre, y otra que ocupa el de una que quitaste.
  rename(0, 'x');
  rename(1, 'a');
  rename(0, 'b');
  p.run("draft.controls.splice(2, 1); draft.controls.push({ ...newOption(), id: 'c', label: 'c' })");
  assert.deepEqual((await p.save()).renamed, { a: 'b', b: 'a', c: '' });

  // Pasar por el texto no hace olvidar cuál es cuál.
  const q = await edit(
    { controls: named(['a', 'b']) },
    { routine_text: () => 'antes', routine_parse: ({ text }) => [JSON.parse(text), ['aviso']] },
  );
  q.type(field(q.option(0), 'Nombre dentro').children[1], 'nueva');
  q.ids.get('ru-text').hidden = false;
  q.ids.get('ru-text').value = JSON.stringify({ name: 'Web', steps: [], controls: named(['nueva', 'z']) });
  const sent = await q.save();
  assert.deepEqual([sent.renamed, sent.routine.id], [{ a: 'nueva' }, 'web']);
  assert.match(texts(q.ids.get('answer')), /aviso/);
});

test('guardar no borra una contraseña sin preguntar', async () => {
  const p = await edit(
    { controls: [{ ...control('clave'), kind: 'secret', label: 'Clave' }] },
    { routine_secrets: () => ['clave'] },
  );
  p.run('asked = []; ask = async (title, body) => (asked.push(body), false)');
  assert.ok(await p.save()); // sigue ahí: no hay nada que preguntar
  p.run("draft = whole({ name: 'Web', id: 'web', steps: [] })");
  await p.save();
  assert.equal(p.of('routine_save').length, 1);
  assert.match(p.run('asked').flat().map(texts).join(), /«Clave»/);
  p.run('ask = async () => true');
  await p.save();
  assert.equal(p.of('routine_save').length, 2);
});

test('renombrar una opción solo cambia lo que habla de ella', async () => {
  const p = await edit({
    controls: [{ ...control('cliente'), kind: 'text', label: 'Cliente' }],
    steps: [
      run({
        label: 'Avisar a {cliente}',
        cmd: ['programa', '{cliente}', '{{cliente}}', '{{{cliente}}}', '%MAESTRO_CLIENTE%', '{"cliente":1}'],
        script:
          'echo $env:MAESTRO_CLIENTE $env:maestro_cliente $env:MAESTRO_CLIENTE_2 {cliente} maestro_cliente',
        env: { cliente: '{cliente}' },
        inputs: ['{cliente}.lock'],
        when: [{ control: 'cliente', is: '{cliente}' }],
      }),
    ],
    finally: [{ kind: 'copy', label: 'Copia', from: '{cliente}/a', to: '{{cliente}}/{cliente}' }],
  });
  p.type(field(p.option(0), 'Nombre dentro').children[1], 'equipo');
  const [step, end] = p.json('[draft.steps[0], draft.finally[0]]');
  assert.deepEqual(step.cmd, [
    'programa',
    '{equipo}',
    '{{cliente}}',
    '{{{equipo}}}',
    '%MAESTRO_EQUIPO%',
    '{"cliente":1}',
  ]);
  // En minúsculas solo es la variable donde se ve que se lee del sistema: si no, puede ser un archivo o algo del script.
  assert.equal(
    step.script,
    'echo $env:MAESTRO_EQUIPO $env:MAESTRO_EQUIPO $env:MAESTRO_CLIENTE_2 {cliente} maestro_cliente',
  );
  const code = text => {
    p.run('t => (draft.steps[0].script = t)')(text);
    p.run("rename('equipo', 'cliente')");
    return p.run('draft.steps[0].script');
  };
  const own =
    'let maestro_equipo = 1; if (!maestro_equipo) x(`${maestro_equipo}`, "$maestro_equipo", 7 %maestro_equipo)';
  assert.equal(code(own), own);
  for (const [a, z] of [
    ['process.env.', ''],
    ['os.environ["', '"]'],
    ["getenv('", "')"],
    ['Env:\\', ''],
    ['if defined ', ''],
    ['%', '%'],
    ['!', '!'],
    ['', ''],
  ])
    assert.equal(code(`${a}${a ? 'maestro_equipo' : 'MAESTRO_EQUIPO'}${z}`), `${a}MAESTRO_CLIENTE${z}`);
  assert.deepEqual(
    [step.label, step.env, step.inputs, step.when],
    [
      'Avisar a {cliente}',
      { cliente: '{equipo}' },
      ['{cliente}.lock'],
      [{ control: 'equipo', is: '{cliente}' }],
    ],
  );
  assert.deepEqual([end.from, end.to], ['{equipo}/a', '{{cliente}}/{equipo}']);
});

test('quitar una opción no convierte lo que dependía de ella en algo que se hace siempre', async () => {
  const when = [{ control: 'borrar', is: 'true' }];
  const p = await edit({
    controls: [{ ...control('borrar'), label: 'Borrar la base' }],
    steps: [run({ label: 'Borrar los datos', when })],
  });
  const quit = all(p.option(0)).find(x => x.tag === 'button' && x.textContent === '×');
  quit.onclick();
  assert.deepEqual(p.json('[draft.controls, draft.steps[0].when]'), [[], when]);
  assert.match(p.ids.get('ru-say').textContent, /«Borrar la base».*«Borrar los datos»/);
  assert.ok(field(p.run('stepEditor(draft.steps[0], 0, draft.steps)'), 'Cuándo'));
});

test('lo que no cabe en una línea del formulario no se pierde al tocarlo', async () => {
  const p = await edit({
    controls: [
      {
        ...control('entorno'),
        kind: 'choice',
        options: [
          { value: '--env=dev', label: 'Pruebas' },
          { value: 'a=b', label: 'a=b' },
          { value: 'x', label: 'x' },
        ],
      },
    ],
    steps: [
      run({ env: { CERT: 'BEGIN\nabc=\nEND', MODO: 'a' } }),
      run({ env: { URL: 'http://x/?a=b', VACIA: '' } }),
    ],
  });
  const list = field(p.option(0), 'Qué se puede elegir').children[1];
  assert.equal(list.readOnly, false);
  list.value += '\nprod=Producción\nsuelta';
  list.oninput();
  assert.deepEqual(
    p.json('draft.controls[0].options').map(o => [o.value, o.label]),
    [
      ['--env=dev', 'Pruebas'],
      ['a=b', 'a=b'],
      ['x', 'x'],
      ['prod', 'Producción'],
      ['suelta', 'suelta'],
    ],
  );
  const env = i => field(p.run(`stepEditor(draft.steps[${i}], ${i}, draft.steps)`), 'Variables de entorno');
  assert.equal(env(0).children[1].readOnly, true);
  assert.match(texts(env(0)), /Ver como texto/);
  const free = env(1).children[1];
  assert.equal(free.readOnly, false);
  free.value += '\nOTRA=c';
  free.oninput();
  assert.deepEqual(p.json('draft.steps[1].env'), { URL: 'http://x/?a=b', VACIA: '', OTRA: 'c' });
});

// --- Revisar, eliminar y cerrar ---

const arrival = extra => ({
  routine: { ...shelf({ last: {} }).list[0].routine, id: '' },
  memory: { favorite: true, last: { source: null, values: {} }, stars: [], presets: [], trusted: [] },
  needs: [],
  twins: [],
  free: 'Web',
  missing: [],
  notes: [],
  problem: null,
  ...extra,
});

test('abrir en el editor lo que llegó conserva lo elegido al revisarlo', async () => {
  const twin = (id, place) => ({ id, name: 'Web', about: 'La mía.', place, same: false });
  for (const replace of ['web', null]) {
    const p = page({
      routines: () => shelf({ last: { source: null, values: {} } }),
      routine_runs: () => [],
      routine_settle: ({ reviewed }) => [reviewed.routine, reviewed.memory],
      routine_receive: () => 'web',
    });
    await p.run('readShelf()');
    p.run('paintDraft = () => {}');
    p.run('review')(arrival({ twins: [twin('web', 'C:/uno'), twin('web-2', 'C:/dos')], free: 'Web (2)' }));
    await settle();
    // Con dos que se llaman igual se ve cuál es cuál, y ninguna sale elegida.
    const said = texts(p.ids.get('rv-body'));
    assert.match(said, /Ya tienes 2.*La mía\. C:\/uno.*La mía\. C:\/dos/);
    p.run(`reviewing.replace = ${JSON.stringify(replace)}`);
    p.ids.get('rv-edit').onclick();
    await settle();
    assert.equal(p.run('changed()'), true); // no está en ningún sitio: dejarla se pregunta
    assert.equal(p.run('draft.name'), replace ? 'Web' : 'Web (2)');
    p.ids.get('ru-text').hidden = true;
    p.ids.get('ru-save').onclick();
    await settle();
    const [call] = p.of('routine_receive');
    assert.deepEqual([call.args.replace, call.args.reviewed.memory.favorite], [replace, true]);
    assert.equal(p.of('routine_save').length, 0);
  }
});

test('una revisión a medias se puede seguir', async () => {
  const p = page({
    routines: () => shelf({ last: { source: null, values: {} } }),
    routine_runs: () => [],
  });
  p.run('review')(arrival());
  await settle();
  p.ids.get('go-rutinas').onclick();
  await settle();
  assert.equal(p.ids.get('ru-draft').hidden, false);
  assert.match(texts(p.ids.get('ru-draft')), /Dejaste a medias «Web»/);
});

test('eliminar una rutina que tenías a medias deja guardarla como nueva', async () => {
  const p = await edit({}, { routine_delete: () => null });
  p.run("draft.about = 'media hora de cambios'; ask = async () => true");
  p.run("removeRoutine('web', 'Web')");
  await settle();
  const sent = await p.save();
  assert.deepEqual([sent.routine.id, sent.renamed], ['', {}]);
});

test('una rutina que no vale se puede corregir, no solo eliminar', async () => {
  const draft = { ...shelf({ last: {} }).list[0].routine, name: 'Vieja' };
  const bad = { id: 'web', name: 'Vieja', routine: null, error: 'No vale', memory: {} };
  const buttons = s =>
    all(page({}).run('routineCard')(s))
      .filter(x => x.tag === 'button')
      .map(b => b.textContent);
  assert.deepEqual(buttons({ ...bad, draft }), ['Editar', 'Eliminar']);
  assert.deepEqual(buttons({ ...bad, draft: null }), ['Eliminar']);
});

// --- Elegir versión y escribir en la bandeja ---

const tip = when => ({ sha: String(when).repeat(40).slice(0, 40), when, subject: 'x', author: 'Ana' });
async function picker(core = {}) {
  const info = {
    slug: 'ejemplo/web',
    main: 'main',
    fetched: null,
    branches: ['feat/main-menu', 'Main', 'main'].map((name, i) => ({ name, remote: tip(3 - i) })),
  };
  const p = page({
    routines: () => shelf({ last: { source: null, values: {} } }),
    routine_versions: () => info,
    ...core,
  });
  await p.run('readShelf()');
  p.run("chooseVersion('web')");
  const dialog = p.ids.get('versions');
  const [, search, tabs, list] = dialog.children;
  p.chosen = [];
  dialog.close = v => p.chosen.push(v && JSON.parse(v));
  list.querySelector = () => {
    const b = list.children.find(c => c.className === 'version-row')?.children[0];
    if (b) b.click = () => b.onclick();
    return b;
  };
  p.write = text => {
    search.value = text;
    search.oninput();
  };
  p.enter = more => search.onkeydown({ key: 'Enter', preventDefault() {}, ...more });
  // Contesta la consulta más antigua sin contestar.
  p.answer = async (name, value) => {
    const call = p.of(name).find(c => !c.done);
    call.done = true;
    call.ok(value);
    await settle();
  };
  await settle();
  return Object.assign(p, { tabs, list });
}

test('Enter confirma lo que hay escrito, no la lista de antes', async () => {
  const p = await picker();
  p.write('#23');
  p.enter();
  assert.deepEqual(p.chosen, []);
  await p.answer('routine_pull', 23);
  assert.deepEqual(p.chosen, [{ from: 'pull', number: 23 }]);

  // Si sigues escribiendo, ese Enter ya no vale.
  const q = await picker();
  q.write('#23');
  q.enter();
  q.write('#234');
  await q.answer('routine_pull', 23);
  await q.answer('routine_pull', 234);
  assert.deepEqual(q.chosen, []);
  q.enter();
  assert.deepEqual(q.chosen, [{ from: 'pull', number: 234 }]);

  // Con las ramas todavía sin leer, espera a que lleguen. Si no hay ninguna, no se queda esperando.
  const slow = await picker({ routine_versions: null, routine_pull: () => null });
  slow.write('main');
  await settle();
  slow.enter();
  assert.deepEqual(slow.chosen, []);
  await slow.answer('routine_versions', { main: 'main', branches: [{ name: 'main', remote: tip(1) }] });
  assert.deepEqual(slow.chosen, [branch('main')]);
  const none = await picker({ routine_pull: () => null });
  none.write('nada');
  await settle();
  none.enter();
  none.write('main');
  await settle();
  assert.deepEqual(none.chosen, []);
});

test('la rama que se llama justo así va antes que las que se parecen', async () => {
  const pull = { number: 41, title: 'Arregla main', branch: 'x', author: 'otra', external: true };
  const p = await picker({
    routine_pull: () => null,
    routine_pulls: () => [{ ...pull, updated: '2026-01-01' }],
  });
  p.enter({ repeat: true }); // la tecla con la que se abrió, y sin buscar nada
  p.enter();
  assert.deepEqual(p.chosen, []);
  p.tabs.children[1].onclick();
  await settle();
  p.tabs.children[0].onclick();
  for (const name of ['main', 'Main']) {
    p.write(name);
    await settle();
    p.enter();
    assert.deepEqual(p.chosen.pop(), branch(name));
    // Cada una, una sola vez.
    assert.equal(p.list.children.filter(c => c.className === 'version-row').length, 4);
  }
});

test('dos Enter en la bandeja no ejecutan lo de la respuesta anterior', async () => {
  const p = page({});
  const ran = p.run('ran = []; VIEWS.rutina = id => ran.push(id); ran');
  const q = p.ids.get('q'),
    enter = () => p.ids.get('tray').onsubmit({ preventDefault() {} });
  const say = async id => {
    const call = p.of('think').find(c => !c.done);
    call.done = true;
    call.ok({ title: '', body: id, action: 'Ejecutar', view: 'rutina', path: id });
    await settle();
  };
  q.value = 'rutina ensayo';
  q.oninput();
  await say('ensayo');
  q.value = 'rutina ensayo final';
  q.oninput();
  enter();
  enter();
  while (p.of('think').some(c => !c.done)) await say('ensayo-final');
  assert.deepEqual([...ran], ['ensayo-final']);
});

// --- Lo que termina antes de que nadie mire ---

const past = extra => ({
  routine: 'web',
  name: 'Web',
  icon: '',
  state: 'failed',
  started: 100,
  ended: 100,
  version: null,
  setup: { source: null, values: {} },
  chosen: [],
  steps: [
    { label: 'Abrir', kind: 'open', state: 'failed', detail: '', started: 100, ended: 100, last: false },
  ],
  notes: [],
  links: [],
  problem: 'No hay programa',
  can_clean: false,
  ...extra,
});

test('lo que acaba antes de la primera mirada se cuenta igual', async () => {
  const over = [];
  const runs = [];
  const p = page({
    routines: () => ({ ...shelf({ last: { source: null, values: {} } }), history: [...over] }),
    routine_runs: () => [...runs],
    routine_start: () => {
      over.unshift(past({ id: `e${over.length + 1}` }));
      return over[0].id;
    },
  });
  await p.run('readShelf()');
  p.run("$('rutinas').hidden = false; $('rutina').hidden = true");
  const go = p.run("routineCard(saved('web'))").children.at(-1).children[1];
  await go.onclick();
  assert.match(p.run("lastWords(saved('web'))"), /^Falló/);
  assert.equal(p.run("unseen.has('e1')"), true);
  assert.match(texts(p.run("rows.get('e1')")), /No hay programa/);
  // Un doble clic no la lanza dos veces, y «Reintentar» sí, aunque sea enseguida.
  await go.onclick();
  assert.equal(p.of('routine_start').length, 1);
  p.run('restart(shelf.history[0])');
  p.run('restart(shelf.history[0])');
  await settle();
  assert.equal(p.of('routine_start').length, 2);
  assert.equal(p.run('sent.size'), 0);
});

test('pulsar otra vez mientras se guarda una contraseña no la ejecuta dos veces', async () => {
  const p = await open();
  p.run('now = 1.8e12; Date.now = () => now');
  p.run("inLine('web', () => invoke('routine_secret', { id: 'web' }))");
  p.run("$('ru-go').onclick(); now += 5000; $('ru-go').onclick()");
  await settle();
  assert.deepEqual(await p.all(), ['routine_secret', 'routine_start']);
});

test('lo que quedó por recoger se ve en la tarjeta, en la lista y por dentro', async () => {
  const p = page({ routines: () => shelf({ last: { source: null, values: {} } }) });
  await p.run('readShelf()');
  const see = v => {
    p.run('v => (shelf.history = [v])')(v);
    return [
      p.run("lastWords(saved('web'))"),
      p.run('whatNow')(v),
      texts(p.run('pastRow')(v)),
      Array.from(p.run('actions')(v), b => b.textContent),
      p.run('SAID')[v.state],
    ];
  };
  const [card, line, row, acts, title] = see(
    past({ id: 'e1', state: 'unfinished', problem: null, can_clean: true }),
  );
  assert.match(card, /^Sin recoger/);
  for (const text of [line, row, title]) assert.match(text, /quedó algo por recoger/i);
  assert.deepEqual(acts, ['Recoger lo que quedó', 'Volver a ejecutar', 'Descartar']);
  // Que fallara no tapa que falta recogerlo, ni al revés.
  const bad = see(past({ id: 'e2', can_clean: true }));
  assert.match(bad[0], /^Falló, sin recoger/);
  assert.match(bad[1], /Quedó algo por recoger · No hay programa/);
  assert.match(bad[2], /No se pudo completar · quedó algo por recoger/);
  assert.match(see(past({ id: 'e3', state: 'done' }))[0], /^Terminó bien/);
  assert.deepEqual(see(past({ id: 'e4' }))[3], ['Reintentar']);
});

test('el campo de una contraseña dice la verdad aunque se repinte mientras se guarda', async () => {
  for (const fails of [false, true]) {
    const p = await open();
    const make = () => {
      const f = p.run("optionField('web', { kind: 'secret', id: 'clave', label: 'Clave' }, '', () => {})");
      return f.children[1].children;
    };
    const there = async ids => {
      for (const c of p.of('routine_secrets').filter(c => !c.done)) {
        c.done = true;
        c.ok(ids);
      }
      await settle();
    };
    const [old] = make();
    await there(fails ? ['clave'] : []);
    old.value = 'nueva';
    old.onchange();
    await settle();
    const [seen, undo, drop] = make();
    await there(fails ? ['clave'] : []);
    const call = p.of('routine_secret')[0];
    call.done = true;
    fails ? call.fail('El almacén no contesta') : call.ok();
    await settle();
    await there(['clave']);
    assert.match(seen.placeholder, fails ? /No se guardó/ : /Guardado en tu sistema/);
    assert.deepEqual([undo.hidden, drop.hidden], [!fails, fails]);
  }
});

const name = box => field(box, 'Nombre dentro').children[1];
const remove = box =>
  all(box)
    .find(x => x.tag === 'button' && x.textContent === '×')
    .onclick();

test('un nombre que no sirve de marcador no deja marcadores sueltos', async () => {
  const wrong = [
    ['Equipo', 'equipo'],
    ['mi equipo', 'mi_equipo'],
    ['Opción', 'opcion'],
    ['2024', 'opcion_2024'],
    ['2fa', '2fa'],
  ];
  for (const [typed, id] of wrong) {
    const p = await edit({
      controls: [{ ...control('cliente'), kind: 'text', label: 'Cliente' }],
      steps: [run({ cmd: ['programa', '{cliente}'], when: [{ control: 'cliente', is: 'a' }] })],
    });
    p.type(name(p.option(0)), typed);
    const now = () => p.json('[draft.controls[0].id, draft.steps[0].cmd[1], draft.steps[0].when[0].control]');
    assert.deepEqual(now(), [id, `{${id}}`, id]);
    p.type(name(p.option(0)), 'otro_nombre');
    assert.deepEqual(now(), ['otro_nombre', '{otro_nombre}', 'otro_nombre']);
  }
  // Uno que ya venía mal escrito en un texto también se corrige entero.
  const p = await edit({
    controls: [{ ...control('Destino'), kind: 'folder', label: 'Destino' }],
    steps: [{ kind: 'copy', label: 'Copiar', from: 'a', to: '{Destino}/a' }],
  });
  p.type(name(p.option(0)), 'destino');
  assert.equal(p.json('draft.steps[0].to'), '{destino}/a');
});

test('una opción que choca con algo de Maestro se puede renombrar', async () => {
  const cases = [
    ['home', {}],
    ['puerto_web', { web: 5173 }],
  ];
  for (const [id, ports] of cases) {
    const p = await edit({
      ports,
      controls: [{ ...control(id), label: 'La mía' }],
      steps: [
        run({
          cmd: ['programa', `{${id}}`],
          script: `echo $env:MAESTRO_${id.toUpperCase()}`,
          when: [{ control: id, is: 'true' }],
        }),
      ],
    });
    p.type(name(p.option(0)), 'casa');
    const [step] = p.json('draft.steps');
    assert.deepEqual([step.cmd[1], step.when[0].control], ['{casa}', 'casa']);
    // Esa variable ya era la de Maestro, no la de la opción.
    assert.equal(step.script, `echo $env:MAESTRO_${id.toUpperCase()}`);
  }
});

test('pasar por el texto no le da a una opción nueva lo de una que quitaste', async () => {
  const secret = { ...control('token'), kind: 'secret', label: 'Token' };
  const p = await edit(
    { controls: [secret], steps: [run({ env: { T: '{token}' } })] },
    {
      routine_secrets: () => ['token'],
      routine_text: ({ routine }) => JSON.stringify(routine),
      routine_parse: ({ text }) => [JSON.parse(text), []],
    },
  );
  p.run('ask = async () => true');
  remove(p.option(0));
  p.run("o = newOption(); unnamed.add(o); o.kind = 'secret'; draft.controls.push(o)");
  p.type(p.option(0).children[0].children[0], 'Token');
  await p.ids.get('ru-swap').onclick();
  await settle();
  const text = p.ids.get('ru-text');
  assert.equal(text.hidden, false);
  text.value = text.value.replace('"about":""', '"about":"otra cosa"');
  await p.ids.get('ru-swap').onclick();
  await settle();
  assert.deepEqual((await p.save()).renamed, { token: '' });
});

test('una contraseña sin guardar sigue siendo de su opción al renombrarla', async () => {
  const secret = () => ({ ...control('clave'), kind: 'secret', label: 'Clave' });
  const p = await edit({ controls: [secret()], steps: [run({ env: { T: '{clave}' } })] });
  p.run("apart('web', 'clave', { value: 'nueva' })");
  p.type(name(p.option(0)), 'clave_local');
  await p.save();
  assert.deepEqual(p.json("[...unsaved.get('web').keys()]"), ['clave_local']);
  // Si la quitas, ya no hay nada que guardar.
  const q = await edit({ controls: [secret()] });
  q.run("apart('web', 'clave', { value: 'nueva' }); ask = async () => true");
  remove(q.option(0));
  await q.save();
  assert.equal(q.run("unsaved.get('web')?.size ?? 0"), 0);
});

// Una que llegó y se abre en el editor sin guardarla antes.
async function received(extra, core = {}) {
  const p = page({
    routines: () => shelf({ last: { source: null, values: {} } }),
    routine_runs: () => [],
    routine_settle: ({ reviewed }) => [reviewed.routine, reviewed.memory],
    routine_receive: () => 'web',
    ...core,
  });
  await p.run('readShelf()');
  p.run('paintDraft = () => {}; asked = []; ask = async title => (asked.push(title), true)');
  p.run('review')(arrival(extra));
  await settle();
  p.save = async () => {
    p.ids.get('ru-text').hidden = true;
    p.ids.get('ru-save').onclick();
    await settle();
    return p.of('routine_receive').at(-1)?.args;
  };
  return p;
}

test('lo que se cambia en el editor de una que llegó va con lo que recordaba', async () => {
  const values = { borrar: 'false' };
  const memory = { favorite: false, stars: [], trusted: [], presets: [], last: { source: null, values } };
  const routine = { ...arrival().routine, controls: [{ ...control('borrar'), label: 'Borrar' }] };
  const p = await received(
    { routine, memory },
    // Lo contestado en la revisión ya viene puesto en lo que se recuerda.
    { routine_settle: ({ reviewed }) => [reviewed.routine, { ...reviewed.memory, favorite: true }] },
  );
  p.ids.get('rv-edit').onclick();
  // Otra pulsación preguntaría si quieres dejar lo que se está abriendo.
  assert.equal(p.ids.get('rv-edit').disabled, true);
  await settle();
  p.type = (i, v) => ((i.value = v), i.onchange());
  p.type(name(p.run('optionEditor(draft.controls[0], 0)')), 'vaciar');
  const { reviewed } = await p.save();
  assert.deepEqual([reviewed.renamed, reviewed.memory.favorite], [{ borrar: 'vaciar' }, true]);
});

test('eliminar la que se iba a reemplazar no deja lo que llegó sin salida', async () => {
  const twins = [{ id: 'web', name: 'Web', about: 'La mía.', place: 'C:/uno', same: false }];
  const p = await received({ twins, free: 'Web (2)' }, { routine_delete: () => null });
  p.run("reviewing.replace = 'web'");
  p.ids.get('rv-edit').onclick();
  await settle();
  p.run("removeRoutine('web', 'Web')");
  await settle();
  assert.equal((await p.save()).replace, null);
  // Todavía en la revisión, deja de ofrecerse.
  const q = await received({ twins, free: 'Web (2)' }, { routine_delete: () => null });
  assert.match(texts(q.ids.get('rv-body')), /Reemplazar la mía/);
  q.run("reviewing.replace = 'web'; removeRoutine('web', 'Web')");
  await settle();
  assert.deepEqual(q.run('[reviewing.replace, reviewing.arrival.twins.length].join()'), ',0');
  assert.doesNotMatch(texts(q.ids.get('rv-body')), /Reemplazar la mía/);
  assert.doesNotMatch(texts(q.ids.get('rv-body')), /La mía/);
});

test('importar otra no tira sin preguntar la que estabas revisando', async () => {
  const named = n => ({ routine: { ...arrival().routine, name: n } });
  const p = await received(named('Primera'));
  p.run("reviewing.answers.x = 'C:/elegida'; ask = async title => (asked.push(title), false)");
  p.run('review')(arrival(named('Segunda')));
  await settle();
  assert.equal(p.run('asked.length'), 1);
  assert.equal(p.run("reviewing.arrival.routine.name + ' ' + reviewing.answers.x"), 'Primera C:/elegida');
  p.run('ask = async () => true');
  p.run('review')(arrival(named('Segunda')));
  await settle();
  assert.equal(p.run('reviewing.arrival.routine.name'), 'Segunda');
});

test('deshacer en el texto un cambio de nombre deja la opción como estaba', async () => {
  let fails = true;
  const controls = [
    { ...control('borrar'), default: 'true' },
    { ...control('token'), kind: 'secret' },
  ];
  const p = await edit(
    { controls },
    {
      routine_secrets: () => ['token'],
      routine_text: ({ routine }) => JSON.stringify(routine),
      routine_parse: ({ text }) => [JSON.parse(text), []],
      routine_save: () => (fails ? Promise.reject('no conozco {borrar}') : 'web'),
    },
  );
  p.run('asked = []; ask = async title => (asked.push(title), true)');
  await p.ids.get('ru-swap').onclick();
  await settle();
  const text = p.ids.get('ru-text'),
    first = text.value;
  text.value = first.replaceAll('"id":"borrar"', '"id":"vaciar"').replaceAll('"id":"token"', '"id":"clave"');
  await p.save();
  assert.match(texts(p.ids.get('ru-say')), /no conozco/);
  // Vuelve a dejarlo exactamente como estaba.
  fails = false;
  text.value = first;
  p.run('asked = []');
  assert.deepEqual([(await p.save()).renamed, p.json('asked')], [{}, []]);
});

test('salir sin guardar mientras el guardado espera su turno no guarda', async () => {
  let open;
  const waits = { routine_secret: () => new Promise(ok => (open = ok)) };
  const p = await edit({}, waits);
  // El almacén de contraseñas tarda: el sistema está pidiendo que lo abras.
  p.run("inLine('web', () => storeSecret('web', 'clave', 'nueva'))");
  await settle();
  p.run("draft.about = 'no lo quiero'; ask = async () => true");
  await p.save();
  assert.deepEqual([p.of('routine_save').length, texts(p.ids.get('ru-say'))], [0, 'Guardando…']);
  await p.ids.get('ru-cancel').onclick();
  await p.run("editRoutine({ ...blank(), name: 'Otra' })");
  p.run("draft.about = 'media hora'");
  assert.equal(p.ids.get('ru-save').disabled, false);
  open(null);
  await settle();
  assert.deepEqual([p.of('routine_save').length, p.run('draft?.about')], [0, 'media hora']);
  // Si no sales, espera su turno y se guarda.
  const q = await edit({}, waits);
  q.run("inLine('web', () => storeSecret('web', 'clave', 'nueva')); draft.about = 'sí'");
  await q.save();
  open(null);
  await settle();
  assert.deepEqual(
    [q.of('routine_save').length, q.run('draft'), q.ids.get('ru-save').disabled],
    [1, null, false],
  );
});

test('cancelar la revisión mientras espera su turno no reemplaza nada', async () => {
  let open;
  const twins = [{ id: 'web', name: 'Web', about: 'La mía.', place: 'C:/uno', same: false }];
  const p = await received(
    { twins, free: 'Web (2)' },
    { routine_secret: () => new Promise(ok => (open = ok)) },
  );
  p.run("reviewing.replace = 'web'; inLine('web', () => storeSecret('web', 'clave', 'nueva'))");
  await settle();
  p.ids.get('rv-save').onclick();
  await settle();
  p.ids.get('rv-cancel').onclick();
  open(null);
  await settle();
  assert.equal(p.of('routine_receive').length, 0);
});

test('la revisión repintada dice lo que se hará de verdad', async () => {
  const twins = [{ id: 'web', name: 'Web', about: 'La mía.', place: 'C:/uno', same: false }];
  const memory = { favorite: true, stars: [], trusted: [], presets: [], last: { source: null, values: {} } };
  const p = await received({ twins, memory, free: 'Web (2)' }, { routine_delete: () => null });
  const box = () => {
    const label = all(p.ids.get('rv-body')).find(
      x => x.tag === 'label' && texts(x).includes('Recuperar también'),
    );
    return all(label).find(x => x.tag === 'input');
  };
  box().checked = false;
  box().onchange();
  p.run("removeRoutine('web', 'Web')");
  await settle();
  assert.deepEqual([box().checked, p.run('reviewing.memory')], [false, false]);
  // Y el editor deja de decir que reemplaza a una que ya no existe.
  const q = await received({ twins, free: 'Web (2)' }, { routine_delete: () => null });
  q.run("reviewing.replace = 'web'");
  q.ids.get('rv-edit').onclick();
  await settle();
  assert.match(texts(q.ids.get('ru-say')), /reemplaza a «Web»/);
  q.run("removeRoutine('web', 'Web')");
  await settle();
  assert.doesNotMatch(texts(q.ids.get('ru-say')), /reemplaza/);
});

test('seguir con lo que tenías en el editor no tira la que estabas revisando', async () => {
  const named = n => ({ routine: { ...arrival().routine, name: n } });
  const p = await received(named('Primera'));
  await p.run("editRoutine(structuredClone(saved('web').routine))");
  p.run("draft.about = 'cambios'; ask = async () => false");
  p.ids.get('rv-edit').onclick();
  await settle();
  assert.equal(p.run("draft.about + ' ' + reviewing?.arrival.routine.name"), 'cambios Primera');
  // Dejar la del editor y quedarse con la que se revisaba no pregunta otra vez por la primera.
  p.run('asked = []; ask = async title => (asked.push(title), asked.length === 1)');
  p.run('review')(arrival(named('Segunda')));
  await settle();
  p.ids.get('rv-edit').onclick();
  await settle();
  assert.equal(p.run("asked.length + ' ' + draft.name"), '2 Primera');
});

test('mientras se guarda no se cambia nada', async () => {
  let open;
  const controls = [{ ...control('token'), kind: 'secret', label: 'Token' }, control('otro')];
  const p = await edit({ controls }, { routine_secret: () => new Promise(ok => (open = ok)) });
  const locked = () => ['ru-form', 'ru-text'].map(id => !!p.ids.get(id).inert);
  p.run("inLine('web', () => storeSecret('web', 'token', 'nueva'))");
  await settle();
  p.ids.get('ru-save').onclick();
  await settle();
  assert.deepEqual([locked(), p.ids.get('ru-swap').disabled], [[true, true], true]);
  // Un cambio que llegara igualmente no va a medias con lo que ya se pidió guardar.
  p.type(name(p.option(0)), 'clave');
  open(null);
  await settle();
  const { routine, renamed } = p.of('routine_save')[0].args;
  assert.deepEqual([routine.controls.map(c => c.id), renamed], [['token', 'otro'], {}]);
  assert.deepEqual([locked(), p.ids.get('ru-swap').disabled], [[false, false], false]);
});

test('preguntar si salir detiene lo que esperaba su turno', async () => {
  // Con cada respuesta: si sales, no se guarda; si te quedas, sí, y no queda un editor sin nada detrás.
  for (const sure of [true, false]) {
    let open, say;
    const p = await edit({}, { routine_secret: () => new Promise(ok => (open = ok)) });
    p.run("inLine('web', () => storeSecret('web', 'clave', 'nueva')); draft.about = 'otra cosa'");
    await settle();
    await p.save();
    p.run('f => (ask = () => new Promise(f))')(ok => (say = ok));
    p.ids.get('ru-cancel').onclick();
    await settle();
    open(null);
    await settle();
    assert.equal(p.of('routine_save').length, 0);
    say(sure);
    await settle();
    assert.deepEqual([p.of('routine_save').length, p.run('draft')], [sure ? 0 : 1, null]);
  }
  // Lo mismo al revisar una que llegó, si entonces llega otra.
  let open, say;
  const twins = [{ id: 'web', name: 'Web', about: 'La mía.', place: 'C:/uno', same: false }];
  const p = await received(
    { twins, free: 'Web (2)' },
    { routine_secret: () => new Promise(ok => (open = ok)) },
  );
  p.run("reviewing.replace = 'web'; inLine('web', () => storeSecret('web', 'clave', 'nueva'))");
  await settle();
  p.ids.get('rv-save').onclick();
  await settle();
  p.run('f => (ask = () => new Promise(f))')(ok => (say = ok));
  p.run('review')(arrival({ routine: { ...arrival().routine, name: 'Segunda' } }));
  await settle();
  open(null);
  await settle();
  say(true);
  await settle();
  assert.deepEqual([p.of('routine_receive').length, p.run('reviewing.arrival.routine.name')], [0, 'Segunda']);
});

test('una opción que vuelve en el texto es solo una de las de antes', async () => {
  const controls = ['token', 'clave'].map(id => ({ ...control(id), kind: 'secret', label: id }));
  const p = await edit(
    { controls },
    {
      routine_secrets: () => ['token', 'clave'],
      routine_text: ({ routine }) => JSON.stringify(routine),
      routine_parse: ({ text }) => [JSON.parse(text), []],
    },
  );
  p.run('asked = []; ask = async (title, body) => (asked.push(body[0].textContent), true)');
  const inText = async change => {
    await p.ids.get('ru-swap').onclick();
    await settle();
    const text = p.ids.get('ru-text'),
      r = JSON.parse(text.value);
    change(r);
    text.value = JSON.stringify(r);
    await p.ids.get('ru-swap').onclick();
    await settle();
  };
  // Quitas «clave», llamas así a «token», la quitas también y la repones: es la que era «token».
  await inText(r => (r.controls = r.controls.filter(c => c.id !== 'clave')));
  p.type(name(p.option(0)), 'clave');
  let gone;
  await inText(r => (gone = r.controls.splice(0, 1)));
  await inText(r => r.controls.push(...gone));
  const { renamed } = await p.save();
  assert.deepEqual([renamed, p.json('asked').length], [{ token: 'clave', clave: '' }, 1]);
});

test('decir que no a borrar una contraseña, o un fallo, deja seguir editando el texto', async () => {
  const controls = [{ ...control('token'), kind: 'secret', label: 'Token' }, control('otro')];
  const core = {
    routine_secrets: () => ['token'],
    routine_text: ({ routine }) => JSON.stringify(routine),
    routine_parse: ({ text }) => [JSON.parse(text), []],
  };
  for (const [fails, says] of [
    [false, ''],
    [true, 'almacén cerrado'],
  ]) {
    const p = await edit(
      { controls },
      fails ? { ...core, routine_secrets: () => Promise.reject('almacén cerrado') } : core,
    );
    p.run('ask = async () => false');
    await p.ids.get('ru-swap').onclick();
    await settle();
    const text = p.ids.get('ru-text'),
      r = JSON.parse(text.value);
    p.ids.get('ru-say').textContent = '';
    text.value = JSON.stringify({ ...r, controls: r.controls.slice(1) });
    p.ids.get('ru-save').onclick();
    await settle();
    assert.deepEqual(
      [p.of('routine_save').length, p.ids.get('ru-save').disabled, texts(p.ids.get('ru-say'))],
      [0, false, says],
    );
  }
});

// --- Leer lo que llega antes de fiarse ---

const press = (box, text) => {
  const b = all(box).find(x => x.tag === 'button' && x.textContent === text);
  assert.ok(b, `no hay un botón «${text}»`);
  return b.onclick();
};

test('la revisión enseña con qué llega cada opción y dónde trabaja', async () => {
  const option = (id, kind, extra) => ({ ...control(id), kind, label: `La de ${id}`, ...extra });
  const controls = [
    option('modo', 'choice', {
      default: 'orden --normal',
      options: [
        { value: 'orden --normal', label: 'Normal' },
        { value: 'borra-todo C:/Ejemplo', label: 'Rápido' },
      ],
    }),
    option('extra', 'text', { default: 'otra-orden' }),
    option('nada', 'text', { default: '' }),
    option('demo', 'switch', { default: 'true' }),
    option('clave', 'secret'),
    option('vacia', 'choice', { options: [] }),
  ];
  const last = { source: null, values: { modo: 'borra-todo C:/Ejemplo', extra: 'lo-último' } };
  const memory = { favorite: false, stars: [], trusted: [], presets: [], last };
  const routine = { ...arrival().routine, controls, repo: null, folder: 'C:/Datos' };
  const p = await received({ routine, memory: null });
  const said = () => texts(p.ids.get('rv-body'));
  // Lo que se ejecutará es el valor, no el nombre con el que se presenta: de una lista, el de todos.
  assert.match(
    said(),
    /La de modo \{modo\}.*viene en «Normal».*Normal: orden --normal\s+Rápido: borra-todo C:\/Ejemplo/,
  );
  assert.match(said(), /\{extra\}[^{]*otra-orden/);
  assert.match(said(), /\{nada\}[^{]*viene sin nada/);
  assert.match(said(), /\{demo\}[^{]*viene activado/);
  assert.match(said(), /\{vacia\}[^{]*sin nada que elegir/);
  assert.match(said(), /Directamente en la carpeta C:\/Datos/);
  // En un respaldo empieza con lo último que se eligió, mientras se pida recuperarlo.
  await p.run('reviewing = null, review')(
    arrival({ routine: { ...routine, repo: 'C:/web', folder: null }, memory }),
  );
  assert.match(said(), /viene en «Rápido».*\{extra\}[^{]*lo-último/s);
  assert.match(said(), /En una copia del proyecto C:\/web/);
  const box = all(field(p.ids.get('rv-body'), 'Recuperar también')).find(x => x.tag === 'input');
  box.checked = false;
  box.onchange();
  assert.match(said(), /viene en «Normal».*\{extra\}[^{]*otra-orden/s);
  // Una carpeta que aquí no existe se pregunta, y no se dice que trabaja en ella.
  const need = {
    key: 'c:/web',
    kind: 'folder',
    name: 'web',
    places: ['Dónde trabaja'],
    was: 'C:/web',
    required: false,
  };
  p.run('reviewing = null');
  await p.run('review')(arrival({ needs: [need] }));
  assert.doesNotMatch(said(), /En una copia del proyecto/);
  // Y por qué se pide está a la vista, no dentro del campo.
  assert.match(texts(field(p.ids.get('rv-body'), 'Carpeta: web').children[0]), /Aquí no existe: C:\/web/);
});

test('lo que se lee dentro de los campos no se atenúa', () => {
  const css = fs.readFileSync(path.join(UI, 'css/rutinas.css'), 'utf8');
  const [rule] = css.match(/::placeholder \{[^}]*\}/);
  assert.match(rule, /opacity: 1;/);
});

// --- La lista ---

// Contesta lo mismo a todo lo que se pregunte, y recuerda qué se preguntó.
const answering = (p, sure) => {
  const asked = [];
  p.run('f => (ask = f)')(async (...q) => (asked.push(q[0]), sure));
  return asked;
};

test('una rutina que no se puede leer dice por qué, y solo la que no está «ya no existe»', async () => {
  const broken = {
    id: 'web',
    name: 'Web',
    routine: null,
    error: 'El archivo de «Web» está dañado.',
    memory: null,
  };
  const p = page({ routines: () => ({ list: [broken], history: [] }), routine_runs: () => [] });
  const said = () => texts(p.ids.get('answer'));
  await p.run("VIEWS.rutina('web')");
  assert.match(said(), /está dañado/);
  assert.doesNotMatch(said(), /ya no existe/);
  await p.run("VIEWS.rutina('otra')");
  assert.match(said(), /Esa rutina ya no existe/);
});

test('descartar desde la lista pregunta, y su tarjeta deja de contarlo', async () => {
  const gone = [];
  const p = page({
    routines: () => ({
      ...shelf({ last: { source: null, values: {} } }),
      history: gone.length ? [] : [past({ id: 'e1', can_clean: true })],
    }),
    routine_discard: ({ run }) => (gone.push(run), null),
  });
  await p.run('readShelf()');
  p.run('paintLive(true)');
  const card = () => texts(p.ids.get('ru-list'));
  assert.match(card(), /Falló, sin recoger/);
  const row = p.run("rows.get('e1')");
  const no = answering(p, false);
  await press(row, 'Descartar');
  assert.deepEqual([no, gone], [['¿Descartar lo que quedó?'], []]);
  answering(p, true);
  await press(row, 'Descartar');
  assert.deepEqual(gone, ['e1']);
  assert.doesNotMatch(card(), /sin recoger/);
});

test('buscar algo que no está lo dice', async () => {
  const one = shelf({ last: { source: null, values: {} } }).list[0];
  const list = 'abcdefgh'
    .split('')
    .map(x => ({ ...one, id: x, name: x, routine: { ...one.routine, id: x, name: x } }));
  const p = page({ routines: () => ({ list, history: [] }) });
  await p.run('readShelf()');
  const look = q => {
    p.ids.get('ru-q').value = q;
    p.run('paintCards()');
    return texts(p.ids.get('ru-list'));
  };
  assert.match(look(' zzz '), /No encuentro ninguna rutina con «zzz»/);
  assert.doesNotMatch(look('a'), /No encuentro/);
  // Sin ninguna guardada no se buscó nada.
  p.run('shelf.list = []');
  assert.doesNotMatch(look('zzz'), /No encuentro/);
});

test('eliminar una rutina pregunta antes', async () => {
  const p = page({
    routines: () => shelf({ last: { source: null, values: {} } }),
    routine_delete: () => null,
  });
  await p.run('readShelf()');
  const asked = answering(p, false);
  await p.run("removeRoutine('web', 'Web')");
  assert.deepEqual([asked, p.of('routine_delete').length], [['¿Eliminar «Web»?'], 0]);
  answering(p, true);
  await p.run("removeRoutine('web', 'Web')");
  assert.deepEqual(p.of('routine_delete')[0].args, { id: 'web' });
});

test('copiar dos veces seguidas no deja el botón en «Copiado»', async () => {
  const p = page({});
  p.clipboard.writeText = async () => {};
  const b = p.run("copied = button('Copiar', () => copyText(copied, () => 'hola'))");
  p.later.length = 0;
  await b.onclick();
  await b.onclick();
  assert.equal(b.textContent, 'Copiado');
  for (const f of p.later) f();
  assert.equal(b.textContent, 'Copiar');
});

test('cambiar de carpeta de copias no promete borrar lo que no se ve', async () => {
  const one = { id: 'c1', label: 'main', sha: '1'.repeat(40), used: 100, busy: false, held: false };
  const see = async envs => {
    const p = page({ routine_envs: () => envs, routine_env_size: () => 1, routine_envs_move: () => null });
    const asked = [];
    p.run('f => (ask = f)')(async (_, about) => (asked.push(about.map(texts).join(' ')), true));
    await p.run('showCopies()');
    await settle();
    await press(p.ids.get('copies'), 'Volver a la de siempre');
    await settle();
    assert.deepEqual(p.of('routine_envs_move')[0].args, { path: null });
    return [texts(p.ids.get('copies')), asked[0]];
  };
  const [here, with_some] = await see({ root: 'C:/Copias', free: 9e9, list: [one] });
  assert.match(here, /Están en C:\/Copias\. Quedan .* libres/);
  assert.match(with_some, /se borran y se preparan otra vez/);
  // Su disco no está conectado: ni se borran ni se sabe cuánto queda.
  const [away, unseen] = await see({ root: 'E:/Copias', free: null, list: [] });
  assert.doesNotMatch(away, /Quedan/);
  assert.doesNotMatch(unseen, /se borran y se preparan/);
  assert.match(
    unseen,
    /no veo ninguna copia en E:\/Copias\. Si están en un disco sin conectar, se quedan ahí/,
  );
});

// --- El editor, entero ---

// El formulario de verdad, con los pasos y opciones que se pidan.
async function form(extra, core = {}) {
  const p = page({ routine_draft: () => null, ...core });
  const base = { ...arrival().routine, id: '', repo: null, folder: 'C:/web' };
  await p.run('editRoutine')({ ...base, ...extra });
  p.field = name => field(p.ids.get('ru-form'), name);
  p.text = name => all(p.field(name)).find(x => x.tag === 'input' || x.tag === 'textarea');
  return p;
}

test('una ruta elegida con llaves en el nombre se guarda como nombre, no como marcador', async () => {
  const paths = { pick: () => 'C:/{hoy}/x', space_pick: () => 'C:/{hoy}' };
  const copy = { kind: 'copy', label: 'Copiar', from: 'a', to: 'b' };
  const p = await form({ steps: [run(), copy, { kind: 'open', label: 'Abrir', target: 'c' }] }, paths);
  const at = async (name, button) => (await press(p.field(name), button), await settle());
  await at('Programa', 'Archivo');
  await at('Qué se copia', 'Archivo');
  await at('A dónde', 'Carpeta');
  await at('Qué se abre', 'Archivo');
  const steps = JSON.parse(p.run('JSON.stringify(draft.steps)'));
  assert.deepEqual(steps[0].cmd, ['C:/{{hoy}}/x']);
  assert.deepEqual(
    [steps[1].from, steps[1].to, steps[2].target],
    ['C:/{{hoy}}/x', 'C:/{{hoy}}', 'C:/{{hoy}}/x'],
  );
});

test('un marcador va al campo donde está el cursor, o a ninguno', async () => {
  const p = await form({ steps: [run({ script: 'hola' })] });
  const put = [];
  const cmd = p.text('Programa'),
    script = p.text('O escribe aquí');
  for (const [x, name] of [
    [cmd, 'orden'],
    [script, 'script'],
  ])
    Object.assign(x, { isConnected: true, readOnly: false, setRangeText: m => put.push([name, m]) });
  const mark = () => press(p.ids.get('ru-form'), '{hoy}');
  cmd.onfocus();
  mark();
  // El script no los admite: el marcador no puede acabar en la orden de antes.
  script.onfocus();
  mark();
  assert.deepEqual(put, [['orden', '{hoy}']]);
});

test('el editor ofrece el script con «py», y dice dónde se abre una aplicación por su nombre', async () => {
  const p = await form({ steps: [run({ cmd: ['py'] }), { kind: 'open', label: 'Abrir', target: '' }] });
  assert.equal(p.field('O escribe aquí').hidden, false);
  assert.match(texts(p.field('Qué se abre').children[0]), /por su nombre, solo en Windows/);
  const q = await form({ steps: [run({ cmd: ['npm'] })] });
  assert.equal(q.field('O escribe aquí').hidden, true);
});

// --- Cerrar la ventana ---

test('el núcleo sabe si hay cambios sin guardar, y solo se le dice cuando cambia', async () => {
  // Al empezar dice que no: aquí cuenta lo que viene después.
  const told = p =>
    p
      .of('routine_draft')
      .slice(1)
      .map(c => c.args.dirty);
  const core = { routine_draft: () => Promise.reject('no conozco esa orden'), routine_delete: () => null };
  const start = async () => {
    const p = await edit({}, core);
    // Lo que escribes en cualquier campo llega hasta la pantalla que lo contiene.
    p.write = (about, on = 'oninput') => {
      p.run('x => (draft.about = x)')(about);
      p.ids.get('ru-editor')[on]();
    };
    p.run('ask = async () => true');
    return p;
  };
  const p = await start();
  p.write('');
  assert.deepEqual(told(p), []);
  p.write('una');
  p.write('una cosa');
  assert.deepEqual(told(p), [true]);
  p.write('', 'onchange');
  p.write('otra', 'onchange');
  await p.save();
  assert.deepEqual(told(p), [true, false, true, false]);
  assert.doesNotMatch(texts(p.ids.get('answer')), /no conozco/); // que no se pudiera decir no se nota

  // Salir sin guardar, y eliminarla: si la tenías a medio cambiar, eso sigue sin guardar.
  const q = await start();
  q.write('una');
  await q.ids.get('ru-cancel').onclick();
  assert.deepEqual(told(q), [true, false]);
  const r = await start();
  r.write('una');
  await r.run("removeRoutine('web', 'Web')");
  assert.deepEqual(told(r), [true]);
  // Dejarla por una que llega.
  const s = await start();
  s.write('una');
  await s.run('review')(arrival());
  assert.deepEqual(told(s), [true, false]);
});

test('también se dice lo que cambia un botón, y lo que se escribe pulsando un marcador', async () => {
  const p = page({
    routines: () => shelf({ last: { source: null, values: {} } }),
    routine_draft: () => null,
  });
  await p.run('editRoutine')({ ...shelf({ last: {} }).list[0].routine, repo: null, steps: [run(), run()] });
  assert.deepEqual(p.of('routine_draft').length, 1);
  remove(p.ids.get('ru-form'));
  assert.deepEqual(
    p.of('routine_draft').map(c => c.args.dirty),
    [false, true],
  );
  const events = [];
  const input = p.run("lastField = textInput('', () => {}, { mark: true })");
  Object.assign(input, { readOnly: false, dispatchEvent: e => events.push(e) });
  p.ids.get('ru-form').append(input);
  press(p.run('markers()'), '{hoy}');
  assert.deepEqual(
    events.map(e => [e.type, e.bubbles]),
    [['input', true]],
  );
});

test('cerrar pregunta por lo que se perdería o se detendría, y hace lo que contestas', async () => {
  const running = { ...past({ id: 'e1', state: 'running', name: 'Servidor', problem: null }) };
  // Qué se pregunta en cada caso: con borrador, en marcha, y lo que manda el núcleo.
  const cases = [
    [false, true, null, 'Hay rutinas en marcha', /se detiene: Servidor/, 'Detener y cerrar'],
    [false, false, null, 'Todavía estoy recogiendo', /cuando termine de recogerlo/, 'Cerrar'],
    [
      true,
      false,
      { draft: true },
      '¿Cerrar sin guardar?',
      /^\S* ?Perderás lo que cambiaste en «Web»/,
      'Cerrar sin guardar',
    ],
    [
      true,
      true,
      { draft: true },
      'Hay cambios sin guardar y rutinas en marcha',
      /Perderás lo que cambiaste en «Web».*se detiene: Servidor/,
      'Detener y cerrar sin guardar',
    ],
  ];
  for (const [dirty, busy, payload, title, about, go] of cases)
    for (const sure of [true, false]) {
      const p = await edit(
        {},
        { routines_quit: () => null, routine_draft: () => null, routine_runs: () => (busy ? [running] : []) },
      );
      if (dirty) p.run("draft.about = 'media hora'");
      p.run("again.set('e1', {})");
      const classes = [];
      p.ids.get('win').classList = {
        add: c => classes.push(c),
        toggle() {},
        contains: c => classes.includes(c),
      };
      const asked = [];
      let say;
      p.run('f => (ask = f)')((...q) => (asked.push(q), new Promise(ok => (say = ok))));
      p.hear('closing', payload);
      // Volver a pulsar mientras se pregunta ni cierra ni pregunta otra vez.
      p.hear('closing', payload);
      await settle();
      p.hear('closing', payload);
      await settle();
      assert.equal(asked.length, 1);
      assert.ok(p.of('routines_quit').every(c => !c.args.yes));
      const heard = p.of('routines_quit').length;
      assert.equal(heard, 3, 'cada vez que se pulsa hay que decir que se ha oído');
      say(sure);
      await settle();
      assert.deepEqual([asked[0][0], asked[0][2]], [title, go]);
      assert.match(asked[0][1].map(texts).join(' '), about);
      assert.equal(/recogerlo/.test(asked[0][1].map(texts).join()), title === 'Todavía estoy recogiendo');
      assert.deepEqual(
        p
          .of('routines_quit')
          .slice(heard)
          .map(c => c.args),
        sure ? [{ yes: true }] : [],
      );
      // Después, pulsar otra vez vuelve a preguntar; si ya se está cerrando, no se frena.
      p.hear('closing', payload);
      await settle();
      assert.deepEqual([asked.length, p.of('routines_quit').length], sure ? [1, heard + 1] : [2, heard + 1]);
      // Si te quedas, todo sigue como estaba.
      assert.deepEqual([classes, p.run('again.size')], sure ? [['busy'], 0] : [[], 1]);
      assert.equal(p.run('draft.about'), dirty ? 'media hora' : '');
    }
  // Se guardó justo antes de que llegara el aviso: no hay nada que preguntar.
  for (const busy of [false, true]) {
    // Salvo que haya algo en marcha: al recargar la página se pierde el borrador, y el núcleo aún lo recuerda.
    const p = await edit({}, { routines_quit: () => null, routine_runs: () => (busy ? [running] : []) });
    p.ids.get('win').classList = { add() {}, toggle() {}, contains: () => false };
    let asked = 0;
    p.run('f => (ask = f)')(async () => (asked++, false));
    p.hear('closing', { draft: true });
    await settle();
    assert.deepEqual([asked, p.of('routines_quit').at(-1).args.yes], busy ? [1, false] : [0, true]);
  }
  // Y al empezar se le dice que no lo hay.
  assert.deepEqual(page({}).of('routine_draft')[0].args, { dirty: false });
});

test('cerrar sin guardar no guarda lo que esperaba su turno', async () => {
  for (const sure of [true, false]) {
    let open, say;
    const p = await edit(
      {},
      {
        routine_secret: () => new Promise(ok => (open = ok)),
        routines_quit: () => null,
        routine_draft: () => null,
      },
    );
    p.run("inLine('web', () => storeSecret('web', 'clave', 'nueva')); draft.about = 'otra cosa'");
    await p.save();
    p.run('f => (ask = () => new Promise(f))')(ok => (say = ok));
    p.ids.get('win').classList = { add() {}, toggle() {}, contains: () => false };
    p.hear('closing', { draft: true });
    await settle();
    open(null);
    await settle();
    say(sure);
    await settle();
    assert.deepEqual(
      [p.of('routine_save').length, p.of('routines_quit').at(-1).args.yes],
      [sure ? 0 : 1, sure],
    );
  }
});

// --- Por dentro ---

test('sin remoto también se pueden incluir los archivos sin confirmar', async () => {
  const see = async (b, source) => {
    const p = page({
      routines: () => shelf({ last: { source, values: {} } }),
      routine_changes: () => 3,
      routine_remember: ({ change }) => ({ last: change.setup }),
    });
    await p.run('readShelf()');
    p.run('info => versions.set("web", info)')({ main: 'main', branches: [{ name: 'main', ...b }] });
    const box = p.run("versionBox(saved('web'))");
    await settle();
    return Object.assign(p, { toggle: field(box, 'Incluir 3 archivos sin confirmar') });
  };
  const local = { local: tip(1), remote: null, worktree: 'C:/web' };
  const p = await see(local, null);
  assert.deepEqual(p.of('routine_changes')[0].args, { id: 'web', branch: 'main' });
  const input = all(p.toggle).find(x => x.tag === 'input');
  assert.equal(input.checked, false);
  input.checked = true;
  input.onchange();
  assert.deepEqual(JSON.parse(p.run("JSON.stringify(saved('web').memory.last.source)")), {
    from: 'local',
    name: 'main',
    dirty: true,
  });
  // Igual que la publicada, también. Con otra cosa publicada, la de siempre no es lo que tienes aquí.
  assert.ok((await see({ ...local, remote: tip(1) }, null)).toggle);
  assert.equal((await see({ ...local, remote: tip(2) }, null)).toggle, undefined);
  // Ni la publicada que ya no existe, ni una que no está abierta en ninguna carpeta.
  assert.equal((await see(local, branch('main'))).toggle, undefined);
  assert.equal((await see({ ...local, worktree: null }, null)).toggle, undefined);
});

// Una rutina abierta por dentro, con lo que recuerda y lo que ya se ejecutó.
async function inside({ routine = {}, memory = {}, history = [], ...core } = {}) {
  const base = shelf({ last: { source: null, values: {} } }).list[0];
  Object.assign(base.routine, { repo: null, folder: 'C:/web', finally: [] }, routine);
  Object.assign(base.memory, memory);
  const p = page({
    routines: () => structuredClone({ list: [base], history }),
    routine_runs: () => [],
    routine_remember: ({ change }) => ({ ...base.memory, last: change.setup ?? base.memory.last }),
    ...core,
  });
  await p.run('readShelf()');
  p.run("shown = { id: 'web', run: null }; paintSetup(); paintRun(true)");
  p.side = p.ids.get('ru-side');
  p.stage = p.ids.get('ru-stage');
  return p;
}

test('cambiar una opción pone al día lo que hará sin rehacer lo que ibas a pulsar', async () => {
  const when = is => [{ control: 'demo', is }];
  const p = await inside({
    history: [past({ id: 'e0', state: 'done' })],
    routine: {
      controls: [control('demo'), { ...control('puerto'), kind: 'text', default: '' }],
      steps: [
        { kind: 'open', label: 'Con demo', when: when('true') },
        { kind: 'open', label: 'Sin demo', when: when('false') },
      ],
    },
  });
  const marks = () => all(p.stage).filter(x => x.dataset?.mark).map(x => x.dataset.mark); // prettier-ignore
  const before = [...all(p.stage), ...all(p.ids.get('ru-past'))];
  assert.deepEqual(marks(), ['off', 'plan']);
  const input = name => all(field(p.side, name)).find(x => x.tag === 'input');
  input('demo').checked = true;
  input('demo').onchange();
  input('puerto').value = '80';
  input('puerto').onchange();
  assert.deepEqual(marks(), ['plan', 'off']);
  const after = [...all(p.stage), ...all(p.ids.get('ru-past'))];
  assert.ok(before.length > 10 && before.length === after.length && before.every((x, i) => x === after[i]));
});

test('el nombre de cada paso dice también el motivo y cuánto tardó', async () => {
  const p = page({});
  const t = p.run('thread')([{ label: 'Instalar', kind: 'run' }], () => null);
  const said = (...what) => (
    t.set(0, ...what),
    all(t).find(x => x.attrs?.['aria-label']).attrs['aria-label']
  );
  assert.equal(said('failed', 'No hay red', '12 s'), 'Instalar: falló, No hay red, 12 s');
  assert.equal(said('done', '', '3 s'), 'Instalar: hecho, 3 s');
  // Mientras corre cambiaría cada segundo.
  assert.equal(said('running', '', '4 s'), 'Instalar: en curso');
  assert.equal(said('ready', '', '4 s'), 'Instalar: funcionando');
});

test('una configuración guardada no se olvida ni se reemplaza sin preguntar', async () => {
  const last = { source: null, values: { demo: 'true' } };
  const p = await inside({ memory: { presets: [{ name: 'Con demo', setup: last }], last } });
  const sent = () => p.of('routine_remember').map(c => c.args.change);
  let asked = answering(p, false);
  await press(p.side, '×');
  assert.deepEqual([asked, sent()], [['¿Olvidar «Con demo»?'], []]);
  // El nombre se escribe en la propia pregunta; la segunda es la de reemplazar.
  const keep = async (name, ...yes) => {
    asked = [];
    p.run('f => (ask = f)')(async (title, body) => {
      asked.push(title);
      const input = body.flatMap(all).find(x => x.tag === 'input');
      if (input) input.value = name;
      return yes[asked.length - 1];
    });
    await press(p.side, 'Guardar lo elegido');
  };
  await keep(' Con demo ', true, false);
  assert.deepEqual([asked[1], sent()], ['¿Reemplazar «Con demo»?', []]);
  await keep('Con demo', true, true);
  await keep('Otra', true);
  assert.equal(asked.length, 1);
  await keep('', true);
  await keep('Otra más', false);
  assert.deepEqual(sent(), [
    { keep: { name: 'Con demo', setup: last } },
    { keep: { name: 'Otra', setup: last } },
  ]);
  answering(p, true);
  await press(p.side, '×');
  assert.deepEqual(sent().at(-1), { drop: 'Con demo' });
});

// Teclado y lector: lo que tiene el foco desaparece al cambiar de pantalla o al rehacer un trozo.
const outside = (id, sel) => Object.assign(node('button'), { closest: s => (s === sel ? id : null) });
// Deja buscar por etiqueta dentro de un elemento, como en la página.
const findable = box =>
  Object.assign(box, { querySelectorAll: tag => all(box).filter(x => x !== box && x.tag === tag) });

test('al cambiar de pantalla el foco va al título de la nueva', async () => {
  const p = await inside();
  const id = name => Object.assign(p.run(`$('${name}')`), { id: name });
  const list = id('rutinas'),
    editor = id('ru-editor');
  const title = id('ru-etitle'),
    own = id('rutina');
  editor.querySelector = sel => (sel === 'h2[tabindex]' ? title : null);
  // De la lista a una rutina. Su título se escribe después, así que no se anuncia el de la anterior.
  own.hidden = true;
  active = outside(list, '.view');
  p.run("openRoutine('web')");
  await settle();
  const h2 = all(p.ids.get('ru-head')).find(x => x.tag === 'h2');
  assert.deepEqual([h2.id, h2.textContent, h2.tabIndex], ['ru-name', 'Web', -1]);
  assert.equal(active, p.ids.get('ru-name'));
  // Mientras se lee la que se abre, tampoco queda a la vista el título de la anterior.
  p.run("openRoutine('web', 'e1')");
  assert.equal(p.ids.get('ru-head').children.length, 0);
  await settle();
  // Si ya estaba delante, no se mueve de donde lo tenías.
  own.hidden = false;
  const here = (active = node('input'));
  p.run("openRoutine('web')");
  await settle();
  assert.equal(active, here);
  // Al editor.
  title.focus = () => (active = [title.textContent]);
  active = outside(own, '.view');
  await p.run("editRoutine(structuredClone(saved('web').routine))");
  assert.deepEqual(active, ['Editar Web']);
  // Desde el menú, que sigue ahí, el foco se queda en él. Y dentro de la misma pantalla, también.
  for (const from of [node('button'), outside(editor, '.view')]) {
    active = from;
    p.run("view('ru-editor')");
    assert.equal(active, from);
  }
});

test('rehacer un trozo no pierde el foco', async () => {
  const setup = { source: null, values: { demo: 'true' } };
  const p = await inside({
    memory: { presets: [{ name: 'Con demo', setup }] },
    history: [past({ id: 'e0', state: 'done' })],
  });
  for (const id of ['ru-side', 'ru-head', 'ru-past', 'ru-tabs', 'ru-list']) findable(p.run(`$('${id}')`));
  const has = (box, text) => all(box).find(x => x.tag === 'button' && texts(x).includes(text));
  // El botón que pulsas se rehace, y el foco pasa al que ocupa su sitio.
  const use = (active = has(p.side, 'Con demo'));
  await use.onclick();
  assert.notEqual(active, use);
  assert.equal(active, has(p.side, 'Con demo'));
  const past1 = (active = p.ids.get('ru-past').children[1].children[0].children[0]);
  past1.onclick();
  assert.notEqual(active, past1);
  assert.equal(active, p.ids.get('ru-past').children[1].children[0].children[0]);
  const tab = (active = has(p.ids.get('ru-tabs'), 'Qué hará la próxima'));
  tab.onclick();
  assert.notEqual(active, tab);
  assert.equal(active, has(p.ids.get('ru-tabs'), 'Qué hará la próxima'));
  // Fuera de lo que se rehace, no se toca.
  const away = (active = node('input'));
  p.run('paintSetup(); paintRun(true)');
  assert.equal(active, away);
});

test('elegir versión no pierde el foco, ni en su tarjeta ni con el interruptor que llega después', async () => {
  let branches = [];
  const p = await inside({
    routine: { repo: 'C:/web', folder: null },
    routine_changes: () => 2,
    routine_versions: () => ({ main: 'main', branches }),
  });
  const list = findable(p.run("$('ru-list')"));
  p.run('paintCards()');
  p.run("chooseVersion = async () => ({ from: 'remote', name: 'dos' })");
  const version = () => all(list).find(x => x.className === 'version');
  const was = (active = version());
  await was.onclick();
  assert.match(texts(version()), /dos/);
  assert.notEqual(active, was);
  assert.equal(active, version());

  findable(p.side);
  p.run('info => versions.set("web", info)')({
    main: 'main',
    branches: [{ name: 'main', local: tip(1), remote: null, worktree: 'C:/web' }],
  });
  p.run("saved('web').memory.last.source = null; paintSetup()");
  await settle();
  const toggle = () => all(field(p.side, 'Incluir 2 archivos')).find(x => x.tag === 'input');
  const old = (active = toggle());
  old.closest = s => (s === '.which .toggle' ? old : null);
  old.checked = true;
  old.onchange();
  // Mientras no llega, el foco no pasa a otra opción que ocupe su sitio.
  assert.ok(p.run('document.activeElement === document.body'));
  await settle();
  assert.notEqual(toggle(), old);
  assert.equal(active, toggle());
  // Si mientras tanto te fuiste a escribir a otro sitio, no te saca de él.
  const again = (active = toggle());
  again.closest = s => (s === '.which .toggle' ? again : null);
  again.checked = false;
  again.onchange();
  const away = (active = p.run("$('ru-stage')"));
  await settle();
  assert.notEqual(toggle(), again);
  assert.equal(active, away);

  // Al abrirla, sus ramas llegan más tarde y se rehace el botón donde ya podías estar.
  p.side.querySelector = () =>
    Object.assign(p.side.children[0], { replaceWith: x => p.side.children.splice(0, 1, x) });
  p.run("openRoutine('web')");
  const early = (active = p.side.children[0].children.find(x => x.tag === 'button'));
  await settle();
  const late = p.side.children[0].children.find(x => x.tag === 'button');
  assert.notEqual(late, early);
  assert.equal(active, late);
  // Y si estabas en uno de los que siguen ahí, no te mueve, aunque ahora haya más botones delante.
  branches = ['main', 'develop'].map(name => ({ name, local: tip(1), remote: null }));
  p.run('versions.clear()');
  p.run("openRoutine('web')");
  const stays = (active = all(p.side).findLast(x => x.tag === 'button'));
  assert.ok(!all(p.side.children[0]).includes(stays));
  const buttons = () => all(p.side).filter(x => x.tag === 'button').length,
    before = buttons();
  await settle();
  assert.ok(buttons() > before);
  assert.ok(all(p.side).includes(stays));
  assert.equal(active, stays);
});

// --- Los botones que ejecutan, borran o cierran ---

test('el permiso para el código de fuera hace lo que dice cada botón, y enseña qué cambia', async () => {
  const p = page({ routine_answer: () => null, routine_runs: () => [], routines: () => shelf({ last: {} }) });
  const version = { sha: '1'.repeat(40), touched: ['package.json', 'scripts/a.js'] };
  const box = p.run('v => details(v)[0]')(
    past({ id: 'e1', state: 'asking', question: '¿Confías?', version }),
  );
  assert.match(texts(box), /¿Confías\?.*package\.json\s+scripts\/a\.js/s);
  await press(box, 'No ejecutarlo');
  await press(box, 'Confío en este código');
  assert.deepEqual(
    p.of('routine_answer').map(c => c.args),
    [
      { run: 'e1', yes: false },
      { run: 'e1', yes: true },
    ],
  );
});

test('«Recoger» recoge, y «Descartar» solo borra si lo confirmas', async () => {
  const p = await inside({
    history: [past({ id: 'e1', can_clean: true })],
    routine_clean: () => null,
    routine_discard: () => null,
  });
  const box = node('div');
  box.append(...p.run('actions')(past({ id: 'e1', can_clean: true })));
  const asked = answering(p, false);
  await press(box, 'Recoger lo que quedó');
  assert.deepEqual([p.of('routine_clean').map(c => c.args), asked], [[{ run: 'e1' }], []]);
  await press(box, 'Descartar');
  assert.deepEqual([p.of('routine_discard').length, asked.length], [0, 1]);
  answering(p, true);
  await press(box, 'Descartar');
  assert.deepEqual(
    p.of('routine_discard').map(c => c.args),
    [{ run: 'e1' }],
  );
  assert.equal(p.of('routine_clean').length, 1);
});

test('reiniciar la detiene y la vuelve a arrancar con lo mismo', async () => {
  const setup = { source: branch('feat/x'), values: { demo: 'true' } };
  const history = [];
  const one = past({ id: 'e1', state: 'running', setup });
  let now = [one];
  const p = await inside({
    routines: () => ({ ...shelf({ last: { source: null, values: {} } }), history: [...history] }),
    routine_runs: () => now,
    routine_stop: () => {
      history.push({ ...one, state: 'stopped' });
      now = [];
      return null;
    },
    routine_start: () => 'e2',
  });
  p.run('v => (runs = v)')([one]);
  const box = node('div');
  box.append(...p.run('actions')(one));
  await press(box, 'Reiniciar');
  await settle();
  assert.deepEqual(
    p.of('routine_stop').map(c => c.args),
    [{ run: 'e1' }],
  );
  assert.deepEqual(
    p.of('routine_start').map(c => c.args),
    [{ id: 'web', setup }],
  );
});

test('desde Inicio o la terminal, una que ya está en marcha se enseña y no se lanza otra igual', async () => {
  const one = past({ id: 'e1', state: 'ready' });
  let now = [one];
  const p = await inside({
    routines: () => shelf({ last: { source: null, values: {} } }),
    routine_runs: () => now,
    routine_start: () => 'e2',
  });
  p.run('v => (runs = v)')([one]);
  await p.run("VIEWS.rutina('web')");
  await settle();
  assert.equal(p.of('routine_start').length, 0);
  assert.equal(p.run('shown.run'), 'e1');
  // Si ya acabó, aunque aquí aún no se supiera, o se está deteniendo, se ejecuta.
  for (const [i, left] of [[], [{ ...one, state: 'stopping' }]].entries()) {
    p.run('v => ((runs = v), launched.clear())')([one]);
    now = left;
    await p.run("VIEWS.rutina('web')");
    assert.equal(p.of('routine_start').length, i + 1);
  }
  // Salvo que la estés reiniciando: ya va a empezar otra vez.
  p.run('v => ((runs = v), launched.clear(), again.set("e1", {}))')(now);
  await p.run("VIEWS.rutina('web')");
  await settle();
  assert.deepEqual([p.of('routine_start').length, p.run('shown.run')], [2, 'e1']);
  // O que trabaje en una carpeta: ahí no caben dos.
  const q = await inside({ routine_runs: () => now, routine_start: () => 'e2' });
  await q.run("VIEWS.rutina('web')");
  await settle();
  assert.deepEqual([q.of('routine_start').length, q.run('shown.run')], [0, 'e1']);
});

test('eliminar una rutina espera a lo suyo, y las demás no esperan por ella', async () => {
  const p = page({ routines: () => shelf({ last: { source: null, values: {} } }), routine_runs: () => [] });
  await p.run('readShelf()');
  p.run('ask = async () => true');
  p.run("recall('web', { favorite: true })");
  p.run("removeRoutine('web', 'Web')");
  await settle();
  assert.equal(p.of('routine_delete').length, 0, 'lo guardaría después de borrarla');
  p.of('routine_remember')[0].ok({});
  await settle();
  assert.equal(p.of('routine_delete').length, 1);
  // Borrar sus copias puede tardar minutos.
  let read = false;
  p.run('readShelf()').then(() => (read = true));
  await settle();
  assert.ok(read);
  // Si te vas a otra pantalla, al terminar no te saca de ella. Si es la suya, sí.
  for (const [other, stays] of [
    ['otra', true],
    ['web', false],
  ]) {
    // Vale también con la pregunta aún abierta: `mst` puede enseñar otra.
    p.run(`ask = async () => (view('rutina'), (shown = { id: '${other}', run: null }), true)`);
    p.run("removeRoutine('web', 'Web')");
    p.run("$('rutinas').hidden = true");
    await settle();
    const at = p.run('opening');
    p.of('routine_delete').at(-1).ok(null);
    await settle();
    assert.equal(p.run('opening') === at, stays, other);
  }
});

test('cerrar pregunta aunque algo se haya atascado', async () => {
  const stuck = () => new Promise(() => {});
  const p = await edit({}, { routines_quit: () => null, routine_runs: stuck });
  p.run("draft.about = 'media hora'");
  p.ids.get('win').classList = { add() {}, toggle() {}, contains: () => false };
  let asked = 0;
  p.run('f => (ask = f)')(async () => (asked++, false));
  p.hear('closing', { draft: true });
  await settle();
  assert.equal(asked, 0);
  p.later.splice(0).forEach(f => f());
  await settle();
  assert.equal(asked, 1);
});

test('repetir el mismo commit fija ese commit, y volver a ejecutar no', async () => {
  const sha = '1'.repeat(40),
    setup = { source: branch('feat/x'), values: { demo: 'true' } };
  const over = past({
    id: 'e1',
    state: 'done',
    setup,
    version: { sha, label: 'feat/x', changes: 0, touched: [] },
  });
  for (const [text, source] of [
    ['Repetir este mismo commit', { from: 'commit', sha }],
    ['Volver a ejecutar', branch('feat/x')],
  ]) {
    const p = await inside({ history: [over], routine_start: () => 'e2' });
    const box = node('div');
    box.append(...p.run('actions')(over));
    await press(box, text);
    assert.deepEqual(
      p.of('routine_start').map(c => c.args),
      [{ id: 'web', setup: { ...setup, source } }],
    );
  }
});

test('se comparte como plantilla, y como respaldo solo si lo eliges', async () => {
  const p = await inside({
    routine_export: ({ backup }) => ({ taken: [], notes: [], text: backup ? 'respaldo' : 'plantilla' }),
    routine_export_save: () => 'web.maestro.json',
  });
  p.run("shareRoutine(saved('web'))");
  await settle();
  const box = p.ids.get('copies');
  await press(box, 'Guardar archivo');
  const [, modes] = box.children;
  assert.match(texts(modes.children[1]), /Guardar como respaldo/);
  modes.children[1].onclick();
  await settle();
  await press(box, 'Guardar archivo');
  const sent = name => p.of(name).map(c => c.args);
  const want = [false, true].map(backup => ({ id: 'web', backup, keep: [] }));
  assert.deepEqual([sent('routine_export'), sent('routine_export_save')], [want, want]);
});

test('una opción que recuerda algo que ya no vale usa lo de fábrica, igual que el núcleo', () => {
  const value = page({}).run('valueOf');
  const list = { id: 'a', kind: 'choice', default: 'dos', options: [{ value: 'uno' }, { value: 'dos' }] };
  const on = { id: 'a', kind: 'switch', default: 'true' };
  const text = { id: 'a', kind: 'text', default: 'x' };
  assert.deepEqual(
    [
      [list, { a: 'uno' }],
      [list, { a: 'tres' }],
      [{ ...list, default: 'tres' }, {}],
      [on, {}],
      [on, { a: 'false' }],
      [on, { a: 'quizá' }],
      [text, {}],
      [text, { a: '' }],
    ].map(x => value(...x)),
    ['uno', 'dos', 'uno', 'true', 'false', 'true', 'x', ''],
  );
});

// --- Lo que se contesta al importar ---

test('al guardar lo que llega van las respuestas, y su memoria solo si la quieres', async () => {
  const need = {
    key: '{falta:carpeta:web}',
    kind: 'folder',
    name: 'web',
    places: ['Dónde trabaja'],
    was: null,
    required: true,
  };
  const memory = { favorite: true, stars: [], trusted: [], presets: [], last: { source: null, values: {} } };
  const p = await received(
    { needs: [need], memory },
    {
      space_pick: () => 'C:/Mi web',
      routine_receive: () => 'web',
    },
  );
  const body = p.ids.get('rv-body');
  await press(field(body, 'Carpeta: web'), 'Elegir');
  await settle();
  const box = all(field(p.ids.get('rv-body'), 'Recuperar también')).find(x => x.tag === 'input');
  box.checked = false;
  box.onchange();
  await p.ids.get('rv-save').onclick();
  const { reviewed, replace } = p.of('routine_receive')[0].args;
  assert.equal(reviewed.routine.name, 'Web');
  assert.deepEqual([reviewed.answers, reviewed.memory, replace], [{ [need.key]: 'C:/Mi web' }, null, null]);
});

test('la contraseña que no se pudo guardar no pasa a la rutina que la reemplaza', async () => {
  const twins = [{ id: 'web', name: 'Web', same: false }];
  for (const how of ['reemplazar', 'eliminar']) {
    const p = await received(
      { twins, free: 'Web (2)' },
      {
        routine_secret: () => null,
        routine_receive: () => 'web',
        routine_delete: () => null,
        routine_start: () => 'e1',
        routine_runs: () => [],
      },
    );
    p.run("apart('web', 'clave', { value: 'mía', at: 0, why: 'almacén cerrado' })");
    if (how === 'reemplazar') {
      p.run("reviewing.replace = 'web'");
      await p.ids.get('rv-save').onclick();
      assert.equal(p.of('routine_receive')[0].args.replace, 'web');
    } else await p.run("removeRoutine('web', 'Web')");
    await settle();
    // Otra con el mismo identificador y la misma opción.
    await p.run("start('web', saved('web').memory.last)");
    await settle();
    assert.deepEqual([p.of('routine_secret').length, p.of('routine_start').length], [0, 1], how);
  }
});

test('una búsqueda que termina tarde no borra lo que escribiste después', async () => {
  for (const failed of [false, true]) {
    const p = page({
      think: ({ text }) => ({ title: text, action: 'Elegir', body: text }),
      state: () => ({ routines: [], favorites: [], recents: [], notes: [] }),
    });
    const q = p.ids.get('q');
    q.value = 'youtube gatos --r';
    const pending = p.run('go()');
    await settle();
    q.value = 'youtube perros';
    await q.oninput();
    const [call] = p.of('act');
    failed ? call.fail('Sin conexión') : call.ok('Listo');
    await pending;
    assert.equal(q.value, 'youtube perros');
    assert.match(texts(p.ids.get('answer')), /youtube perros/);
  }
});

test('YouTube espera al almacén y no roba el foco al terminar', async () => {
  const p = page({});
  const form = p.run('youtube()');
  const [status, label, row] = form.children;
  const [input] = label.children;
  const [save, drop, link] = row.children;
  assert.ok(input.disabled && save.disabled && drop.disabled);
  p.of('youtube_connected')[0].ok(false);
  await settle();
  assert.ok(!input.disabled && !save.disabled && drop.hidden);
  input.value = 'dato-inventado';
  form.onsubmit({ preventDefault() {} });
  assert.equal(input.value, '');
  assert.ok(input.disabled && save.disabled);
  link.focus();
  p.of('youtube_connect')[0].ok();
  await settle();
  assert.equal(active, link);
  assert.ok(label.hidden && !drop.hidden);
  assert.doesNotMatch(texts(status), /dato-inventado/);
  drop.onclick();
  assert.equal(p.of('youtube_connect')[1].args.key, null);
  p.of('youtube_connect')[1].ok();
  await settle();
  assert.ok(!label.hidden && drop.hidden);
});

test('actualizar consulta al pedirlo y solo descarga el paquete elegido', async () => {
  const p = page({
    think: () => ({ kind: 'update', action: 'Consultar' }),
    check_update: () => ({
      message: 'Versión disponible',
      packages: [{ name: 'ejemplo.deb', size: 3000000 }],
    }),
  });
  await p.run("$('q').value='actualizar'; think()");
  assert.equal(p.of('check_update').length, 0);
  await p.run('go()');
  assert.equal(p.of('download_update').length, 0);
  const buttons = () => all(p.ids.get('answer')).filter(n => n.tag === 'button');
  const get = buttons().find(b => b.textContent.includes('ejemplo.deb'));
  get.onclick();
  get.onclick();
  assert.equal(p.of('download_update').length, 1);
  const job = p.of('download_update')[0];
  assert.equal(job.args.name, 'ejemplo.deb');
  buttons()
    .find(b => b.textContent === 'Cancelar')
    .onclick();
  assert.equal(p.of('cancel_update')[0].args.id, job.args.id);
  job.fail('Descarga cancelada.');
  await settle();
  assert.match(texts(p.ids.get('answer')), /cancelada/);
  assert.equal(p.of('act').length, 0);
});

test('una consulta tardía no reemplaza lo que se escribió después', async () => {
  const p = page({
    think: ({ text }) =>
      text === 'actualizar' ? { kind: 'update', action: 'Consultar' } : { title: 'Otra cosa', body: 'Nueva' },
  });
  p.run("$('q').value='actualizar'; go()");
  await settle();
  await p.run("$('q').value='otra'; think()");
  p.of('check_update')[0].ok({ message: 'Tardía', packages: [] });
  await settle();
  assert.match(texts(p.ids.get('answer')), /Nueva/);
  assert.doesNotMatch(texts(p.ids.get('answer')), /Tardía/);
});

test('salir de la consulta cancela la descarga sin sustituir la nueva respuesta', async () => {
  const p = page({
    think: ({ text }) =>
      text === 'actualizar'
        ? { kind: 'update', action: 'Consultar' }
        : { title: 'Nuevo', body: 'Otro texto' },
    check_update: () => ({ message: 'Hay una versión', packages: [{ name: 'ejemplo.deb', size: 900 }] }),
    cancel_update: () => true,
  });
  await p.run("$('q').value='actualizar'; go()");
  all(p.ids.get('answer'))
    .find(n => n.tag === 'button' && n.textContent.includes('ejemplo.deb'))
    .onclick();
  await p.run("$('q').value='texto'; think()");
  assert.equal(p.of('cancel_update').length, 1);
  p.of('download_update')[0].fail('Descarga cancelada.');
  await settle();
  assert.match(texts(p.ids.get('answer')), /Otro texto/);
});
