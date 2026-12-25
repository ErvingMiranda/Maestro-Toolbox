```powershell
mst limites
```

Muestra cuánto te queda en los agentes de código que tengas instalados y cuándo se renueva. No hay que elegir nada: Maestro busca cuáles hay y enseña solo esos. No lee tus tokens ni gasta cuota. También valen `limits`, `cuota` y `uso`, y en la ventana está en **Límites**.

```text
Codex
  5 horas  █████░░░░░ 41% libre, se renueva en 1 h
```

## Qué agentes conoce

| Agente | Qué hace falta | Qué verás |
| --- | --- | --- |
| Codex | Nada más | 5 horas y semanal |
| Claude Code | [Conectarlo una vez](#activar-la-cuota-de-claude-code) | 5 horas y semanal |
| Antigravity CLI | La versión 1.5.28 o posterior | 5 horas y semanal, separadas en Gemini y Claude y GPT |
| GitHub Copilot CLI | Nada más | Lo incluido al mes en tu plan |
| Grok Build | La versión 2 o posterior | La cuota de tu plan, semanal o mensual |
| Cursor | No se puede leer | Dónde mirarla |
| Gemini CLI | No se puede leer | Dónde mirarla |

Maestro le pregunta al programa de cada agente, que usa la sesión que ya tengas iniciada. Si falta entrar en tu cuenta o actualizarlo, te lo dice. Cada uno arranca al momento de preguntar, así que puede tardar unos segundos, y la primera vez más.

> [!NOTE]
> Codex y Claude Code están probados con cuentas reales. Antigravity, Copilot y Grok Build siguen el formato que publican sus programas, pero todavía no se han probado con una cuenta. Si usas uno y no cuadra, [cuéntalo](https://github.com/ErvingMiranda/Maestro-Toolbox/issues/new/choose).

**Cursor y Gemini CLI.** El editor Cursor solo enseña su cuota en sus ajustes y en su página, y Gemini CLI, dentro de la conversación con `/stats model`. Hay programas que la leen usando el token guardado en tu equipo. Maestro no lo hace. Google pasó las cuentas gratuitas y de Google One a Antigravity CLI, y [Grok Build](https://docs.grok.com/build/whats-new) es ahora el programa de terminal de Cursor: con esos dos sí se puede.

**Copilot.** Su programa todavía no dice bien cuándo se renueva, así que Maestro muestra el día 1 del mes siguiente, que es cuando GitHub reinicia lo incluido en el plan.

¿Falta el tuyo? Si tiene una orden para consultar la cuota, [propónlo](https://github.com/ErvingMiranda/Maestro-Toolbox/issues/new/choose).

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
