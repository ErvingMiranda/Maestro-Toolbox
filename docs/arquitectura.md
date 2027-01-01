# Arquitectura

Maestro es una bandeja: recibe texto o un archivo, decide qué es y actúa. Esa decisión vive en un solo sitio, `crates/core`, y la usan igual el comando, la interfaz de terminal y la ventana. Si en la terminal algo es un color, en la ventana también.

Esta página explica las piezas y por qué son así. Para añadir una cosa nueva paso a paso, mira la [wiki](https://github.com/ErvingMiranda/Maestro-Toolbox/wiki/Arquitectura#añadir-una-cosa-nueva).

## Piezas

```mermaid
flowchart LR
    subgraph entradas["Entradas"]
        cli["crates/cli<br/>mst, maestro y TUI"]
        app["app<br/>ventana Tauri"]
    end
    subgraph nucleo["crates/core"]
        lib["detect y action"]
        calc["calc y formula"]
        md["markdown y formats"]
        eq["machine, space y apps"]
        rut["routines"]
        aca["academia"]
        lim["limits"]
        tex["tex"]
        store["store"]
        sys["system"]
    end
    cli --> lib
    app --> lib
    app --> md
    app --> aca
    app --> eq
    app --> rut
    app --> tex
    app --> lim
    lib --> calc
    lib --> aca
    lib --> eq
    lib --> rut
    lib --> lim
    lib --> store
    lib --> sys
    aca --> moodle["Moodle por HTTPS"]
    aca --> llavero["Almacén de credenciales"]
    lim --> codex["Codex, Copilot…"]
    tex --> motor["Tectonic, pdfLaTeX o XeLaTeX"]
    store --> disco["Archivos de texto"]
    eq --> win["Sistema operativo"]
    rut --> progs["Tus programas, Git y GitHub"]
    rut --> llavero
    sys --> so["Navegador y aplicaciones"]
```

| Ruta | Qué hace |
| --- | --- |
| `crates/core/src/lib.rs` | `enum Thing`: todo lo que Maestro entiende |
| `crates/core/src/detect.rs` | Decide qué es lo que llega |
| `crates/core/src/action.rs` | Qué se muestra (`describe`) y qué se hace (`run`) |
| `crates/core/src/calc.rs` | Cuentas |
| `crates/core/src/formula.rs` | Matemáticas escritas como en el cuaderno: su resultado o su LaTeX |
| `crates/core/src/markdown.rs` | Markdown a HTML seguro |
| `crates/core/src/formats.rs` | Código, CSV y cuadernos de Jupyter a HTML seguro |
| `crates/core/src/machine.rs` | Procesador, memoria, discos y programas |
| `crates/core/src/space.rs` | Medir carpetas y enviar a la Papelera |
| `crates/core/src/apps.rs` y `shortcut.rs` | Aplicaciones del menú Inicio y atajo de teclado, en Windows |
| `crates/core/src/routines.rs` | Qué es una rutina, cómo se guarda y qué recuerda de ella |
| `crates/core/src/routines/share.rs` | Compartirla e importarla: qué se quita, qué hay que adaptar y cómo se explica un error |
| `crates/core/src/routines/run.rs` y `steps.rs` | Ejecutarla: el orden, los servicios, los registros, detener y recoger |
| `crates/core/src/routines/git.rs` y `envs.rs` | Traer la versión elegida y darle una copia de trabajo aparte |
| `crates/core/src/routines/suggest.rs` | Los pasos que se proponen para un proyecto o un script |
| `crates/core/src/academia/` | Moodle: sesión, tareas, asistencia, descargas y entregas |
| `crates/core/src/limits.rs` | Qué agentes hay y cuánto queda de cada uno |
| `crates/core/src/limits/agents.rs` | Cómo se le pregunta a cada agente |
| `crates/core/src/claude.rs` | Conectar con la línea de estado de Claude Code sin quitar la que hubiera |
| `crates/core/src/media.rs` | Qué está sonando, en Windows |
| `crates/core/src/guide.rs` | La guía de «?». Una prueba comprueba que sus ejemplos se reconocen |
| `crates/core/src/tex.rs` | LaTeX a PDF con el motor instalado |
| `crates/core/src/store.rs` | Tema, estilo, notas, favoritas y recientes |
| `crates/core/src/search.rs` y `youtube.rs` | Buscar en Spotify, YouTube Music y YouTube, y elegir un video al azar |
| `crates/core/src/system.rs` | Abrir la ventana, el navegador u otra aplicación |
| `crates/core/src/say.rs` y `when.rs` | Respuestas largas y fechas en palabras |
| `crates/cli` | Los programas `mst` y `maestro`, y la interfaz con ratatui |
| `app/src/main.rs` | El arranque y los comandos generales de la ventana |
| `app/src/viewer.rs` y `academia.rs` | El visor y los comandos de Moodle |
| `app/src/machine.rs` y `apps.rs` | Los comandos de Equipo, Espacio y Apps |
| `app/src/routines.rs` | Los comandos de Rutinas |
| `app/src/home.rs` | Lo que suena, la guía y la conexión con Claude Code |
| `wiki/Formato-de-rutinas.md`, `docs/esquemas` y `docs/ejemplos` | El formato de una rutina, para personas, editores e IA. Van dentro del programa y una prueba comprueba que coinciden con él |
| `app/ui` | La ventana en HTML, CSS y JavaScript: un archivo por vista, sin framework ni empaquetador |

## Qué pasa con `mst apuntes.md`

```mermaid
sequenceDiagram
    actor P as Persona
    participant M as mst
    participant C as core
    participant V as maestro-app
    P->>M: mst apuntes.md
    M->>C: detect
    C-->>M: Doc
    M->>C: run
    C->>V: lanza el proceso y no espera
    M-->>P: terminal libre
    V->>C: Markdown a HTML
    V-->>P: documento
    loop mientras esté abierto
        V->>V: ¿cambió el archivo?
        V-->>P: vista actualizada
    end
```

## Decisiones

**Un `enum` en lugar de complementos.** `Thing` enumera todo lo que Maestro entiende. Al añadir un caso, el compilador señala lo que falta por cubrir. No hay registro, configuración ni interfaz para complementos porque nadie los necesita.

**`detect` es rápido y no tiene efectos.** Se ejecuta con cada tecla. No escribe, no usa la red y no toca rutas de red de Windows, porque solo con consultarlas se envían credenciales al otro equipo.

**El comando y la ventana son programas distintos.** `mst` responde sin cargar un motor web. Para ver un documento lanza `maestro-app`, que debe estar en su misma carpeta, y termina.

**Se consulta la fecha del archivo en lugar de vigilarlo.** Es barato, funciona igual en los tres sistemas y soporta los editores que guardan reemplazando el archivo.

**La ventana no usa framework.** Son unas pocas pantallas. Sin paso de compilación, lo que está en `app/ui` es lo que se ejecuta. KaTeX, Mermaid, highlight.js y las fuentes están en `app/ui/vendor` para funcionar sin conexión.

**Archivos de texto, no una base de datos.** El tema, las notas y los recientes caben en unos pocos archivos que puedes leer y editar. Los que se reescriben se guardan aparte y se renombran, para que un corte no los deje vacíos.

**El atajo de teclado es del acceso directo.** Windows ya permite dar una combinación a un acceso directo del menú Inicio. Escucharla nosotros obligaría a tener Maestro siempre abierto.

**Un tema es un color.** Océano, lavanda, café y noche son una línea cada uno: el CSS deriva la paleta con `oklch()` y limita la intensidad. Bosque y Atardecer están dibujados a mano.

**El disco se mide en memoria y en paralelo.** No hay índice guardado que pueda quedar viejo. Al salir de la vista se suelta todo.

**Una rutina es datos, no código.** Se guarda en un JSON que se puede leer, compartir y editar en la ventana. Hay cuatro tipos de paso y lo demás lo hacen los programas de cada persona, así que Maestro no necesita saber qué es un proyecto web o un cuaderno. Lo que se recuerda al usarla va en otro archivo, para que al compartirla no viaje nada personal.

**Una rutina compartida es la misma rutina con huecos.** No hay un formato de exportación aparte: en el lugar de cada dato propio queda `{falta:carpeta:Nombre}`, y al importar se pregunta por él. Una rutina con huecos se puede guardar y editar, pero `start` no la ejecuta. Lo privado se busca en el texto de todos los campos, no en una lista de campos «con rutas», porque aparece también en scripts, argumentos y valores iniciales. Una contraseña, en cambio, se reconoce por cómo se llama y no por su aspecto: juzgar el valor dejaba salir las cortas y las que llevan barras. Se prefiere quitar de más, porque se puede deshacer antes de guardar. La versión del formato va en `maestro` y solo sube si las rutinas anteriores dejaran de entenderse.

**Lo que tarda no es lo que falla.** Cada paso tiene su tiempo, y repetir es decisión de quien escribe la rutina: Maestro no sabe si hacer algo dos veces es inofensivo. Los reintentos se cuentan por paso, no por fase. Con el reloj no se distingue un programa que no arrancó de uno que se cayó mientras se usaba, así que un servicio puede decir que está listo: contesta en una dirección o escribe un texto. A partir de ahí no se repite. Al que no avisa solo se le puede dar un plazo, y es el mismo que ya tiene el paso: su paciencia.

**Un servicio solo puede despedirse cuando todo está listo.** Que un programa acabe con código 0 no dice por qué. Con la rutina en marcha, es alguien cerrando su ventana. Mientras quedan pasos, a esos pasos les falta algo con lo que contaban, así que es un fallo.

**Las versiones se preparan en un almacén propio.** Usar `git switch` o `git worktree add` en el repositorio de la persona cambiaría su carpeta, chocaría con las ramas abiertas en otro sitio y dejaría restos en su `.git`. Maestro tiene un clon sin carpeta por proyecto y saca de él copias en el commit exacto. En el mismo disco comparte los objetos con enlaces duros y apenas ocupa. Lo que no está confirmado se lee con un índice temporal, sin tocar el de la persona. Los ajustes de su repositorio que cambian lo que se descarga o cómo se escribe un archivo se leen cada vez y se dan a cada orden por el entorno. En el almacén no quedan escritos: pueden llevar credenciales, y lo leen también las versiones de fuera. Por eso mismo el almacén vuelve en cada uso a los ajustes con los que nació, con `origin` en el servidor y las ramas de la persona fuera de `refs/heads`: un paso que publique no llega a su carpeta ni publica otra cosa. Ahí solo pone la principal y las que se llamen `main`, `master` o `develop`, porque hay programas que se comparan con ellas por su nombre. Son las del servidor; la que no se vio allí se toma de la carpeta, solo para comparar. Quien usa el almacén toma antes un bloqueo de archivo que el sistema suelta si Maestro se corta; con él en la mano se pueden quitar sin riesgo los bloqueos que Git dejó a medias.

**Un paso se salta por su contenido.** Instalar dependencias es lo más lento. De cada paso de ejecutar con archivos de entrada se guarda un resumen de esos archivos, de la orden y de lo que vale cada dato que usa, incluida la versión; si coincide, no se repite. La nota se borra antes de hacer el paso y se escribe después, así que uno que se cortó no pasa por hecho; y con ella caen las de los pasos que escriben en la misma carpeta. Por eso se anota todo el que declara lo que deja, aunque se repita siempre: es la forma de saber quién escribió encima de quién. La regla es una: al terminar tiene que haber lo mismo que empezando de cero. Los que comparten carpeta se tratan como capas, y el resumen de cada una incluye los de las de debajo, así que quitar una, cambiarla o cambiar el orden invalida lo de encima. `settled` decide qué vale. Lo que sobra solo se quita suelto si su carpeta no existía hasta que lo puso ese paso, y eso se anota antes de darlo; si no, se rehace también lo de debajo. Es preferible instalar de más que terminar bien usando lo que dejó una opción apagada. Lo pendiente de quitar sigue anotado hasta que se quita, porque un archivo abierto puede impedirlo. Como el resumen es de la versión, no se usa si otro paso trajo o cambió esos archivos en la copia. Un servicio no se salta nunca: tiene que estar en marcha. Se conservan dos copias por rutina, lo justo para comparar dos versiones sin instalar en cada cambio.

**Una copia es de una ejecución hasta que no le queda nada por recoger.** Los pasos finales pueden depender de los archivos de esa versión. Qué copias están apartadas se deduce de lo pendiente que hay anotado en el disco, no de una marca aparte que podría quedarse vieja tras un corte. Por eso tampoco se dice que una ejecución terminó bien mientras le quede algo.

**Lo temporal tiene dueño.** Copiar escribe antes en un nombre que crea en ese momento y que no tenía nadie. Si falla, solo se borra ese. Unos restos con otro número son de otra copia o de un corte, y no se tocan. La carpeta de las copias de trabajo lleva escrito de qué Maestro es, porque un disco externo pasa de un equipo a otro, y dentro solo se borra lo que tiene el nombre que él pone. Quién es cada Maestro se decide una vez y se guarda junto a la caché, que Windows no sincroniza.

**Una opción es su identificador.** Con él se guardan su contraseña y lo último que se eligió, y lo leen los scripts, así que cambiar su texto no lo cambia. Cuando cambia, la ventana dice cuál era cuál y el núcleo mueve todo a la vez, o nada. Adivinarlo por el parecido entregaría una contraseña a otra opción. Vale igual para una que llegó y se corrige antes de guardarla, y para lo que quedó por recoger.

**Si encajan varias, elige la persona.** Vale para las rutinas con el mismo nombre, al ejecutar y al reemplazar, y para las ramas que se parecen. Ejecutar la que no era no tiene vuelta atrás.

**Lo que eliges vale desde el clic.** La ventana guarda en segundo plano y en fila, una por rutina, y ejecutar se pone en esa misma fila. Así una respuesta lenta no deshace un cambio posterior. Si una contraseña no se pudo guardar, lo que esperaba detrás no se ejecuta: usaría la anterior sin decirlo.

**Reemplazar es todo o nada.** La rutina nueva y una copia de la anterior quedan en el disco antes de tocar nada. Después van la Papelera, la memoria, las contraseñas y, lo último, el cambio de nombre. Si algo falla, se deshace en orden. Si se corta a mitad, la anterior está en la Papelera y la nueva nunca llegó a convivir con sus contraseñas.

**Detener es cerrar el árbol entero.** En Windows, cada programa entra en un Job Object que el sistema cierra con Maestro, aunque se corte. En macOS y Linux es un grupo de procesos, que se cierra al salir pero no si el sistema mata a Maestro de golpe. Así no hace falta buscar procesos por su nombre, que es como se cierran los ajenos.

**Los enlaces y documentos se abren sin pasar por una shell.** Un nombre de archivo raro es un argumento, nunca una orden.

## Fronteras de confianza

Lo que viene de fuera se trata como hostil hasta comprobarlo:

- **Documentos.** El HTML crudo de un Markdown se convierte en texto y los enlaces que no son web, correo o ancla se anulan. El HTML se muestra en un marco aislado, sin scripts ni red, y ese marco solo puede pedir el documento abierto en ese momento. Las imágenes solo se cargan desde rutas relativas al documento.
- **La página de la ventana.** Tiene una política de contenido (CSP) que impide cargar código ajeno, y solo puede pedir los comandos definidos en `app/src`.
- **Tus archivos.** La ventana solo puede mandar a la Papelera algo que esté dentro de lo que se acaba de medir. El núcleo vuelve a comprobarlo y rechaza discos, carpetas del sistema y las principales del usuario.
- **Aplicaciones.** Se abren por su identificador, y solo si están en la lista del menú Inicio.
- **Moodle.** Solo HTTPS y sin seguir redirecciones. Toda escritura sigue el orden plan, confirmación, comprobación. Un plan caduca a los diez minutos o si la tarea cambió, y dos procesos no pueden escribir a la vez.
- **Rutinas y código de fuera.** Un Pull Request de otro repositorio, o un commit que no está en ninguna rama conocida, se descarga pero no se ejecuta hasta que la persona lo autoriza para ese commit. Mientras no sea suyo, los controles personales se apagan, los secretos no se entregan y su copia de trabajo no se comparte con las versiones propias. Tampoco recibe credenciales ni los filtros de Git que solo están en ese proyecto, y `git push` a su servidor falla. Eso evita un descuido, no a un programa que se empeñe: una vez autorizado, se ejecuta con el usuario de la persona. Al leer un repositorio, Git va sin hooks, sin monitor de archivos y sin pedir contraseñas.
- **Una rutina importada.** Es un programa escrito por otra persona, así que importar solo lee: se muestran sus pasos completos, no se conserva ningún permiso ni la identidad que traiga, y al reemplazar una se olvidan sus contraseñas para que la nueva no las herede. Si traía una contraseña escrita, se quita y se dice.
- **Secretos de una rutina.** Van al almacén de credenciales, llegan al programa como variable de entorno y se tapan, midan lo que midan, en los registros, los avisos y el historial. El almacén es uno para todo el sistema, así que con `MAESTRO_HOME` llevan delante de qué carpeta de datos son: una prueba no puede leer ni borrar los de siempre.
- **LaTeX.** Un `.tex` es código. Se compila una copia, solo cuando la persona lo pide, sin escape a la shell y con un minuto como límite.

El resumen de riesgos está en [SECURITY.md](../SECURITY.md).

## Probar sin efectos

Dos variables de entorno permiten probar sin tocar tus datos ni abrir ventanas:

- `MAESTRO_HOME`: otra carpeta para notas, tema y recientes.
- `MAESTRO_UI_LOG`: en lugar de lanzar un programa, escribe en ese archivo qué habría lanzado.

```sh
MAESTRO_HOME=/tmp/maestro MAESTRO_UI_LOG=/tmp/lanzado.txt cargo run -- https://example.com
```
