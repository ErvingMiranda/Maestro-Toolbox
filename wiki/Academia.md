Academia reúne lo que tienes pendiente en Moodle. Habla directamente con el sitio de tu institución, sin un servidor intermedio.

![Academia con datos de ejemplo](https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/assets/academia.png)

## Probar sin cuenta

```powershell
mst tareas demo
```

Muestra tareas inventadas y no se conecta a nada. En la ventana, es el botón **Ver ejemplo**.

## Conectar

1. Escribe `mst conectar`, o abre Academia en la ventana.
2. Pon la dirección de tu Moodle. Tiene que empezar por `https://` e incluir la subcarpeta si la hay, por ejemplo `https://moodle.example.test/campus`.
3. Escribe tu usuario y tu contraseña.
4. Deja marcado **Recordar la sesión en este equipo** si quieres usar `mst tareas` y `mst asistencia` desde la terminal. Sin esa casilla, la sesión dura lo que dure abierta la ventana.

La contraseña se usa una vez, para pedirle a Moodle un token, y no se guarda. Un token es una llave que solo sirve para ese sitio y ese usuario. Si eliges recordar la sesión, el token va al almacén de credenciales de tu sistema: el Administrador de credenciales en Windows, el Llavero en macOS o Secret Service en Linux.

### Si no puedes entrar

- **Tu Moodle debe tener activado el servicio móvil**, el mismo que usa la aplicación oficial de Moodle. Lo decide tu institución. Si está apagado, Maestro no puede conectarse.
- **El inicio de sesión único (SSO) no está soportado.** Si tu institución te lleva a otra página para entrar, por ejemplo la de Microsoft o Google, usa Moodle en el navegador.
- **No se siguen redirecciones.** Usa la dirección final que ves en el navegador, no un atajo que lleve a ella.

## Qué puedes hacer

- Ver tus tareas pendientes ordenadas por vencimiento, con las que se pasaron de fecha aparte.
- Distinguir un borrador guardado de una entrega enviada.
- Leer el enunciado y descargar los adjuntos.
- Subir un archivo a una tarea individual que aún no tenga nada, o enviar el borrador que ya guardaste.
- Consultar tu asistencia por curso, con el porcentaje que calcula Moodle y cuántas sesiones van. Un 0% no siempre son faltas: Moodle también lo da si tu docente pasa lista sin puntuarla. Compruébalo en **Abrir en Moodle**.

## Qué no puedes hacer

- **Entregas en grupo.** Se abren en Moodle, para no cambiar algo que afecta a tus compañeros.
- **Reemplazar una entrega.** Si la tarea ya tiene un borrador o una entrega, los cambios se hacen en Moodle, para no pisar lo que había.
- **Entregas de texto en línea u otros tipos.** Solo archivos, de uno en uno.
- **Archivos de más de 64 MB**, ni al subir ni al descargar. Usa Moodle.
- **Ver faltas por fecha.** El resumen cuenta sesiones registradas por el docente y sesiones programadas. Tu detalle está en Moodle.
- **Cuestionarios, foros y mensajes.** Academia trata tareas y asistencia.
- **Saltarse permisos.** Solo ves y haces lo que tu cuenta ya puede en Moodle.

Cuando algo no se puede, la tarea explica el motivo y te ofrece **Abrir en Moodle**.

## Entregar un archivo

Maestro no escribe nada en Moodle sin que lo aceptes.

1. En la ventana, abre la tarea y pulsa **Subir archivo…**, o **Enviar borrador…** si ya tienes uno guardado.
2. Maestro muestra el curso, la tarea, los archivos y **qué va a pasar**: si guardar deja un borrador o si ya cuenta como entrega final. Depende de cómo configuró la tarea tu docente.
3. Si la tarea pide aceptar una declaración, por ejemplo de autoría, tienes que marcarla tú.
4. Confirma.
5. Maestro vuelve a preguntar a Moodle y comprueba que quedó como prometió.

Si la tarea cambió entre el paso 2 y el 4, o pasaron más de diez minutos, la confirmación deja de valer y hay que prepararla de nuevo.

Desde la terminal solo se consulta. Para descargar o entregar hace falta la ventana.

> [!IMPORTANT]
> Si Maestro dice que no pudo comprobar el resultado, mira la tarea en Moodle antes de repetir. Puede que la entrega sí haya llegado.

En una entrega que importe, dale un vistazo a Moodle igualmente. La fuente de verdad es Moodle, no Maestro.

## Cerrar la sesión

En la ventana, **Academia → Cerrar sesión**. Borra de tu equipo el token y el sitio guardados. Tus tareas en Moodle no cambian.

Eso no invalida el token en el servidor. Si perdiste el equipo o crees que alguien lo usó, cambia tu contraseña en Moodle y revisa sus claves de seguridad en las preferencias de tu cuenta.

## Agradecimiento

Roberto ([robertofabiot](https://github.com/robertofabiot)) y su proyecto [moodle-mcp](https://github.com/robertofabiot/moodle-mcp) fueron la referencia para esta integración.
