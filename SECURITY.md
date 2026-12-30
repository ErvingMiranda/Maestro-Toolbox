# Seguridad

## Versiones con soporte

| Versión | Recibe arreglos |
| --- | --- |
| 1.x, la última publicada | Sí |
| Las anteriores | No. Actualiza a la última |

## Reportar un fallo

Usa el [reporte privado de GitHub](https://github.com/ErvingMiranda/Maestro-Toolbox/security/advisories/new). Solo lo ven quien reporta y quien mantiene el proyecto. Por favor, no abras un issue público hasta que haya un arreglo.

Ayuda mucho incluir:

- la versión (`mst --version`) y tu sistema;
- los pasos para reproducirlo, con un archivo de ejemplo si interviene un documento;
- qué podría conseguir alguien con ese fallo.

No incluyas tokens, contraseñas ni datos de tu Moodle. Si crees que un token quedó expuesto, revócalo primero en Moodle.

Este proyecto lo mantiene una persona en su tiempo libre, sin plazos garantizados ni recompensas. Los reportes se responden en el propio aviso y, si lo deseas, tu nombre aparecerá en los créditos del arreglo.

## Modelo de amenazas

**Qué se protege.** El token de Moodle, tus entregas, tus proyectos y los archivos de tu equipo.

| Amenaza | Qué hace Maestro |
| --- | --- |
| Un documento ajeno intenta ejecutar código o avisar a un servidor | HTML crudo convertido en texto, HTML aislado y sin scripts, política de contenido estricta, sin imágenes remotas ni rutas de red |
| Un `.tex` malicioso | No compila hasta que lo pides. Compila una copia con el motor instalado |
| Un sitio que intenta quedarse con el token | Solo HTTPS y redirecciones bloqueadas |
| Alguien lee los archivos de Maestro | El token está en el almacén de credenciales del sistema y la contraseña no se guarda |
| Borrar algo por error | Solo Papelera, con confirmación. Discos, carpetas del sistema y las principales del usuario están bloqueados |
| Un cuaderno de Jupyter preparado | No se ejecuta. El HTML de sus resultados se omite |
| Una entrega equivocada | Se muestra el efecto, se pide confirmación y se comprueba el resultado |
| Un Pull Request de otra persona que ejecuta algo al instalar o arrancar | Nada suyo se ejecuta hasta que lo autorizas para ese commit. Los datos personales y las contraseñas de la rutina no se le entregan |
| Un repositorio preparado para ejecutar algo al leerlo | Git trabaja sin hooks ni monitores del repositorio, y en copias de Maestro |
| Una rutina que daña lo que tenías a medias | Con un proyecto de Git, tu carpeta, tus ramas y tu stash solo se leen: trabaja en una copia. Sin Git trabaja en la carpeta que elegiste. Detener cierra solo los programas de esa rutina |
| Un nombre de archivo o enlace preparado | Se pasan como argumento, sin shell. Solo se abren enlaces `http` y `https`, y nunca un ejecutable |

**Qué queda fuera.**

- Un programa malicioso que ya se ejecuta con tu usuario: puede leer lo mismo que tú.
- Un documento LaTeX que decidiste compilar: puede leer tus archivos. Compila solo los de confianza.
- El código que autorizaste en una rutina, o los pasos de una rutina ajena que decidiste ejecutar: hacen lo mismo que si los ejecutaras tú.
- Fallos de tu Moodle, de tus agentes de código o de tu motor de LaTeX. Repórtalos a sus autores.
- La falta de firma del instalador, que es conocida. Descárgalo solo de la [página de Releases](https://github.com/ErvingMiranda/Maestro-Toolbox/releases/latest).

Más detalle en [docs/arquitectura.md](docs/arquitectura.md#fronteras-de-confianza).
