Una rutina es una lista de pasos que se ejecuta con un botón: preparar un proyecto y abrirlo, lanzar tus scripts, copiar una carpeta o abrir de una vez todo lo que usas para estudiar. La creas una vez y después solo pulsas **Ejecutar**.

![Las rutinas en la ventana de Maestro](https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/assets/rutinas.png)

## Crear una

En **Rutinas**, pulsa **Nueva rutina** y elige por dónde empezar:

- **De un proyecto o un script.** Eliges una carpeta y Maestro propone los pasos según lo que encuentre: Node, Python, Rust o un script suelto. Tú los revisas antes de guardar.
- **Abrir varias cosas a la vez.** Aplicaciones, documentos y enlaces.
- **Copia de seguridad.** Copia una carpeta a otro sitio con la fecha en el nombre.
- **Desde cero.** En blanco, o a partir de una rutina que te pasaron en un archivo.

Hay cuatro tipos de paso:

| Paso | Para qué |
| --- | --- |
| **Ejecutar un programa o un script** | Espera a que termine. Puedes escribir el script ahí mismo |
| **Dejar un programa funcionando** | Un servidor, por ejemplo. La rutina sigue cuando responde |
| **Copiar un archivo o una carpeta** | El original no se toca y nunca se sobrescribe lo que ya exista |
| **Abrir algo** | Un enlace, un documento, una carpeta o una aplicación |

En cada paso puedes indicar cuándo se hace, si la rutina sigue aunque falle y cuánto puede tardar. Los pasos de **Al terminar, pase lo que pase** se hacen también si algo falla o la detienes. Si un programa que se quedó funcionando se cierra solo, la rutina se detiene y te dice cuál fue, salvo que marcaras **Seguir aunque falle**.

### Opciones antes de ejecutar

Una opción es algo que eliges cada vez: un interruptor, una lista, un texto, un archivo, una carpeta o una contraseña. Aparecen junto al botón, y un paso puede depender de ellas: «cargar los datos de ejemplo» solo si el interruptor está activado.

Maestro recuerda lo último que elegiste. Si repites varias combinaciones, guárdalas en **Configuraciones guardadas** y cambia de una a otra con un clic.

### Datos que rellena Maestro

En los pasos puedes escribir nombres entre llaves y Maestro pone su valor:

| Escribes | Se convierte en |
| --- | --- |
| `{carpeta}` | La carpeta del proyecto, o la de su copia |
| `{datos}` | Una carpeta vacía solo para esta ejecución. Se borra al terminar |
| `{puerto.web}` | El puerto que llamaste `web`, u otro libre si está ocupado |
| `{rama}` y `{commit}` | La versión elegida |
| `{hoy}` y `{ahora}` | La fecha, y la fecha con la hora |
| `{ejecucion}` | Un nombre distinto cada vez |
| `{azar.clave}` | Un texto al azar, el mismo durante toda la ejecución |
| `{demo}` | El valor de tu opción `demo` |

Los scripts reciben lo mismo como variables de entorno: `MAESTRO_CARPETA`, `MAESTRO_DATOS`, `MAESTRO_PUERTO_WEB` o `MAESTRO_DEMO`. Las contraseñas, no: solo llegan a donde escribas `{su_nombre}`.

## Mientras se ejecuta

![Una rutina en marcha](https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/assets/rutina.png)

La bolita marca por dónde va. Pulsa un paso para leer lo que escribió. Puedes cambiar de sección o ejecutar otra a la vez: un punto en la pestaña late mientras trabaja.

- **Detener** cierra solo los programas que abrió esa rutina y hace los pasos finales.
- **Reiniciar** la detiene y vuelve a empezar con lo mismo.
- **Repetir este mismo commit** usa exactamente la misma versión, aunque la rama haya avanzado.
- Si cierras Maestro con rutinas en marcha, te pregunta antes. Nada queda funcionando por detrás.
- Si el equipo se apaga a mitad o un paso final falla, verás **Recoger lo que quedó** para hacer los que faltaron. Si falló porque estaba mal escrito, corrígelo antes: se usa la versión nueva. **Descartar** olvida esa ejecución sin hacerlos, y lo que dejara fuera de Maestro sigue ahí.

Marca la estrella para tenerla también en Inicio. Desde la terminal, `mst rutina` y parte de su nombre la ejecuta en la ventana, y `mst rutinas` las muestra todas.

## Elegir la versión de un proyecto

Si la rutina usa un repositorio de Git, antes de ejecutar eliges qué versión.

![Elegir una rama o un Pull Request](https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/assets/versiones.png)

- **Una rama.** Las favoritas y la principal van arriba. Cada una dice si está **al día**, **en tu equipo**, **publicada** o abierta en otra carpeta.
- **Un Pull Request de GitHub**, por su número, su enlace o la lista de los abiertos.
- **Un commit**, pegando su identificador.

**Publicada** es lo que hay en el servidor, y Maestro la descarga al ejecutar. **En tu equipo** es tu copia, y puedes incluir también lo que todavía no confirmaste.

### Tu carpeta no cambia

Maestro no cambia de rama en tu proyecto. Prepara la versión en una **copia de trabajo** propia, así que puedes ejecutar una rama que tienes abierta en otro sitio, o dos versiones a la vez para compararlas. Tus ramas, tus cambios sin confirmar y tu stash quedan como estaban.

Guarda las dos últimas copias de cada rutina con sus dependencias, y solo vuelve a instalar si cambian los archivos que indicaste. En **Copias de trabajo** ves cuánto ocupan, las borras o las llevas a otro disco.

### Código de otras personas

Ejecutar un proyecto es darle permiso a su código, también al instalar sus dependencias. Si la versión viene de fuera, como un Pull Request desde el repositorio de otra persona o un commit que no está en ninguna rama, Maestro se detiene **antes de ejecutar nada**, dice de quién es y qué cambia de lo que se ejecutaría, y espera tu respuesta.

El permiso vale para ese commit. Si suben otro, vuelve a preguntar. Las opciones con **Da acceso a datos míos** se apagan solas con código de fuera, las contraseñas no se le entregan y los pasos que copian o abren algo tuyo se saltan. Tampoco comparte copia de trabajo con tus versiones: lo que instale se queda en la suya.

> [!WARNING]
> Es una copia aparte, no una jaula: el código que autorizas se ejecuta con tu usuario y puede leer lo mismo que tú. Autoriza solo lo que hayas revisado.

## Compartir una rutina

Una rutina es un archivo de texto. En el editor, **Ver como texto** la muestra para copiarla, y **Desde cero** abre la que te pasen. Tus elecciones, configuraciones y contraseñas se guardan aparte y no viajan con ella.

> [!IMPORTANT]
> Una rutina ajena puede ejecutar cualquier programa con tu usuario, igual que un script. Lee sus pasos antes de ejecutarla.

```json
{
  "name": "Mi web",
  "about": "La prepara y la abre en el navegador.",
  "repo": "C:/Proyectos/mi-web",
  "ports": { "web": 5173 },
  "controls": [{ "id": "demo", "label": "Con datos de ejemplo", "kind": "switch", "default": "true" }],
  "steps": [
    { "label": "Instalar", "cmd": ["npm", "ci"], "inputs": ["package-lock.json"], "outputs": ["node_modules"] },
    { "label": "Cargar los datos", "cmd": ["npm", "run", "datos"], "when": [{ "control": "demo", "is": "true" }] },
    {
      "label": "Servidor",
      "kind": "serve",
      "cmd": ["npm", "run", "dev", "--", "--port", "{puerto.web}"],
      "ready": "http://localhost:{puerto.web}/"
    }
  ]
}
```

## Dónde se guarda

| Qué | Dónde |
| --- | --- |
| Tus rutinas | `rutinas`, en [[tu carpeta de datos\|Temas-y-personalizacion#tus-datos-son-archivos-de-texto]] |
| Lo que elegiste, favoritas y configuraciones | `rutinas/memoria` |
| Las últimas 20 ejecuciones de cada una y lo que escribieron | `rutinas/historial` |
| Contraseñas | El almacén de credenciales de tu sistema |
| Copias de trabajo | `%LOCALAPPDATA%\Maestro\entornos`, `~/Library/Caches/Maestro/entornos` o `~/.cache/maestro/entornos`. Puedes cambiarlo |

## Si algo no va

- **«No encuentro el programa…»** Instálalo o escribe su ruta completa. Si acabas de instalarlo, vuelve a abrir Maestro.
- **Un script con `&&`, `|` o `*` no funciona.** Los pasos no pasan por una terminal. Escríbelo como script, y elige con qué se interpreta.
- **«No está listo»** aunque el programa funciona. Revisa la dirección de **Está listo cuando responde**.
- **Queda algo de Git a medias tras un corte.** No hace falta que hagas nada: Maestro lo repara en sus copias la próxima vez.
- **Dos ventanas de Maestro.** Solo una ejecuta rutinas. En la otra puedes verlas.
- **El servidor pide identificarte.** Haz `git fetch` una vez en tu proyecto, en una terminal, para que Git recuerde tus credenciales.
- **Los Pull Requests no aparecen.** La lista funciona con proyectos de GitHub. Para ver los de uno privado, instala [GitHub CLI](https://cli.github.com) y ejecuta `gh auth login`.
- **En macOS o Linux, algo sigue abierto.** Al cerrar Maestro se cierran sus programas, pero si el sistema lo mata de golpe pueden quedar funcionando. Ciérralos desde el monitor de actividad.
