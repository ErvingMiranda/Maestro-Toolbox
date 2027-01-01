Esta es la referencia para escribir una rutina a mano o pedírsela a una IA. Si prefieres no ver código, en la ventana se crean con un formulario: mira [[Rutinas|Rutinas]].

Una rutina es un archivo JSON en UTF-8. Al compartirla se llama `algo.maestro.json`, y Maestro también acepta cualquier `.json` con el mismo contenido. **Importarla solo la lee**: la revisas, eliges lo que falte y decides si guardarla. Nunca se ejecuta sola.

Ayudas para escribirla:

- Un [ejemplo listo para cambiar](https://github.com/ErvingMiranda/Maestro-Toolbox/blob/main/docs/ejemplos/copia-de-seguridad.maestro.json). En Maestro: **Rutinas**, **Importar**, **Guardar un ejemplo**.
- Un [JSON Schema](https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/esquemas/rutina-1.json): una descripción del formato que entienden editores como Visual Studio Code. Si la primera línea de tu archivo es `"$schema"`, el editor completa los campos y marca los errores.
- `mst comprobar mi-rutina.maestro.json` dice si es válida y qué le falta en este equipo, sin guardarla ni ejecutarla.

## La más corta

```json
{
  "maestro": 1,
  "name": "Ponerme a estudiar",
  "steps": [{ "label": "Abrir el aula virtual", "kind": "open", "target": "https://moodle.example.test" }]
}
```

Solo son obligatorios `name` y `steps`, con un paso como mínimo. Lo que no escribas vale vacío. Un campo que no esté en esta página es un error, y Maestro dice en qué línea está.

## La rutina

| Campo | Tipo | Qué es |
| --- | --- | --- |
| `$schema` | texto | La dirección del esquema, para tu editor. Maestro la ignora y no la abre |
| `maestro` | número | Versión del formato: `1`. Si falta, se entiende que es la 1 |
| `name` | texto, **obligatorio** | Su nombre |
| `about` | texto | Para qué sirve, en una frase |
| `icon` | texto | Uno o dos caracteres para reconocerla. Vacío, sus iniciales |
| `repo` | texto | La carpeta de un proyecto Git. Mira [dónde trabaja](#dónde-trabaja) |
| `folder` | texto | Sin `repo`, la carpeta donde se ejecutan los pasos |
| `ports` | objeto | Los [puertos](#puertos) que necesita |
| `controls` | lista | Las [opciones](#opciones) que se eligen antes de ejecutar |
| `steps` | lista, **obligatorio** | Los [pasos](#pasos), en orden |
| `finally` | lista | Los [pasos finales](#pasos-finales) |
| `memory` | objeto | Solo en los respaldos: opciones y configuraciones guardadas. No lo escribas a mano |

No escribas `id`. Lo pone Maestro al guardarla, y el que llegue en un archivo se descarta.

### Dónde trabaja

- **Con `repo`**, antes de ejecutar se elige una rama, un Pull Request o un commit. Maestro prepara esa versión en una copia aparte y los pasos trabajan en ella. La carpeta original no cambia.
- **Con `folder`**, los pasos trabajan directamente en esa carpeta.
- **Sin ninguna**, en una carpeta desechable que se borra al terminar.

Si están las dos, manda `repo`.

### Puertos

```json
"ports": { "web": 5173, "api": 8000 }
```

Es el nombre de cada puerto y el número preferido. Si está ocupado, Maestro usa otro libre; con `0`, cualquiera. En los pasos escribe siempre `{puerto.web}`, nunca el número: así la rutina funciona aunque cambie. El nombre lleva solo minúsculas, números y guiones bajos.

## Opciones

Cada elemento de `controls` es algo que se elige junto al botón de ejecutar.

| Campo | Tipo | Qué es |
| --- | --- | --- |
| `id` | texto, **obligatorio** | Cómo se nombra en los pasos. Minúsculas sin tilde, números y guiones bajos, con alguna letra y sin repetir. No puede ser un [marcador de Maestro](#marcadores) ni, si hay un puerto `web`, `puerto_web` |
| `label` | texto, **obligatorio** | Lo que se lee |
| `help` | texto | Una explicación debajo |
| `kind` | texto | Uno de los de abajo. Si falta, `switch` |
| `default` | texto | Con qué empieza. **Siempre entre comillas**: `"true"`, no `true`. Si la opción no puede valer eso, Maestro lo quita y lo dice |
| `options` | lista | Lo que ofrece una `choice`: `{ "value": "es", "label": "Español" }`. Cada `value` debe ser distinto |
| `personal` | sí o no | Da acceso a datos de quien la ejecuta. Con código de otras personas se apaga sola, y al compartir se quita el `default` de un texto, un archivo o una carpeta |

| `kind` | Qué muestra | Qué vale |
| --- | --- | --- |
| `switch` | Un interruptor | `true` o `false` |
| `choice` | Una lista. Necesita `options` | El `value` elegido. Si `default` no está en la lista, el primero |
| `text` | Un campo | Lo escrito |
| `file` | Un archivo | Su ruta |
| `folder` | Una carpeta | Su ruta |
| `secret` | Una contraseña | Lo que la persona guardó en el almacén de su sistema. No admite `default` y nunca se escribe en el archivo. No sirve para una [condición](#condiciones) |

Si un paso usa un archivo, una carpeta o un secreto y no se ha elegido, la rutina no empieza y dice cuál falta. Uno que lee `MAESTRO_…` en su script también lo usa. Para que sea voluntario, añade un interruptor y pon ese paso con `when`.

## Pasos

Estos campos valen en todos los pasos:

| Campo | Tipo | Qué es |
| --- | --- | --- |
| `label` | texto, **obligatorio** | Lo que se lee mientras se hace |
| `kind` | texto | `run`, `serve`, `copy` u `open`. Si falta, `run` |
| `when` | lista | Las [condiciones](#condiciones) para hacerlo |
| `optional` | sí o no | Con `true`, si falla la rutina sigue |

Cada tipo tiene además los suyos. Uno que no use, como `target` en un paso `run`, se quita al guardar.

### `run`: ejecutar un programa

Espera a que termine. Si acaba con un código distinto de 0, falla y la rutina se detiene. Al terminar se cierra también lo que dejara abierto: para algo que tiene que seguir, usa [`serve`](#serve-dejar-un-programa-funcionando).

| Campo | Tipo | Qué es |
| --- | --- | --- |
| `cmd` | lista de textos, **obligatorio** | El programa y cada argumento por separado |
| `script` | texto | Código para no necesitar otro archivo. Mira [scripts](#scripts) |
| `dir` | texto | Dónde se ejecuta, dentro del proyecto. Vacío, su raíz |
| `env` | objeto | Variables de entorno: `{ "MODO": "local" }` |
| `limit` | número | Segundos de paciencia. Mira [lo que tarda](#lo-que-tarda-o-falla) |
| `retries` | número | Veces que se repite si falla, hasta 10 |
| `inputs` | lista de textos | Con `repo`: si estos archivos no cambiaron, el paso se salta |
| `outputs` | lista de textos | Con `repo`: lo que deja preparado. Se conserva entre versiones, salvo que esta vez no toque |

`cmd` **no pasa por una terminal**. No funcionan `&&`, `|`, `>`, `*` ni `$HOME`, y no hace falta escapar espacios:

```json
{ "label": "Instalar", "cmd": ["npm", "ci"], "dir": "frontend" }
```

El programa puede ser un nombre que esté en el PATH, una ruta completa o una ruta dentro del proyecto, como `.venv/Scripts/python.exe`. Un archivo `.py`, `.js`, `.mjs`, `.cjs`, `.ps1` o `.sh` se abre con su intérprete, sin que lo indiques. Donde Python solo se llama `python3`, `python` también lo encuentra, y al revés.

`inputs` y `outputs` sirven para no instalar dependencias cada vez. Solo cuentan en los pasos `run` de `steps`: en los demás no hacen nada. Son rutas dentro del proyecto, sin `..` ni `./` delante, y `inputs` necesita `outputs`:

```json
{ "label": "Instalar", "cmd": ["npm", "ci"], "inputs": ["package-lock.json"], "outputs": ["node_modules"] }
```

El paso se repite si cambia uno de esos archivos, la orden o el valor de algo que use: una opción, `{rama}`, `{commit}`, un puerto o su variable `MAESTRO_…`. Con `{datos}`, `{ejecucion}`, `{ahora}` o `{azar…}` se repite siempre. Si un script que está en un archivo lee esas variables, Maestro no lo ve: pásalas en `env` para que cuenten. Tampoco nota que actualizaste Node o Python: para volver a instalar, se borra la copia en **Copias de trabajo**.

Tampoco se salta si falta algo de `outputs`, si falló o se cortó la vez anterior, si otro paso trajo o modificó sus `inputs` o si cambia archivos que la versión ya trae.

Saltar pasos no cambia el resultado: queda lo mismo que saldría empezando de cero. Varios pasos pueden dejar cosas en la misma carpeta, como instalar primero y añadir algo después. Van uno encima de otro:

- Si cambia el de abajo, o el orden, se repiten también los de encima.
- Si cambia el de encima y lo suyo está en una carpeta que creó él, como `node_modules/.cliente`, se rehace solo ese. Si esa carpeta ya la había creado el de abajo, se rehacen los dos.
- Lo que dejó un paso que esta vez no toca por sus condiciones se quita, también si es un paso `copy`. Así no queda nada de una opción que apagaste.
- Si un paso usa algo que trae un paso `copy`, se repite siempre. Y con él, lo que deje cosas en su misma carpeta.

Para eso Maestro se fía de `outputs`, así que escríbelo en todos los pasos que dejan algo, aunque se repitan siempre. Un paso con `outputs` y sin `inputs` trabaja sobre lo que ya dejó: sirve para una compilación que aprovecha la anterior. Si encima hay otro con `inputs` que escribe en la misma carpeta, se empieza de cero cada vez. Para seguir aprovechándola, haz que el de encima deje lo suyo en una carpeta que cree él, como `x/extra`. Con `inputs` en los dos solo se salta cuando no cambió nada.

Los nombres de `inputs` cuentan con sus mayúsculas. Si uno no existe en esa versión, la rutina sigue y te avisa: no podría enterarse de sus cambios.

### `serve`: dejar un programa funcionando

Para servidores y aplicaciones con ventana. Tiene los campos de `run`, salvo `inputs` y `outputs`, y uno más:

| Campo | Tipo | Qué es |
| --- | --- | --- |
| `ready` | texto | Cómo se sabe que está listo: una dirección web, `equipo:puerto` o `dice:` y un texto que escribe |

- Con `ready`, la rutina espera a que conteste. Una dirección web vale con cualquier respuesta por debajo de 500, y `localhost:5432`, con que acepte la conexión. Si ya había algo respondiendo ahí, el paso falla sin tocarlo.
- Con `dice:Servidor listo`, espera a que escriba una línea con ese texto. Sirve para lo que no tiene una dirección fija. Mayúsculas y tildes cuentan. En Python, usa `print("…", flush=True)`: si no, el texto puede quedarse guardado y no llegar.
- Sin `ready`, se da por abierto si sigue vivo tras un segundo.
- La rutina queda **en marcha** hasta que la detienes o se cierran todos sus programas.
- Si uno se cierra con error, la rutina se detiene y dice cuál fue. Con `optional`, sigue con los demás.
- Mientras quedan pasos por hacer, cerrarse sin errores también es un fallo: los siguientes contaban con él. Con todo listo, es que cerraste su ventana. Un lanzador que abre otra cosa y termina no sirve aquí: usa la opción que lo hace esperar, como `code --wait .` o `postgres -D datos`, u `open` si no hace falta controlarlo.

Maestro cierra al terminar todo lo que abrió, con sus descendientes, salvo lo que un programa separa a propósito. No añadas pasos para matar procesos. Un programa que deja algo por su cuenta, como Docker con sus contenedores, sí necesita un [paso final](#pasos-finales) que lo recoja.

### `copy`: copiar

| Campo | Tipo | Qué es |
| --- | --- | --- |
| `from` | texto, **obligatorio** | Un archivo o una carpeta |
| `to` | texto, **obligatorio** | La ruta de la copia, con su nombre |

El original no se toca. Si `to` ya existe, falla en lugar de reemplazarlo: añade `{ahora}` para que sea distinto cada vez. `to` no puede estar dentro de `from`. Los enlaces a otras carpetas o archivos no se copian, y la rutina dice cuáles eran.

### `open`: abrir

| Campo | Tipo | Qué es |
| --- | --- | --- |
| `target` | texto, **obligatorio** | Un enlace `http` o `https`, un documento, una carpeta o, en Windows, el nombre de una aplicación |

Es como hacer doble clic: Maestro no espera ni lo cierra después. Abre documentos de texto y de Office, PDF, imágenes, audio, vídeo, código y archivos comprimidos. Lo que podría ejecutarse, no: eso es un paso `run`. Para un programa que quieras controlar, usa `serve`.

### Condiciones

```json
"when": [{ "control": "demo", "is": "true" }, { "control": "idioma", "is": "es" }]
```

El paso se hace si **todas** se cumplen. `control` es el `id` de una opción que no sea una contraseña, e `is`, el valor exacto que debe tener, siempre entre comillas. Tiene que ser uno que pueda valer: `"true"` o `"false"` en un interruptor, o un `value` de la lista. No hay «o»: para eso, escribe dos pasos.

### Pasos finales

Los de `finally` se hacen siempre, también si algo falló o la persona la detuvo, y después de cerrar los programas. Úsalos para recoger. Admiten `run`, `copy` y `open`, pero no `serve`.

Hazlos de manera que se puedan repetir: si el equipo se apagó a mitad, Maestro los vuelve a ofrecer. Y que no fallen si no hay nada que recoger.

## Marcadores

Entre llaves, Maestro pone su valor:

| Marcador | Qué vale |
| --- | --- |
| `{carpeta}` | Donde trabaja la rutina |
| `{datos}` | Una carpeta vacía de esta ejecución. Se borra al terminar |
| `{puerto.nombre}` | El puerto que se usa esta vez |
| `{mi_opcion}` | El valor de la opción con ese `id` |
| `{rama}` y `{commit}` | La versión elegida. Sin `repo`, vacíos |
| `{hoy}` y `{ahora}` | `2026-01-31` y `2026-01-31_18-05-00` |
| `{ejecucion}` | Un nombre distinto en cada ejecución |
| `{azar.nombre}` | Un texto al azar, el mismo durante toda la ejecución. No aparece en los registros. Si se recoge después de un corte vale otra cosa: para dar nombre a algo que un paso final tiene que quitar, usa `{ejecucion}` |

Funcionan en `cmd`, los valores de `env`, `dir`, `ready`, `from`, `to` y `target`. En los demás campos son texto normal.

Los nombres van en minúsculas: `{Curso}` es un error si hay una opción `curso`. Uno que no exista también. `{"a":1}`, `{}`, `{3}` y `${HOME}` no parecen marcadores y se quedan como están, igual que uno que empiece por un número, si ninguna opción se llama así. Para escribir `{algo}` tal cual, dobla las llaves: `{{algo}}`.

### Scripts

Con `script`, el primer texto de `cmd` dice con qué se interpreta: `python`, `python3`, `py`, `node`, `powershell`, `pwsh`, `bash` o `sh`. Los demás son argumentos.

```json
{
  "label": "Contar los apuntes",
  "cmd": ["python"],
  "script": "import os, pathlib\ncarpeta = pathlib.Path(os.environ['MAESTRO_CARPETA'])\nprint(len(list(carpeta.glob('*.md'))), 'apuntes')\n"
}
```

Dentro de un script **no se rellenan marcadores**. Los mismos valores llegan como variables de entorno, en mayúsculas y con guion bajo en lugar de punto: `MAESTRO_CARPETA`, `MAESTRO_DATOS`, `MAESTRO_PUERTO_WEB` o `MAESTRO_DEMO`. Los secretos y `{azar…}` no llegan solos, y en los registros se tapan. Si el script los necesita, pásalos tú: `"env": { "CLAVE": "{mi_secreto}" }`. `MAESTRO_HOME` y `MAESTRO_UI_LOG` son del propio Maestro: una opción con ese nombre solo llega como marcador.

`node` lo ejecuta como módulo (`import`, no `require`). Elige `python` o `node` si quieres que funcione en Windows, macOS y Linux.

### Lo que tarda o falla

| Paso | `limit` si no lo escribes | Al agotarse |
| --- | --- | --- |
| `run` | 1800, media hora | Se cierra el programa y el paso falla |
| `serve` con `ready` | 300, cinco minutos para estar listo. Después no hay límite | Igual |
| `serve` sin `ready` | 300. No se cierra: es hasta cuándo fallar cuenta como no haber arrancado | Sigue funcionando |
| En `finally` | 60 | Igual, y podrás repetirlo |

Sube `limit` si algo va lento de verdad: instalar en un equipo modesto o un servidor que compila antes de contestar.

`retries` repite el paso si falla, con un respiro de dos segundos. Es el total del paso: con `"retries": 1` arranca como mucho dos veces. En un `serve`, solo cuando no llega a arrancar: se cierra antes de estar listo o, sin `ready`, falla antes de que pase su `limit`. Si el programa se rinde solo a los 90 segundos, su `limit` tiene que ser mayor. Con `ready`, lo que falle después de estar listo no se repite. Úsalo si repetirlo no estropea nada, como una descarga. No lo pongas en un paso que envía o borra algo.

## Huecos: lo que cambia en cada equipo

Una rutina para compartir no debe llevar tus carpetas. Escribe un hueco, y Maestro lo pedirá al importarla:

| Hueco | Qué pide |
| --- | --- |
| `{falta:carpeta:Mi proyecto}` | Una carpeta |
| `{falta:archivo:La base de datos}` | Un archivo |
| `{falta:texto:Tu correo}` | Un dato |
| `{falta:secreto:Clave de la API}` | Una contraseña. En un campo con marcadores se convierte en una opción `secret`. En un script no se puede rellenar: hay que pasarla con `env` |

El último trozo es el nombre que verá la persona. Valen en cualquier texto, incluidos `repo`, `folder`, `default` y `script`. El mismo hueco en varios sitios se contesta una vez. Se puede guardar una rutina con huecos, pero no ejecutarla.

Para algo que se elige a menudo, mejor una opción de tipo `file` o `folder` sin `default`.

## Lo que no se puede

- Escribir contraseñas. Usa una opción `secret`. Con código de otras personas no se entrega, y una escrita tal cual en un paso sí le llegaría.
- Repetir pasos en bucle, hacer dos a la vez o que un paso lea el resultado de otro. Para compartir algo entre pasos, déjalo en un archivo dentro de `{datos}`.
- Contestar preguntas: los programas no tienen teclado. Pásales la opción para no preguntar, como `--yes`.
- Ver el progreso de una barra que se redibuja. En el registro queda cada línea.

## Tres ejemplos

### Una web con datos de ejemplo

```json
{
  "$schema": "https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/esquemas/rutina-1.json",
  "maestro": 1,
  "name": "Mi web",
  "about": "Prepara la web en la versión que elijas y la abre en el navegador.",
  "repo": "{falta:carpeta:El proyecto de la web}",
  "ports": { "web": 5173 },
  "controls": [{ "id": "demo", "label": "Con datos de ejemplo", "kind": "switch", "default": "true" }],
  "steps": [
    {
      "label": "Instalar las dependencias",
      "cmd": ["npm", "ci"],
      "inputs": ["package.json", "package-lock.json"],
      "outputs": ["node_modules"],
      "retries": 1
    },
    { "label": "Cargar los datos", "cmd": ["npm", "run", "datos"], "when": [{ "control": "demo", "is": "true" }] },
    {
      "label": "Servidor",
      "kind": "serve",
      "cmd": ["npm", "run", "dev", "--", "--port", "{puerto.web}"],
      "ready": "http://localhost:{puerto.web}/",
      "limit": 600
    },
    { "label": "Abrir en el navegador", "kind": "open", "target": "http://localhost:{puerto.web}/" }
  ]
}
```

### Una copia de seguridad

```json
{
  "maestro": 1,
  "name": "Copia de los apuntes",
  "controls": [
    { "id": "origen", "label": "Qué carpeta", "kind": "folder" },
    { "id": "destino", "label": "Dónde guardarla", "kind": "folder" }
  ],
  "steps": [{ "label": "Copiar", "kind": "copy", "from": "{origen}", "to": "{destino}/Apuntes {ahora}" }]
}
```

### Un servicio con contraseña que hay que recoger

```json
{
  "maestro": 1,
  "name": "Base de datos de pruebas",
  "ports": { "db": 5432 },
  "controls": [
    { "id": "clave", "label": "Contraseña de la base de datos", "kind": "secret" },
    {
      "id": "version",
      "label": "Versión de PostgreSQL",
      "kind": "choice",
      "default": "17",
      "options": [{ "value": "17", "label": "17" }, { "value": "16", "label": "16, la anterior" }]
    }
  ],
  "steps": [
    {
      "label": "PostgreSQL",
      "kind": "serve",
      "cmd": [
        "docker", "run", "--rm", "--name", "pruebas-{ejecucion}",
        "-p", "127.0.0.1:{puerto.db}:5432", "-e", "POSTGRES_PASSWORD", "postgres:{version}"
      ],
      "env": { "POSTGRES_PASSWORD": "{clave}" },
      "ready": "127.0.0.1:{puerto.db}"
    }
  ],
  "finally": [
    { "label": "Quitar el contenedor", "cmd": ["docker", "rm", "--force", "pruebas-{ejecucion}"], "optional": true }
  ]
}
```

## Antes de darla por buena

1. `mst comprobar mi-rutina.maestro.json` no da errores.
2. No lleva rutas de tu equipo, contraseñas ni datos de nadie. Si la creaste en Maestro, **Compartir** los busca y los cambia por huecos.
3. Cada puerto se escribe con `{puerto.…}` y lo temporal va en `{datos}`.
4. Lo que se queda funcionando es `serve`, y lo que deja algo fuera tiene su paso en `finally`.
5. Los nombres de pasos y opciones se entienden sin leer el código.

## Versiones del formato

El número de `maestro` solo sube si las rutinas de antes dejaran de entenderse. Un Maestro que encuentre un número mayor que el suyo no la abre a medias: pide que lo actualices. Un campo nuevo no sube el número, así que una rutina reciente puede dar «no conozco el campo» en un Maestro antiguo. También se arregla actualizando.
