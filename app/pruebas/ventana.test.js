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
function node(tag) {
  const plain = {
    tag,
    children: [],
    dataset: {},
    hidden: false,
    value: '',
    returnValue: '',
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
  return new Proxy(plain, { get: (o, k) => (k in o ? o[k] : k === 'firstChild' ? o.children[0] : any) });
}
const texts = n =>
  typeof n === 'string' ? n : [n?.textContent, ...(n?.children ?? []).map(texts)].flat().join(' ');

function page(answers) {
  const ids = new Map(),
    calls = [];
  const document = {
    hidden: false,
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
    __TAURI__: { core: { invoke, convertFileSrc: x => x }, event: { listen() {} } },
  };
  const watcher = function () {
    return { observe() {}, unobserve() {}, disconnect() {} };
  };
  const world = vm.createContext({
    window,
    document,
    console,
    structuredClone,
    navigator: { clipboard: {} },
    Option: function () {
      return node('option');
    },
    ResizeObserver: watcher,
    IntersectionObserver: watcher,
    MutationObserver: watcher,
    matchMedia: () => ({ matches: false, addEventListener() {} }),
    setTimeout: () => 0,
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
    run: code => vm.runInContext(code, world),
    of: name => calls.filter(c => c.name === name),
  };
}
const settle = async () => {
  for (let i = 0; i < 20; i++) await null;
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
    const setup = c.args.setup ?? c.args.change?.setup;
    if (setup) disk.last = setup;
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
  assert.match(said([], []), /No encontré/);
  assert.doesNotMatch(said([], ['Todavía dice «ana»']), /No encontré/);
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
