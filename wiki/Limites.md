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

Pulsa **Conectar Claude Code** en la vista **Límites**, o escribe:

```powershell
mst conectar claude
```

Después, usa Claude Code **en una terminal**. A partir de su próxima respuesta, `mst limites` muestra también esa cuota. La aplicación de escritorio de Claude no tiene línea de estado, así que usarla no actualiza el dato.

### Si ya tenías una línea de estado

Claude Code admite una sola, pero Maestro no quita la tuya: se pone delante, guarda el dato y le pasa a la otra lo mismo que recibió. Se sigue viendo la de siempre. Si la tuya no es un solo programa, sino una orden con argumentos, Maestro no la toca y te avisa.

Si no tenías ninguna, verás algo como `Claude 5h 41% libre | 7d 80% libre`.

### Qué cambia en tu equipo

Maestro modifica solo la clave `statusLine` de `~/.claude/settings.json` (en Windows, `%USERPROFILE%\.claude\settings.json`) y deja al lado una copia del archivo, `settings.json.antes-de-maestro`.

De todo lo que Claude Code envía, guarda solo el porcentaje usado, la hora de renovación y cuándo se midió, en `claude-limits.json`, dentro de [[tu carpeta de datos|Temas-y-personalizacion]]. No guarda conversaciones, rutas ni identificadores.

### Qué esperar

- El dato es **de la última vez que Claude Code respondió en una terminal**, no de ahora mismo. Maestro muestra cuándo se midió, y si ya se renovó descarta la lectura.
- Claude Code solo entrega la cuota a cuentas con suscripción. Con una clave de API no aparece.
- Si no hay dato, Maestro lo dice en lugar de inventar un cero. Dentro de Claude Code siempre puedes usar `/usage`.
- Si el otro programa vuelve a escribir su línea de estado, conecta de nuevo.

### Quitarlo

Pulsa **Desconectar Claude Code** o escribe `mst desconectar claude`. La línea de estado que tenías vuelve a su sitio.
