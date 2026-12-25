```powershell
mst limites
```

Muestra cuánto te queda de Codex y de Claude Code y cuándo se renueva. No lee tus tokens ni gasta cuota. También valen `limits`, `cuota` y `uso`, y en la ventana está en **Límites**.

```text
Codex
  5 horas  █████░░░░░ 41% libre, se renueva en 1 h
```

## Cuota de Codex

No hay que configurar nada. Maestro le pregunta al propio programa `codex` de tu equipo, que usa la sesión que ya tengas iniciada. Si no está en el PATH o no has entrado en tu cuenta, te lo dice. Puede tardar unos segundos.

## Activar la cuota de Claude Code

Claude Code no ofrece una orden para consultar la cuota desde fuera, pero sí se la entrega a su **línea de estado**: un programa que él mismo ejecuta para pintar la línea inferior de su interfaz. Maestro puede ser ese programa.

Abre `~/.claude/settings.json` (en Windows, `%USERPROFILE%\.claude\settings.json`) y añade:

```json
{"statusLine":{"type":"command","command":"mst estado-claude"}}
```

Si el archivo ya tiene contenido, no lo reemplaces: añade solo la clave `statusLine` junto a las demás.

> [!IMPORTANT]
> Claude Code admite una sola línea de estado. Si ya tienes una, esta la sustituye. Guarda la anterior si quieres volver a ella.

Reinicia Claude Code y usa una conversación. A partir de la primera respuesta, `mst limites` muestra también esa cuota.

La línea de estado pasa a mostrar algo como `Claude 5h 41% libre | 7d 80% libre`.

De todo lo que Claude Code envía, Maestro guarda solo el porcentaje usado, la hora de renovación y cuándo se midió, en `claude-limits.json`, dentro de [[tu carpeta de datos|Temas-y-personalizacion]]. No guarda conversaciones, rutas ni identificadores.

### Qué esperar

- El dato es **de la última vez que usaste Claude Code**, no de ahora mismo. Maestro muestra cuándo se midió, y si ya se renovó descarta la lectura.
- Claude Code solo entrega la cuota a cuentas con suscripción. Con una clave de API no aparece.
- Si no hay dato, Maestro lo dice en lugar de inventar un cero. Dentro de Claude Code siempre puedes usar `/usage`.

### Quitarlo

Borra la clave `statusLine` de `settings.json`, o pon la que tenías antes.
