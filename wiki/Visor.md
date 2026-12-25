El visor muestra un documento sin que tengas que pensar con qué se abre. Desde la terminal, `mst apuntes.md`. En la ventana, suelta el archivo encima, escribe su ruta o usa el botón **Archivo** (`Ctrl+O`).

Mientras el documento está abierto, Maestro mira si cambió y **lo refresca al guardar**. En Markdown y texto conserva el punto por donde ibas; un PDF o un HTML vuelven al principio. Es cómodo para escribir en tu editor con la vista al lado.

La terminal queda libre enseguida: la ventana es un proceso aparte.

## Qué muestra

| Tipo | Extensiones | Cómo |
| --- | --- | --- |
| Markdown | `.md` `.markdown` | Tablas, listas de tareas, notas al pie, fórmulas y diagramas |
| LaTeX | `.tex` | El texto, y el PDF cuando pulses **Compilar a PDF** |
| PDF | `.pdf` | Dentro de la ventana |
| HTML | `.html` `.htm` | Vista estática, sin scripts |
| Código | `.py` `.java` `.c` `.cpp` `.js` `.sql` `.rs` y más | Con colores |
| Tablas | `.csv` | Tabla, también si separa con punto y coma |
| Jupyter | `.ipynb` | Las celdas y los resultados guardados, sin ejecutar nada |
| Datos y texto | `.json` `.txt` `.log` | Texto |
| Imágenes | `.png` `.jpg` `.jpeg` `.gif` `.webp` `.svg` | Imagen |
| Office | `.docx` `.xlsx` `.pptx` | Se abre con la aplicación de tu sistema |

De un CSV se muestran las primeras 2000 filas. Límites de tamaño: 8 MB para texto y HTML, 20 MB por imagen y 200 MB para un PDF.

## Estilos de lectura

Elige el que prefieras en la lista de arriba del documento, en **Ajustes** o con `mst estilo cuaderno`. Maestro lo recuerda.

![El mismo apunte en los cuatro estilos](https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/assets/estilos.png)

- **Maestro**: limpio y claro. Es el inicial.
- **Académico**: letra con remates y texto justificado, como un artículo.
- **Cuaderno**: letra a mano sobre renglones.
- **Pizarra**: fondo oscuro para leer de noche.

El estilo se aplica a Markdown, código, tablas, cuadernos y texto. Un PDF, una imagen o un HTML se ven como son.

## Imprimir o guardar en PDF

Pulsa **Imprimir**. En Windows, elige la impresora **Microsoft Print to PDF** si quieres un archivo. Sale solo el documento, sobre papel blanco y con el estilo que tengas puesto.

## Fórmulas y diagramas

Funcionan sin conexión: KaTeX y Mermaid vienen dentro de la aplicación.

````markdown
La energía es $E = mc^2$, y en su propia línea:

$$\int_0^1 x^2\,dx = \frac{1}{3}$$

```mermaid
flowchart LR
  Idea --> Borrador --> Entrega
```
````

También puedes escribir una fórmula en la bandeja, como `x^2/3` o `\frac{1}{2}`, y verla dibujada. Mira [[cómo se escriben|Comandos#fórmulas]].

## Imágenes dentro de un Markdown

Se cargan las que están junto al documento, con rutas relativas como `![Esquema](img/esquema.png)`. No se cargan las de internet, las de rutas absolutas ni las de carpetas de red. Es a propósito: abrir un documento ajeno no debe avisar a nadie ni enviar credenciales de Windows a otro equipo.

## HTML

Se ve como una página quieta. Los scripts están desactivados y el documento queda aislado del resto de Maestro. Solo se aplican los estilos y las imágenes incrustados en el propio archivo: lo que esté en internet o en archivos aparte no se carga. Si necesitas la página completa, ábrela en tu navegador.

El HTML escrito dentro de un Markdown se muestra como texto, no se ejecuta.

## LaTeX

Maestro no incluye LaTeX: usa el que ya tengas. Busca **Tectonic**, **pdfLaTeX** o **XeLaTeX**.

1. Abre el `.tex` principal, el que tiene `\documentclass`. Un capítulo suelto no compila.
2. Pulsa **Compilar a PDF**. Nunca se compila solo, ni al abrir ni al guardar.
3. El PDF aparece en la ventana. Si guardas cambios en el `.tex`, vuelves a ver el texto: compila de nuevo cuando quieras.

> [!WARNING]
> Compila únicamente documentos en los que confíes. Un `.tex` es un programa y puede leer archivos de tu usuario.

Maestro compila una copia en una carpeta temporal, así que la tuya no se llena de archivos auxiliares. Ten en cuenta:

- **Imágenes y archivos junto al documento.** pdfLaTeX y XeLaTeX los encuentran. Tectonic no.
- **Paquetes.** Maestro no descarga los que falten: instálalos antes con tu distribución de LaTeX.
- **Sin bibliografía de BibTeX o Biber.** El índice y las referencias cruzadas sí funcionan: con pdfLaTeX y XeLaTeX, Maestro repite la compilación hasta cuatro veces si hace falta.
- **Un minuto como máximo.** Después se detiene y te enseña dónde quedó el registro.

Para un trabajo largo, compílalo con tu herramienta de siempre y abre el PDF en Maestro: se refresca cada vez que cambia.
