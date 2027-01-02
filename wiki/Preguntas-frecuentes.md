### ¿Qué le puedo dar?

Pulsa **?** en la ventana: hay una guía con ejemplos que puedes probar con un clic. En la terminal, `mst ayuda`.

### ¿Por qué hay dos comandos, `mst` y `maestro`?

Son el mismo programa. `maestro` se recuerda y `mst` se escribe rápido.

### ¿Por qué hacen falta comillas en `mst "(18.5+17)/2"`?

Por la terminal, no por Maestro: para ella los paréntesis tienen significado propio. `mst 18*3` funciona sin comillas en PowerShell. En la ventana y en la interfaz de terminal nunca hacen falta.

### Pasé un JSON correcto y dice que no se puede leer

Seguramente usas Windows PowerShell 5.1, que quita las comillas interiores. Pásalo por una tubería: `'{"a":1}' | mst`. Más detalles en [[Comandos|Comandos#json]].

### Escribí algo y lo guardó como nota

Tres palabras o más que no son otra cosa se guardan como nota. Si no la querías, pulsa **Quitar** junto a ella en la ventana, o borra su línea en `notas.md`, dentro de [[tu carpeta de datos|Temas-y-personalizacion#tus-datos-son-archivos-de-texto]].

### Dice que no encuentra la ventana

`mst` busca `maestro-app` en su misma carpeta. Pasa cuando compilaste solo los comandos o copiaste `mst` suelto. Mira [[Instalación|Instalacion#compilar-desde-el-código]].

### ¿Funciona con mi Moodle?

Si tiene activado el servicio móvil y entras con usuario y contraseña en la propia página de Moodle, debería. Si entras con SSO, no. Mira [[Academia|Academia#si-no-puedes-entrar]].

### ¿Puede entregar una tarea sin que me entere?

No. Cada escritura en Moodle muestra antes qué va a pasar y espera tu confirmación.

### ¿Por qué el diagrama o la fórmula no se dibuja?

Revisa la sintaxis: el bloque debe empezar con ` ```mermaid ` y la fórmula ir entre `$` o `$$`. Si en otra herramienta se ve bien, [repórtalo](https://github.com/ErvingMiranda/Maestro-Toolbox/issues/new/choose) con el fragmento.

### ¿Maestro consume recursos cuando no lo uso?

No. Al cerrar la ventana no queda nada abierto, ni siquiera con el atajo de teclado puesto: de ese se encarga Windows.

### ¿Una rutina puede estropear mi proyecto?

Si el proyecto usa Git, no: Maestro prepara otra copia y tu carpeta no cambia. Si la rutina trabaja en una carpeta sin Git, los pasos se hacen ahí mismo. En los dos casos hacen lo que digan, así que revisa las rutas que pongas en ellos. Mira [[Rutinas|Rutinas#tu-carpeta-no-cambia]].

### ¿Puedo pasarle una rutina a alguien?

Sí. Pulsa **Compartir** en la rutina: la plantilla no lleva tus carpetas ni tus contraseñas, y quien la reciba elige las suyas. Mira [[Rutinas|Rutinas#compartir-una-rutina]].

### ¿Una IA puede escribirme una rutina?

Sí. En **Rutinas**, **Importar**, **Copiar la guía para una IA**. Pégasela a la que uses, cuéntale qué quieres y pega su respuesta en esa misma ventana. Revisa los pasos antes de guardarla.

### ¿Las rutinas siguen si cierro la ventana?

No. Maestro te avisa, y si aceptas las detiene y hace sus pasos finales.

### ¿Puede borrar algo importante al revisar el disco?

Nada se borra solo. Tú eliges qué enviar a la Papelera, confirmas y puedes recuperarlo. Las carpetas de Windows y las principales de tu usuario están bloqueadas. Mira [[Tu equipo|Equipo#qué-ocupa-el-disco]].

### ¿Trae LaTeX?

No, usa el que tengas instalado: Tectonic, pdfLaTeX o XeLaTeX. Mira qué puede y qué no en [[Visor|Visor#latex]].

### ¿Se actualiza solo?

No. Solo se consulta GitHub cuando pides `actualizar`. Tú eliges si quieres descargar y verificar un paquete. La instalación sigue siendo manual.

### ¿Hay versión para el teléfono?

No.
