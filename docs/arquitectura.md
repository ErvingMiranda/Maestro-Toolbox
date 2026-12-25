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
        calc["calc"]
        md["markdown"]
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
    app --> tex
    app --> lim
    lib --> calc
    lib --> aca
    lib --> lim
    lib --> store
    lib --> sys
    aca --> moodle["Moodle por HTTPS"]
    aca --> llavero["Almacén de credenciales"]
    lim --> codex["codex app-server"]
    tex --> motor["Tectonic, pdfLaTeX o XeLaTeX"]
    store --> disco["Archivos de texto"]
    sys --> so["Navegador y aplicaciones"]
```

| Ruta | Qué hace |
| --- | --- |
| `crates/core/src/lib.rs` | `enum Thing`: todo lo que Maestro entiende |
| `crates/core/src/detect.rs` | Decide qué es lo que llega |
| `crates/core/src/action.rs` | Qué se muestra (`describe`) y qué se hace (`run`) |
| `crates/core/src/calc.rs` | Cuentas |
| `crates/core/src/markdown.rs` | Markdown a HTML seguro |
| `crates/core/src/academia/` | Moodle: sesión, tareas, asistencia, descargas y entregas |
| `crates/core/src/limits.rs` | Cuota de Codex y de Claude Code |
| `crates/core/src/tex.rs` | LaTeX a PDF con el motor instalado |
| `crates/core/src/store.rs` | Tema, notas y recientes |
| `crates/core/src/system.rs` | Abrir la ventana, el navegador u otra aplicación |
| `crates/core/src/say.rs` y `when.rs` | Respuestas largas y fechas en palabras |
| `crates/cli` | Los programas `mst` y `maestro`, y la interfaz con ratatui |
| `app/src/main.rs` | El arranque y los comandos generales de la ventana |
| `app/src/viewer.rs` y `academia.rs` | El visor y los comandos de Moodle |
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

**La ventana no usa framework.** Son unas pocas pantallas. Sin paso de compilación, lo que está en `app/ui` es lo que se ejecuta. KaTeX, Mermaid y las fuentes están en `app/ui/vendor` para funcionar sin conexión.

**Archivos de texto, no una base de datos.** El tema, las notas y los recientes caben en tres archivos que puedes leer y editar. Los que se reescriben se guardan aparte y se renombran, para que un corte no los deje vacíos.

**Los enlaces y documentos se abren sin pasar por una shell.** Un nombre de archivo raro es un argumento, nunca una orden.

## Fronteras de confianza

Lo que viene de fuera se trata como hostil hasta comprobarlo:

- **Documentos.** El HTML crudo de un Markdown se convierte en texto y los enlaces que no son web, correo o ancla se anulan. El HTML se muestra en un marco aislado, sin scripts ni red, y ese marco solo puede pedir el documento abierto en ese momento. Las imágenes solo se cargan desde rutas relativas al documento.
- **La página de la ventana.** Tiene una política de contenido (CSP) que impide cargar código ajeno, y solo puede pedir los comandos definidos en `app/src`.
- **Moodle.** Solo HTTPS y sin seguir redirecciones. Toda escritura sigue el orden plan, confirmación, comprobación. Un plan caduca a los diez minutos o si la tarea cambió, y dos procesos no pueden escribir a la vez.
- **LaTeX.** Un `.tex` es código. Se compila una copia, solo cuando la persona lo pide, sin escape a la shell y con un minuto como límite.

El resumen de riesgos está en [SECURITY.md](../SECURITY.md).

## Probar sin efectos

Dos variables de entorno permiten probar sin tocar tus datos ni abrir ventanas:

- `MAESTRO_HOME`: otra carpeta para notas, tema y recientes.
- `MAESTRO_UI_LOG`: en lugar de lanzar un programa, escribe en ese archivo qué habría lanzado.

```sh
MAESTRO_HOME=/tmp/maestro MAESTRO_UI_LOG=/tmp/lanzado.txt cargo run -- https://example.com
```
