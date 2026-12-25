## Los dos temas

- **Bosque**: verdes suaves. Es el tema inicial.
- **Atardecer**: vino, coral y celeste.

![Ventana de Maestro con el tema Atardecer](https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/assets/ventana-atardecer.png)

Cámbialo donde te quede más a mano:

- En la terminal, `mst tema atardecer` o `mst tema bosque`.
- En la interfaz de terminal, `Ctrl+T`.
- En la ventana, con el botón que lleva el nombre del tema.

La elección se comparte. Una ventana que ya estaba abierta la toma cuando vuelve a leer su estado, por ejemplo al ir al inicio.

En Windows el cristal de la ventana refracta el fondo. En macOS y Linux se ve un desenfoque. Si tu sistema pide reducir el movimiento, Maestro quita las animaciones.

## Atajos de la ventana

| Tecla | Acción |
| --- | --- |
| `Ctrl+K` | Ir a la bandeja |
| `Ctrl+O` | Elegir un archivo |
| `Enter` | Hacer lo que propone la tarjeta |
| `Esc` | Vaciar la bandeja y cerrar la tarjeta; si no hay nada, volver al inicio |

En macOS, usa `Cmd` en lugar de `Ctrl`. Los de la interfaz de terminal están en [[Comandos|Comandos#interfaz-de-terminal]].

## Tus datos son archivos de texto

Están en `%APPDATA%\Maestro` en Windows y en `~/.config/maestro` en macOS y Linux (o en `$XDG_CONFIG_HOME/maestro`, si usas esa variable).

| Archivo | Contenido |
| --- | --- |
| `notas.md` | Una nota por línea, con `- ` delante |
| `tema.txt` | `bosque` o `atardecer` |
| `recientes.txt` | Los últimos 12 documentos, una ruta por línea |
| `academia.json` | La dirección de tu Moodle y tu usuario, si recordaste la sesión |
| `claude-limits.json` | La última cuota de Claude Code, si activaste la línea de estado |

Puedes abrirlos, editarlos o copiarlos. Para borrar una nota, usa **Quitar** en la ventana. Para corregirla, edita su línea en `notas.md`.

## Cambiar la carpeta de datos

La variable `MAESTRO_HOME` indica otra carpeta. Sirve, por ejemplo, para tener las notas en una carpeta sincronizada:

```powershell
[Environment]::SetEnvironmentVariable('MAESTRO_HOME', 'D:\Notas\Maestro', 'User')
```

Abre una terminal nueva y vuelve a abrir la ventana para que la usen. Maestro no mueve los archivos anteriores: cópialos tú. El token de Moodle nunca está en esa carpeta.
