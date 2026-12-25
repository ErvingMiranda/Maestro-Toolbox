Dos vistas para dos preguntas: cómo va el equipo ahora y qué está llenando el disco. Las capturas usan datos de ejemplo.

## Cómo va el equipo

Escribe `mst equipo` o pulsa **Equipo** en la ventana.

![Vista Equipo](https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/assets/equipo.png)

- **Procesador**: cuánto está trabajando. Que suba un rato es normal.
- **Memoria**: lo que usan los programas abiertos. Si pasa del 90 % durante mucho tiempo, el equipo se volverá lento: cierra lo que no uses.
- **Discos**: cuánto queda libre. Pulsa uno para ver qué lo ocupa.
- **Lo que más memoria usa**: los programas más pesados. Un navegador suele tener muchos procesos, y aquí se suman.

La vista se actualiza cada dos segundos y deja de medir al salir. Maestro no cierra programas: solo informa.

## Qué ocupa el disco

Escribe `mst espacio` para medir el disco del sistema, o `mst espacio C:\Users` para una carpeta. En la ventana, elige un disco en **Espacio** o en **Equipo**. Puedes ir a otra sección mientras mide: un punto en la pestaña late mientras trabaja y se queda fijo cuando termina.

![Mapa de una carpeta](https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/assets/espacio.png)

Cada rectángulo es una carpeta o un archivo, y su tamaño es lo que ocupa.

- **Clic en una carpeta**: entras en ella. La ruta de arriba te devuelve.
- **Clic en un archivo**: lo eliges.
- **Mostrar en su carpeta**: lo abre en el explorador de archivos.
- **A la Papelera**: pide confirmación. Puedes recuperarlo desde la Papelera, y el espacio se libera al vaciarla.

Medir un disco entero puede tardar un par de minutos la primera vez. Puedes pulsar **Detener**.

> [!IMPORTANT]
> Que algo ocupe mucho no significa que sobre. Si no sabes qué es una carpeta, no la borres.

Maestro no deja enviar a la Papelera un disco entero, las carpetas de Windows y de los programas, ni las principales de tu usuario, como Escritorio o Documentos.

## Por qué no coincide exactamente con Windows

- Algunas carpetas del sistema no se dejan leer. Maestro dice cuántas y no las cuenta.
- Los enlaces a otras carpetas no se siguen, para no contar lo mismo dos veces.
- De un archivo comprimido o con huecos se cuenta lo que ocupa de verdad, no el tamaño que dice tener.
