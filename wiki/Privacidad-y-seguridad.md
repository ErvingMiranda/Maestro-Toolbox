Maestro no tiene telemetría, cuentas propias ni servidor. Lo que haces se queda en tu equipo.

## Con quién se comunica

| Cuándo | Con quién |
| --- | --- |
| Usas Academia | Tu Moodle, directamente y solo por HTTPS |
| Buscas con `spotify`, `ytmusic` o `youtube` | Tu navegador o la aplicación de Spotify abre la búsqueda con lo que escribiste. Maestro no se conecta |
| Añades `--r` a `youtube` o `ytmusic`, o guardas tu clave | La API de YouTube, de Google, con tu clave y lo que buscas |
| Abres un enlace | Tu navegador abre esa página |
| Pides `actualizar` | Maestro consulta la versión estable en GitHub, sin cuenta. Si eliges descargarla, pide también el paquete, el commit de la etiqueta y la atestación de su huella SHA-256. No envía tus archivos. |
| Ejecutas una rutina con un proyecto de Git, o actualizas sus ramas | El servidor de ese proyecto, con las credenciales que Git ya tenga. Para los Pull Requests, también GitHub: con tu sesión si tienes GitHub CLI, y sin identificarte si no |
| Pides `mst limites` | Los agentes de código que tengas instalados. Cada uno consulta a su propio servicio con su sesión |

Nada más. Ver documentos, calcular, tomar notas, medir el equipo, abrir aplicaciones y usar la demo de Academia funcionan sin conexión. Maestro no comprueba actualizaciones por su cuenta.

## Qué guarda y dónde

- **Notas, ajustes, favoritas y recientes**: archivos de texto en tu carpeta de datos. No están cifrados, así que no uses las notas para contraseñas. Mira [[Temas y personalización|Temas-y-personalizacion]].
- **Uso del equipo y tamaño de tus carpetas**: en ningún sitio. Se mide cuando lo pides y se olvida al cerrar la ventana.
- **Lo que está sonando**: en ningún sitio. En Windows, Inicio le pregunta al sistema el título, el artista y la carátula mientras lo tienes a la vista.
- **Token de Moodle**: en el almacén de credenciales del sistema, y solo si pediste recordar la sesión.
- **Dirección de tu Moodle y usuario**: en `academia.json`, en la misma carpeta de datos, si recordaste la sesión.
- **Clave de YouTube**: en el almacén de credenciales del sistema. Se quita en Ajustes o con `mst desconectar youtube`.
- **Contraseña de Moodle**: en ningún sitio.
- **Cuota de Claude Code**: porcentajes y horas, si [[conectaste Claude Code|Limites]]. Maestro cambia entonces una clave de su `settings.json`, con tu permiso, y deja una copia al lado.
- **Rutinas**: sus pasos, lo que elegiste y lo que escribieron las últimas 20 ejecuciones de cada una, en `rutinas`, dentro de la carpeta de datos. Las contraseñas de una rutina van al almacén de credenciales, se tapan en los registros y se borran con ella.
- **Copias de trabajo de tus proyectos**: en la caché de tu usuario. Las ves y las borras en Rutinas.
- **PDF compilados de LaTeX**: en la carpeta temporal del sistema. Al compilar, Maestro borra los que tengan más de una semana.

## Cómo se protege de un documento ajeno

- El HTML dentro de un Markdown se muestra como texto y los enlaces ejecutables se anulan.
- Los archivos HTML se ven aislados, con los scripts apagados y sin acceso a internet.
- Un Markdown solo puede cargar imágenes que estén junto a él. Ni internet ni carpetas de red.
- Mientras escribes, Maestro no consulta rutas de red como `\\servidor\carpeta`. Solo lo hace si pides abrir una. Windows podría enviar tus credenciales a ese servidor.
- Los enlaces solo se abren si son `http` o `https`. La única excepción es la búsqueda de Spotify, que arma el propio Maestro. Office se abre con tu aplicación; un ejecutable, nunca.
- LaTeX solo se compila cuando pulsas el botón.
- Un cuaderno de Jupyter se muestra con sus resultados guardados. No se ejecuta y el HTML que traiga se omite.

## Cómo se protegen tus archivos

- Borrar es siempre enviar a la Papelera, con confirmación.
- Solo se puede enviar algo que esté dentro de la carpeta que acabas de medir.
- Los discos, las carpetas del sistema y las principales de tu usuario están bloqueados.

## Cómo se protegen tus proyectos

- Con un proyecto de Git, una rutina prepara la versión elegida en una copia aparte. Tu carpeta, tus ramas, lo que no confirmaste y tu stash no cambian. Con una carpeta sin Git, los pasos trabajan en ella.
- Los ajustes de Git que pueden llevar una credencial los usa Maestro para descargar. No llegan a los pasos ni quedan escritos en la copia. La orden de un filtro sí llega a los pasos de tus versiones: no escribas una clave en ella.
- El código de fuera no se ejecuta, ni siquiera al instalar dependencias, hasta que lo autorizas. El permiso vale para ese commit. Ahí `git push` a tu proyecto no funciona, pero no es una barrera: un programa autorizado se ejecuta con tu usuario y puede publicar de otras formas.
- Lo que marcaste como personal y las contraseñas no llegan al código de fuera, tampoco si están en una opción de texto. Si un paso usa una contraseña y no se ve de dónde sale, tampoco recibe las opciones de texto que podrían serlo. Una que escribiste dentro de un paso, sí: ponla en una opción de contraseña.
- Los pasos nunca pasan por una terminal, así que un nombre raro es un argumento y no una orden.
- Detener una rutina cierra solo lo que ella abrió. Mira [[Rutinas|Rutinas#código-de-otras-personas]].

## Qué sale de tu equipo al compartir una rutina

Solo el archivo que tú guardes o copies. Maestro no lo envía a ningún sitio.

- **La plantilla** no lleva tus carpetas, tu nombre de usuario, correos, contraseñas ni lo que elegiste. Maestro los busca en todos los campos, también dentro de los scripts y en los valores iniciales, y te enseña qué quitó. Tampoco lleva el valor de las opciones marcadas como dato personal: se vuelve a pedir. Una contraseña la reconoce por cómo se llama o por lo que la rodea, así que en `x = "…"` no la vería. Tampoco puede entender tus frases: repasa los nombres y las descripciones.
- **El respaldo** es para ti. Conserva tus carpetas y tus configuraciones, y por eso lleva tu nombre de usuario. Las contraseñas no.
- **Ver como texto**, en el editor, muestra la rutina tal cual, con tus rutas. Para dársela a alguien usa **Compartir**.
- **Al importar** no se ejecuta nada. Los permisos para código de fuera no viajan en ningún caso: se vuelven a pedir en cada equipo.

## Cómo se protege tu Moodle

- Solo HTTPS, y las redirecciones se bloquean para que el token no acabe en otro sitio.
- Cada entrega se confirma antes y se comprueba después. Mira [[Academia|Academia#entregar-un-archivo]].

## Lo que no puede evitar

- Un programa malicioso que ya se ejecute con tu usuario puede leer lo mismo que tú, incluido el almacén de credenciales.
- Un documento LaTeX en el que confiaste y no debías puede leer tus archivos al compilar.
- Una rutina ejecuta programas con tu usuario. El código que autorices puede leer tus archivos, igual que si lo ejecutaras tú.
- La comprobación de procedencia en Maestro no sustituye la firma de código de Windows. Para descargar a mano, usa solo la [página de Releases](https://github.com/ErvingMiranda/Maestro-Toolbox/releases/latest).

## Encontré un fallo de seguridad

No abras un issue público. Usa el [reporte privado de GitHub](https://github.com/ErvingMiranda/Maestro-Toolbox/security/advisories/new). El proceso está en [SECURITY.md](https://github.com/ErvingMiranda/Maestro-Toolbox/blob/main/SECURITY.md).
