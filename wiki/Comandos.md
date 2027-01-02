La regla es una: escribe `mst` y dale la cosa. No hace falta decir qué es.

`maestro` y `mst` son intercambiables en todos los ejemplos. Las mayúsculas y las tildes dan igual: `mst límites` y `mst limites` hacen lo mismo.

## Darle una cosa

| Escribes | Qué pasa |
| --- | --- |
| `mst` | Abre la interfaz de terminal |
| `mst apuntes.md` | Abre el documento en la ventana y lo refresca cuando guardas |
| `mst ver apuntes.md` | Lo mismo, más explícito. También valen `view`, `abrir` y `open` |
| `mst uno.md dos.pdf` | Abre cada archivo |
| `mst "(18.5+17)/2"` | `17.75` |
| `mst "sqrt(16) + 2^3"` | `12` |
| `mst "x^2/3"` | La fórmula en LaTeX: `\frac{x^{2}}{3}` |
| `mst 7d9f88` | `rgb(125, 159, 136)` |
| `'{"a":1}' \| mst` | JSON revisado y con sangría |
| `mst https://example.com` | Abre el enlace en tu navegador |
| `mst comprar pan mañana` | La guarda como nota, porque es una frase |

### Cuentas

Entiende `+ - * / % ^` y paréntesis, con coma o punto decimal. `50%` es 0.5, `10%3` es el resto y `2^10` es una potencia. Una fecha como `2026-12-24` no se toma por una resta.

### Fórmulas

Escríbelas como en el cuaderno. Si no tienen incógnitas, Maestro da el resultado. Si las tienen, la ventana las dibuja y **Copiar** te da el LaTeX para pegarlo en un documento.

| Quieres | Escribe |
| --- | --- |
| Potencias | `x^2`, `x²`, `e^(x/2)` |
| Fracciones | `(x+1)/(x-1)` |
| Raíces | `sqrt(x)`, `raíz(x)`, `√(x+1)` |
| Funciones | `sen(2x)`, `cos x`, `tan`, `ln`, `log`, `log_2(x)`, `sen^2(x)` |
| Valor absoluto | `\|x-3\|` o `abs(x-3)` |
| Subíndices y derivadas | `x_1`, `x₁`, `y'' + y = 0`, `dy/dx = 2x + 1` |
| Integrales | `∫_0^1 x^2 dx` |
| Letras griegas | `π` o `pi`, `θ` o `theta` |
| Igualdades y desigualdades | `=`, `<=`, `>=`, `!=`, `±` |

- **El signo de multiplicar es opcional**: `2x` y `3sen(x)` valen.
- **Una fracción abarca solo lo que tiene al lado.** `1/2x` es (1/2)·x. Para dividir entre 2x, escribe `1/(2x)`.
- **Los ángulos van en radianes.** Para grados, usa el signo: `sen(30°)` es 0.5.
- **`log` es en base 10** y `ln`, el natural.
- **Si no la reconoce**, dilo tú: `mst formula F = ma`. Maestro es prudente a propósito, para no tomar por fórmula una nota como `PIN = 1234`.
- En la ventana, **√x** abre teclas para lo que cuesta escribir. Si seleccionas algo antes, la tecla lo envuelve.

También entiende LaTeX, como `\frac{1}{2}` o `$x^2$`. Maestro dibuja y calcula, pero no resuelve ecuaciones.

### Colores

`mst 7d9f88` funciona sin comillas. Con almohadilla, ponlas (`mst '#7d9f88'`), porque la terminal toma `#` como comentario. La forma corta `#abc` solo vale con almohadilla. En la ventana y en la interfaz de terminal puedes escribir `#7d9f88` tal cual.

### JSON

Lo más seguro es pasarlo por una tubería:

```powershell
'{"a":1}' | mst
Get-Content datos.json -Raw -Encoding UTF8 | mst
```

También vale como argumento, `mst '{"a":1}'`, en Bash, Zsh y PowerShell 7.3 o posterior. Windows PowerShell 5.1 quita las comillas interiores antes de llamar al programa, así que Maestro recibe un JSON roto y te lo dice.

Windows PowerShell 5.1 también cambia tildes y eñes por `?` al enviar texto por una tubería. Se arregla en esa terminal, o en tu perfil, con:

```powershell
$OutputEncoding = [Text.UTF8Encoding]::new($false)
```

La tubería acepta cualquier texto UTF-8, no solo JSON, hasta 16 MiB.

## Notas y aspecto

| Escribes | Qué pasa |
| --- | --- |
| `mst nota comprar pan` | Guarda una nota |
| `mst notas` | Muestra tus notas, la más nueva primero |
| `mst tema océano` | Cambia el tema: `bosque`, `atardecer`, `océano`, `lavanda`, `café` o `noche` |
| `mst tema "#7d9f88"` | Crea un tema con ese color |
| `mst estilo cuaderno` | Cómo se ven los documentos: `maestro`, `académico`, `cuaderno` o `pizarra` |
| `mst ajustes` | Abre los ajustes en la ventana |

## Rutinas

| Escribes | Qué pasa |
| --- | --- |
| `mst rutinas` | Tus rutinas y cómo terminó cada una |
| `mst rutina respaldo` | La ejecuta en la ventana, con lo último que elegiste. Basta parte del nombre. También vale `ejecutar` |
| `mst rutina id:respaldo-2` | Una en concreto, si varias encajan. Maestro te dice el `id` de cada una |
| `mst comprobar mia.maestro.json` | Dice si una rutina escrita a mano es válida y qué le falta en este equipo. No la guarda ni la ejecuta |
| `mst mia.maestro.json` | La abre en la ventana para revisarla antes de guardarla |

Se crean en la ventana. Mira [[Rutinas|Rutinas]] y, para escribirlas a mano, [[su formato|Formato-de-rutinas]].

## Música y videos

| Escribes | Qué pasa |
| --- | --- |
| `mst spotify "las mañanitas"` | Lo busca en Spotify: en la aplicación si la tienes en Windows; si no, en el navegador |
| `mst ytmusic "las mañanitas"` | Lo busca en YouTube Music, en el navegador. También vale `ytMusic` |
| `mst youtube "gatos"` | Lo busca en YouTube, en el navegador |
| `mst youtube gatos --r` | Abre un video al azar. Si encuentra un canal con ese nombre y videos disponibles, elige uno suyo. Si no, usa los resultados generales |
| `mst ytmusic las mañanitas --r` | Lo mismo, con música y en YouTube Music |
| `mst conectar youtube` | Pide la clave que necesita `--r`. `mst desconectar youtube` la quita |

Sin `--r`, Maestro abre la búsqueda y tú eliges qué suena: no necesita cuentas ni claves. Si el nombre completo coincide con una rutina o aplicación conocida, Maestro la abre. Para guardar una búsqueda como nota, usa `mst nota youtube …`.

### Preparar `--r`

YouTube pide una clave para consultar sus videos desde un programa. Maestro no trae ninguna: cada persona usa la suya. Es gratuita y se crea una sola vez:

1. En Google Cloud, crea un proyecto y activa [YouTube Data API v3](https://console.cloud.google.com/apis/library/youtube.googleapis.com).
2. En **Credenciales**, crea una clave de API y limítala a esa API.
3. Ponla en **Ajustes → Videos al azar**, en la ventana, o con `mst conectar youtube`. Maestro la comprueba antes de guardarla. Pega la clave solo cuando te la pida, nunca junto al comando.

Por defecto, YouTube permite 100 búsquedas al día por proyecto. Cada `--r` gasta una, o dos si buscas un canal. El azar sale de hasta 50 videos por consulta, así que en un canal grande no entran todos. En Spotify no funciona: pediría conectar tu cuenta.

## Equipo y aplicaciones

| Escribes | Qué pasa |
| --- | --- |
| `mst equipo` | Procesador, memoria, discos y los programas que más pesan |
| `mst espacio` | Qué ocupa el disco del sistema |
| `mst espacio C:\Users` | Qué ocupa esa carpeta |
| `mst apps` | Tus aplicaciones |
| `mst abrir spotify` | Abre una aplicación |
| `mst atajo m` | Ctrl + Alt + M abrirá Maestro. `mst atajo no` lo quita |

Los detalles están en [[Tu equipo|Equipo]] y [[Aplicaciones y atajo|Aplicaciones]].

## Academia y límites

| Escribes | Qué pasa |
| --- | --- |
| `mst tareas` | Lo que tienes pendiente en Moodle |
| `mst tareas demo` | Tareas inventadas, para probar sin cuenta |
| `mst asistencia` | Tu porcentaje y las sesiones registradas de cada curso |
| `mst conectar` | Abre la ventana para iniciar sesión en Moodle |
| `mst limites` | Cuánto te queda de los agentes de código que tengas. Mira [[Límites\|Limites]] |
| `mst conectar claude` | Deja que Maestro lea la cuota de Claude Code. `mst desconectar claude` lo deshace |

Los detalles están en [[Academia|Academia]] y [[Límites|Limites]].

## El programa

| Escribes | Qué pasa |
| --- | --- |
| `mst app` | Abre la ventana |
| `mst actualizar` | Consulta la última versión estable y muestra cómo descargarla |
| `mst actualizar descargar ARCHIVO` | Descarga y verifica el paquete propuesto sin instalarlo |
| `mst ayuda` | Resumen de comandos. También `--help` y `-h` |
| `mst --version` | Número de versión |
| `mst estado-claude` | Uso interno: línea de estado de Claude Code. Mira la página [Límites](Limites#activar-la-cuota-de-claude-code) |

## Cómo decide

Maestro prueba en este orden y se queda con lo primero que encaje: orden conocida, archivo que existe, color, JSON, enlace, cuenta, rutina, aplicación, fórmula, errata de una orden, archivo que no existe y, por último, nota.

- **Si te equivocas, sugiere.** `mst viw` responde `¿Querías decir «view»?`.
- **Tres palabras o más forman una frase**, y las frases se guardan como nota. `mst ver si llueve mañana` es una nota, no la orden `ver`.
- **Con una o dos palabras que no reconoce, pregunta** en vez de guardar algo que quizá no querías. Para guardarlas, usa `mst nota`.
- **Un archivo tiene prioridad** sobre lo que parezca su nombre. Las órdenes tienen prioridad sobre los archivos.

## Interfaz de terminal

Se abre con `mst` a secas y responde mientras escribes.

| Tecla | Acción |
| --- | --- |
| `Enter` | Actuar sobre lo escrito |
| `↓` `↑` | Elegir un documento reciente, o moverte por una respuesta larga |
| `RePág` `AvPág` | Moverte más rápido por una respuesta larga |
| `Ctrl+T` | Cambiar de tema |
| `Ctrl+U` | Vaciar la bandeja |
| `Esc` | Vaciar o volver; si no hay nada que vaciar, salir |
| `Ctrl+C` o `Ctrl+Q` | Salir |

## En tus scripts

La respuesta va a la salida estándar y los errores a la de errores. El código de salida es `0` si todo fue bien y `1` si no.

```powershell
$media = mst "(18.5+17)/2"
```
