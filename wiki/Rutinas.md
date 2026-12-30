Una rutina es una lista de pasos que se ejecuta con un botón: preparar un proyecto y abrirlo, lanzar tus scripts, copiar una carpeta o abrir de una vez todo lo que usas para estudiar. La creas una vez y después solo pulsas **Ejecutar**.

![Las rutinas en la ventana de Maestro](https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/assets/rutinas.png)

## Crear una

En **Rutinas**, pulsa **Nueva rutina** y elige por dónde empezar:

- **De un proyecto o un script.** Eliges una carpeta y Maestro propone los pasos según lo que encuentre: Node, Python, Rust o un script suelto. Tú los revisas antes de guardar. Si lo que eliges está dentro de un proyecto de Git, la rutina trabaja en una copia del proyecto entero y ejecuta ahí esa parte.
- **Abrir varias cosas a la vez.** Documentos, carpetas, enlaces y, en Windows, aplicaciones por su nombre.
- **Copia de seguridad.** Copia una carpeta a otro sitio con la fecha en el nombre.
- **Desde cero.** Un formulario en blanco, o [una rutina que ya existe](#importar-una-rutina).

Hay cuatro tipos de paso:

| Paso | Para qué |
| --- | --- |
| **Ejecutar un programa o un script** | Espera a que termine, y entonces cierra lo que ese programa dejara abierto. Puedes escribir el script ahí mismo |
| **Dejar un programa funcionando** | Un servidor, por ejemplo. La rutina sigue cuando responde |
| **Copiar un archivo o una carpeta** | El original no se toca y nunca se sobrescribe lo que ya exista. Los enlaces a otras carpetas no se siguen, y te dice cuáles quedaron fuera |
| **Abrir algo** | Un enlace, un documento, una carpeta o, en Windows, una aplicación. Un archivo que podría ejecutarse, no: para eso está el primero |

En cada paso puedes indicar cuándo se hace, si la rutina sigue aunque falle y cuánto puede tardar. Los pasos de **Al terminar, pase lo que pase** se hacen también si algo falla o la detienes. Si un programa que se quedó funcionando falla, o se cierra cuando todavía quedan pasos, la rutina se detiene y te dice cuál fue, salvo que marcaras **Seguir aunque falle**.

### Si algo arranca despacio

Un equipo cargado puede tardar el doble en abrir lo mismo. En **Más**, dentro de cada paso:

- **Minutos de paciencia** es lo que la rutina espera. Si no lo cambias, media hora para lo que tiene que terminar, cinco minutos para que un servidor conteste y un minuto para los pasos finales. En un script o un programa que añadió Maestro al proponerte los pasos son doce horas, porque quizá lo dejes abierto mientras lo usas. El tiempo que el equipo pasa suspendido no cuenta.
- **Si falla, repetirlo** lo intenta otra vez, las veces que digas. Va bien con descargas y con programas que se rinden solos si tardan en abrir. El número es el total de ese paso, falle cuando falle. No lo uses en un paso que envía o borra algo.

Mientras espera, el paso dice hasta cuándo.

Para un programa que se queda funcionando, di también cuándo **está listo**: la dirección donde contesta o, si no tiene una fija, `dice:` y un texto que escribe al estarlo, como `dice:Servidor listo`. Así Maestro sabe si no llegó a arrancar, y lo repite, o si se cerró mientras lo usabas, y no lo reabre. Sin eso solo puede mirar el reloj: si falla dentro de sus minutos de paciencia, cuenta como que no arrancó.

### Opciones antes de ejecutar

Una opción es algo que eliges cada vez: un interruptor, una lista, un texto, un archivo, una carpeta o una contraseña. Aparecen junto al botón, y un paso puede depender de ellas: «cargar los datos de ejemplo» solo si el interruptor está activado.

Maestro recuerda lo último que elegiste. Si repites varias combinaciones, guárdalas en **Configuraciones guardadas** y cambia de una a otra con un clic.

Puedes cambiar después el texto de una opción sin que nada se pierda. Si cambias su **Nombre dentro de los pasos**, Maestro lo cambia también en los pasos y en los scripts, y conserva su contraseña y lo que tenías elegido. Si quitas una de la que dependía un paso, ese paso no pasa a hacerse siempre por su cuenta: te avisa para que lo decidas tú. Con la rutina en marcha, o mientras se recoge lo de una anterior, ese nombre no se puede cambiar.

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

Los scripts reciben lo mismo como variables de entorno: `MAESTRO_CARPETA`, `MAESTRO_DATOS`, `MAESTRO_PUERTO_WEB` o `MAESTRO_DEMO`. Las contraseñas, no: solo llegan a donde escribas `{su_nombre}`. En los registros se tapan con •••; si es muy corta, tapará también otras palabras que la contengan.

## Mientras se ejecuta

![Una rutina en marcha](https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/assets/rutina.png)

La bolita marca por dónde va. Pulsa un paso para leer lo que escribió. Puedes cambiar de sección o ejecutar otra a la vez: un punto en la pestaña late mientras trabaja.

- **Detener** cierra solo los programas que abrió esa rutina y hace los pasos finales. Si abrió varias ventanas, cerrar una no cierra las demás.
- **Reiniciar** la detiene y vuelve a empezar con lo mismo.
- **Repetir este mismo commit** usa exactamente la misma versión, aunque la rama haya avanzado.
- Si cierras Maestro con rutinas en marcha, o con cambios sin guardar en el editor, te pregunta antes; en macOS, Cmd+Q sale sin preguntar. No queda nada funcionando por detrás, salvo lo que un programa separe a propósito, como Docker con sus contenedores.
- Si el equipo se apaga a mitad o un paso final falla, la tarjeta dirá **Sin recoger** y verás **Recoger lo que quedó** para hacer los que faltaron. Si falló porque estaba mal escrito, corrígelo antes: se usa la versión nueva. Si necesita una contraseña que ya no está guardada, te la pide en lugar de seguir sin ella. **Descartar** olvida esa ejecución sin hacerlos, y lo que dejara fuera de Maestro sigue ahí.

Marca la estrella para tenerla también en Inicio. Desde la terminal, `mst rutina` y parte de su nombre la ejecuta en la ventana, y `mst rutinas` las muestra todas. Si ya estaba en marcha, te la enseña en vez de abrir otra igual. Si encajan varias, no elige por ti: te dice cuáles son y cómo nombrar cada una.

## Elegir la versión de un proyecto

Si la rutina usa un repositorio de Git, antes de ejecutar eliges qué versión.

![Elegir una rama o un Pull Request](https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/assets/versiones.png)

- **Una rama.** Las favoritas y la principal van arriba. Al buscar, primero sale la que se llama justo así. Cada una dice si está **al día**, **en tu equipo**, **publicada** o abierta en otra carpeta.
- **Un Pull Request de GitHub**, por su número, su enlace o la lista de los abiertos.
- **Un commit**, pegando su identificador.

**Publicada** es lo que hay en el servidor, y Maestro la descarga al ejecutar. **En tu equipo** es tu copia, y puedes incluir también lo que todavía no confirmaste, si la tienes abierta en alguna carpeta.

### Tu carpeta no cambia

Maestro no cambia de rama en tu proyecto. Prepara la versión en una **copia de trabajo** propia, así que puedes ejecutar una rama que tienes abierta en otro sitio, o dos versiones a la vez para compararlas. Tus ramas, tus cambios sin confirmar y tu stash quedan como estaban.

Guarda las dos últimas copias de cada rutina con sus dependencias, y solo vuelve a instalar si cambian los archivos que indicaste o algo que use ese paso. En **Copias de trabajo** ves cuánto ocupan, las borras o eliges otro disco. Ahí Maestro crea su propia carpeta y solo borra lo que puso él.

Un disco externo sirve, con dos diferencias. Las copias ocupan bastante más, porque no pueden compartir archivos con tu proyecto y muchos discos externos gastan un bloque entero en cada archivo pequeño. Y si no está conectado, las rutinas que lo necesitan no empiezan y te lo dicen; si eliges otra carpeta mientras tanto, lo que había en él se queda ahí.

La copia se comporta como tu proyecto:

- **Tus ajustes de Git valen también en ella**, como los finales de línea o los filtros. Los que son para conectarse y pueden llevar una contraseña los usa solo Maestro: los pasos no los reciben.
- **Los archivos de Git LFS** llegan si tienes [Git LFS](https://git-lfs.com) instalado, también los que aún no publicaste.
- **Si un paso publica**, va al servidor de tu proyecto, nunca a tu carpeta. La copia está en un commit y no en una rama, así que di a cuál: `git push origin HEAD:mi-rama`. En el código de otras personas, `git push` a tu proyecto no funciona. No es una barrera: un programa que autorizaste puede publicar de otras formas.
- **La rama principal**, `main` o como se llame, es la del servidor. Sirve para los programas que miran qué cambió desde ella.
- **Lo que un paso hace en Git puede seguir ahí la próxima vez**, así que para crear una rama o una etiqueta usa `git checkout -B` y `git tag -f`. Lo que ponga con `git config` no se conserva: dalo en cada orden con `git -c`.
- **Si clonaste solo lo último** (`--depth 1`), elegir una versión publicada puede descargar mucho la primera vez.

Los submódulos de Git no se preparan. Si tu proyecto los usa, te avisa: sus carpetas estarán vacías.

Si a una ejecución le quedó algo por recoger, su copia se aparta con esa misma versión hasta que lo recojas o lo descartes en **Anteriores**. Mientras tanto, las demás usan otra.

### Código de otras personas

Ejecutar un proyecto es darle permiso a su código, también al instalar sus dependencias. Si la versión viene de fuera, como un Pull Request desde el repositorio de otra persona o un commit que no está en ninguna rama, Maestro se detiene **antes de ejecutar nada**, dice de quién es y qué cambia de lo que se ejecutaría, y espera tu respuesta.

El permiso vale para ese commit. Si suben otro, vuelve a preguntar. Las opciones con **Da acceso a datos míos** se apagan solas con código de fuera, las contraseñas no se le entregan, tampoco las que guardes en una opción de texto, y los pasos que copian o abren algo tuyo se saltan. Tampoco comparte copia de trabajo con tus versiones: lo que instale se queda en la suya.

> [!WARNING]
> Es una copia aparte, no una jaula: el código que autorizas se ejecuta con tu usuario y puede leer lo mismo que tú. Autoriza solo lo que hayas revisado.

## Compartir una rutina

Abre la rutina y pulsa **Compartir**. Hay dos maneras, y las dos dan un archivo `.maestro.json`:

![Compartir una rutina: lo que se quita del archivo](https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/assets/compartir.png)

| | Plantilla | Respaldo |
| --- | --- | --- |
| Para quién | Otra persona | Tú, en este equipo o en otro |
| Tus carpetas y programas | Se quitan, y se le piden a quien la reciba | Se conservan |
| Tu usuario y correos | Se quitan | Se conservan |
| El valor inicial de una opción con **Da acceso a datos míos** | Se quita, y se vuelve a pedir | Se conserva |
| Lo que elegiste, favorita y configuraciones | No van | Se conservan |
| Contraseñas | No van | No van |
| Permisos para código de fuera | No van | No van |

Antes de guardar ves una lista con lo que se quitó y de qué paso. Si algo no era privado, apaga su interruptor y se queda.

Una contraseña se reconoce por su nombre: el valor de `DB_PASSWORD` o de `--token` se quita aunque sea corto, lleve barras o parezca de ejemplo, y quien reciba la rutina escribirá la suya. Si el nombre engaña, como en `AUTH_MODE`, apaga su interruptor. En un script no se puede pedir: quedará un hueco que habrá que completar a mano, y Maestro te avisará de que lo repases, porque en un programa hay mil maneras de escribir una. Las que tienen la forma inconfundible de una credencial, como las de GitHub, no se pueden dejar.

> [!IMPORTANT]
> Maestro encuentra rutas, correos y contraseñas, también dentro de los scripts. Lo que escribiste con tus palabras, como un nombre propio en una descripción, solo lo reconoces tú. Tampoco puede saber que algo es una contraseña si nada lo dice, como en `x = "…"`, en la opción corta de un programa que no conoce, sin nada que la nombre (`net user ana …`) o si es el nombre de otra cosa (`{"miclave": 1}`): dale un vistazo con **Ver el archivo**.

**Ver como texto**, en el editor, es otra cosa: enseña la rutina tal como está, con tus carpetas. Sirve para retocarla, no para compartirla.

## Importar una rutina

Pulsa **Importar** en Rutinas y elige el archivo o pega su texto. También puedes soltarlo en la ventana. Vale un `.maestro.json` o cualquier `.json` con una rutina.

Maestro la lee y te la enseña **sin guardarla ni ejecutarla**:

![Revisar una rutina que llegó y elegir las carpetas propias](https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/assets/importar.png)

- **Adáptala a tu equipo.** Lo que venía de otro sitio, como la carpeta del proyecto, aparece con un botón para elegir el tuyo. Si dejas algo vacío, la rutina se guarda y su botón dirá **Adaptar** hasta que lo completes.
- **Si ya la tienes**, te quedas con las dos o reemplazas la tuya. Si hay varias con ese nombre, las ves con su carpeta y eliges cuál. La anterior va a la Papelera, y la nueva empieza sin sus permisos ni sus contraseñas. Si el cambio falla, la tuya se queda como estaba.
- **Qué hará.** En qué carpeta trabaja, con qué valor llega cada opción y los pasos uno a uno, con sus órdenes y scripts completos.
- **Qué falta instalar**, si usa un programa que no está en tu equipo.

Si una opción de contraseña traía su valor escrito, se quita y te lo dice. Los permisos que alguien dio en otro equipo no cuentan aquí. Si la rutina trae código de otra persona, Maestro te preguntará como siempre.

> [!IMPORTANT]
> Una rutina ajena puede ejecutar cualquier programa con tu usuario, igual que un script. Lee sus pasos antes de ejecutarla.

### Escribirla a mano o con una IA

En **Importar** tienes un ejemplo para guardar y cambiar, la explicación del formato y **Copiar la guía para una IA**: pégasela a la que uses, dile qué quieres y pega aquí lo que responda. El formato completo está en [[Formato de las rutinas|Formato-de-rutinas]].

## Dónde se guarda

| Qué | Dónde |
| --- | --- |
| Tus rutinas | `rutinas`, en [[tu carpeta de datos\|Temas-y-personalizacion#tus-datos-son-archivos-de-texto]] |
| Lo que elegiste, favoritas y configuraciones | `rutinas/memoria` |
| Las últimas 20 ejecuciones de cada una y lo que escribieron | `rutinas/historial` |
| Contraseñas | El almacén de credenciales de tu sistema |
| Copias de trabajo | `%LOCALAPPDATA%\Maestro\entornos`, `~/Library/Caches/Maestro/entornos` o `~/.cache/maestro/entornos`. Puedes cambiarlo |

## Si algo no va

- **«No encuentro el programa…»** Instálalo o escribe su ruta completa. Si acabas de instalarlo, vuelve a abrir Maestro. En macOS y Linux, lo que instalan `nvm`, `fnm`, `volta` o `asdf` solo se ve desde la terminal: aquí escribe la ruta completa, la que da `which npm`.
- **Un script con `&&`, `|` o `*` no funciona.** Los pasos no pasan por una terminal. Escríbelo como script, y elige con qué se interpreta.
- **«No está listo»** aunque el programa funciona. Revisa la dirección de **Está listo cuando responde**. Si solo tarda, [dale más tiempo](#si-algo-arranca-despacio).
- **Actualizaste Node o Python y lo que ya estaba instalado falla.** Maestro no nota ese cambio. Borra la copia en **Copias de trabajo** y se instalará de nuevo.
- **«Detener» tarda.** Si está copiando un archivo muy grande, espera a acabar ese archivo.
- **El botón dice «Adaptar».** Le falta una carpeta o un programa de tu equipo. Púlsalo y elígelos.
- **Una tarjeta dice que no se puede leer.** Si solo hay algo mal escrito, **Editar** la abre para corregirlo. Lo que recordaba de ella sigue ahí.
- **«No la eliminé, porque sus contraseñas se quedarían guardadas».** El almacén de tu sistema está cerrado. Ábrelo y repite.
- **«No conozco el campo…»** al importar. Está mal escrito o es de una versión más nueva de Maestro. Mira [[el formato|Formato-de-rutinas]].
- **Queda algo de Git a medias tras un corte.** No hace falta que hagas nada: Maestro lo repara en sus copias la próxima vez.
- **Hay un archivo o carpeta que acaba en `.maestro-parcial-1`.** Es una copia que se cortó a mitad, por ejemplo al apagarse el equipo. Puedes borrarlo.
- **Dos ventanas de Maestro.** Solo una ejecuta rutinas. En la otra puedes verlas.
- **El servidor pide identificarte.** Haz `git fetch` una vez en tu proyecto, en una terminal, para que Git recuerde tus credenciales.
- **Los Pull Requests no aparecen.** La lista funciona con proyectos de GitHub. Para ver los de uno privado, instala [GitHub CLI](https://cli.github.com) y ejecuta `gh auth login`.
- **En macOS o Linux, algo sigue abierto.** Al cerrar Maestro se cierran sus programas, pero si el sistema lo mata de golpe pueden quedar funcionando. Ciérralos desde el monitor de actividad.
