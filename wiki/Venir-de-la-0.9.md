Maestro 1.0 está escrito de nuevo en Rust. Sustituye a la versión de PowerShell, que vivía en `ErvingMiranda/Maestro-CLI` y queda archivada. En el equipo del autor, una orden sencilla pasó de unos 660 ms a unos 15 ms.

## Quita primero la versión antigua

La 0.9 se instalaba como una función en tu perfil de PowerShell. PowerShell prefiere las funciones a los programas, así que mientras exista, `maestro` seguirá abriendo la antigua.

1. Comprueba qué tienes y dónde está:

   ```powershell
   (Get-Command maestro).CommandType
   (Get-Command maestro).Definition
   ```

2. Si dice `Function`, verás una ruta que termina en `\scripts\maestro.ps1`. Ve a la carpeta que contiene `scripts` y ejecuta el desinstalador:

   ```powershell
   .\scripts\uninstall-maestro.ps1
   ```

3. Si usas Windows PowerShell y también PowerShell 7, repítelo en cada uno: tienen perfiles distintos.
4. Abre una terminal nueva. `Get-Command maestro` debe decir `Application`.

5. **Antes de instalar la 1.0**, mueve a la papelera la carpeta del clon y `%LOCALAPPDATA%\Maestro`. Ahí la 0.9 guardaba su configuración y el resultado de tus runs: mira antes si quieres conservar algo.

> [!WARNING]
> El instalador de la 1.0 usa por defecto esa misma carpeta, `%LOCALAPPDATA%\Maestro`. Si la borras después de instalar, borras el Maestro nuevo.

## Dónde quedó cada cosa

| En la 0.9 | Ahora |
| --- | --- |
| `maestro view apuntes.md` | `mst apuntes.md` |
| `maestro gui` | `mst app`, o el menú Inicio |
| `maestro tui` | `mst` |
| `maestro academia pendientes --url … --cuenta …` | `mst tareas` |
| `maestro academia asistencia --url … --cuenta …` | `mst asistencia` |
| `maestro academia --demo` | `mst tareas demo` |
| `maestro limits` | `mst limites` |
| `maestro update` | `mst actualizar`, que abre la página de descarga |
| Script de línea de estado de Claude Code | `mst estado-claude` ([configuración](Limites)) |

El visor de Markdown ya no abre el navegador: todo se ve en la ventana de Maestro.

## Tu sesión de Moodle

La sesión móvil que guardaste con la 0.9 en Windows se puede aprovechar. Escribe `mst conectar`, pon **la misma dirección y el mismo usuario** y deja la contraseña vacía: Maestro busca la que ya estaba en el Administrador de credenciales. Si no la encuentra o caducó, escribe tu contraseña y se crea una nueva.

Si después cierras la sesión en la 1.0, se borra esa misma credencial, así que la 0.9 tampoco podrá usarla.

A partir de ahí el sitio y el usuario quedan recordados y no hay que repetirlos en cada orden.

La **agenda clásica**, que usaba un token entregado por soporte (`academia moodle recordar`), ya no existe. Si guardaste uno, bórralo antes de quitar la versión antigua con `maestro academia moodle olvidar`, o desde el Administrador de credenciales.

## Lo que se quitó a propósito

**El orquestador de agentes.** `run`, `review`, `implement`, `diff`, `prepare` y sus worktrees, adjuntos, roles y configuración YAML ya no están. El autor usa ahora [Orca](https://orca.dev) para eso, así que un orquestador propio dejó de tener sentido.

Con él se fueron:

- `doctor` y `check`, que revisaban el entorno de los agentes.
- **Delegar**, en Academia, que preparaba encargos para ellos.
- `orchestrate`, que abría Orca. Ábrela directamente.

Tampoco están `--engine`, `latexmk` ni LuaLaTeX. El visor usa Tectonic, pdfLaTeX o XeLaTeX.

Si dependes de algo de esto, el código de la 0.9 sigue disponible para lectura en el [repositorio archivado](https://github.com/ErvingMiranda/Maestro-CLI).
