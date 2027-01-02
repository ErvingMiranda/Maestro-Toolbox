# Contribuir

Gracias por pasarte. Maestro nació como la caja de herramientas de su autor y busca servirle a cualquiera. Si algo solo tiene sentido en un equipo concreto, es un fallo. Los arreglos pequeños son bienvenidos sin avisar; para algo grande, abre antes una [idea](https://github.com/ErvingMiranda/Maestro-Toolbox/issues/new/choose) y así no trabajas de más.

## Preparar el entorno

Necesitas Git, Rust 1.101 o posterior y, para la ventana, las [dependencias de Tauri](https://v2.tauri.app/start/prerequisites/) de tu sistema.

```sh
git clone https://github.com/ErvingMiranda/Maestro-Toolbox.git
cd Maestro-Toolbox
cargo build                # los comandos
cargo build --workspace    # también la ventana
cargo run -- "2+2"
```

Para no tocar tus notas reales mientras pruebas, define `MAESTRO_HOME` con una carpeta temporal.

## Antes de enviar un cambio

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test                 # núcleo y comandos
cargo test --workspace     # también la ventana
npx prettier@3.6.2 --write app/ui app/pruebas
node --test app/pruebas/ventana.test.js   # lo que decide la ventana
```

- Si cambias lógica, deja una prueba que falle sin tu cambio. Van al final del mismo archivo y usan solo `cargo test`. Lo que decide la ventana se prueba en `app/pruebas`, con Node y sin instalar nada.
- Las pruebas no se conectan a un Moodle real, no ejecutan agentes de código de verdad y no leen tus credenciales.
- Usa datos inventados. La dirección de ejemplo es `https://moodle.example.test`. Nada de correos, tokens ni rutas personales, tampoco en capturas.
- Si tocas la ventana, pruébala con los dos temas, solo con el teclado y con el movimiento reducido.

## Ramas y Pull Requests

El trabajo entra por `develop` y, cuando está listo, pasa junto a `main`, que está protegida. Todo llega por Pull Request con las comprobaciones en verde, y una de ellas revisa que el título siga el formato de abajo.

1. Crea una rama desde `develop`, por ejemplo `feat/binarios` o `fix/fecha-vencida`.
2. Haz un cambio por Pull Request. Si te descubres escribiendo «y además», son dos.
3. Cuenta qué cambia, por qué y cómo lo probaste.

Los commits siguen [Conventional Commits](https://www.conventionalcommits.org/es/v1.0.0/), en español:

```text
feat: reconoce números binarios
fix: conserva las tildes al leer desde una tubería
docs: aclara la instalación en Linux
chore: actualiza dependencias
```

## Publicar una versión

Se publica sola. Sube la versión en `Cargo.toml` (`[workspace.package]`), actualiza `Cargo.lock` y el CHANGELOG, y lleva el cambio a `main`. **No crees la etiqueta a mano.** [release.yml](.github/workflows/release.yml) pasa las pruebas, compila los instaladores y crea la etiqueta `vX.Y.Z` en ese commit junto con la release. Un push a `main` con una versión ya publicada solo pasa las pruebas.

**Mientras corre «Publicar versión», solo ese flujo escribe etiquetas `v*` y releases.** Nadie las crea, edita, publica ni borra a mano o con otra herramienta. Quien tiene permiso de escritura lo hace solo para recuperar, y antes comprueba en Actions que no haya ninguna ejecución en marcha o en cola.

El flujo vuelve a leerlo todo justo antes de publicar y se detiene si algo cambió. Pero GitHub no deja comprobar y publicar en una sola operación: entre la última lectura y la publicación quedan instantes en los que un cambio ajeno no se puede impedir. Un cambio en los archivos de la release solo se avisa después si GitHub lo refleja en su respuesta; una etiqueta superior creada justo entonces no se detecta. Por eso la norma de arriba.

Si falla, el flujo no mueve ni borra etiquetas ni releases, y tampoco limpia lo que otro haya creado:

| Qué pasó | Qué hacer |
| --- | --- |
| Falló una prueba, un instalador o la red (si la orden de publicar pudo salir, manda antes la fila «Estado sin confirmar») | En la ejecución, **Re-run failed jobs**. Usa el mismo commit y sigue donde quedó, aunque la etiqueta ya exista. GitHub lo permite durante 30 días. |
| Quedó un borrador de release | Revísalo, borra solo el borrador y repite los trabajos fallidos. |
| Apareció otra release, o el borrador cambió | Averigua quién escribió. Deja una sola situación clara (borra solo el borrador que sobre) y repite los trabajos fallidos. |
| El borrador se publicó desde fuera | Antes de repetir, baja sus archivos y comprueba `SHA256SUMS.txt` y `gh attestation verify`: al repetir, de una release ya publicada solo se miran los nombres y tamaños. |
| «Se publicó, pero ya no con lo comprobado» | Revisa la release a mano. Si el contenido no es fiable, avisa en sus notas y publica una versión nueva. |
| «Estado sin confirmar», o el paso de publicar se cortó sin decir en qué quedó (la orden pudo salir) | **Antes que cualquier otra fila, y sin repetir todavía:** abre la release en GitHub y comprueba su ID, su etiqueta y su estado. Si la etiqueta no es la de la versión, no repitas hasta aclarar quién la cambió. Si sigue en borrador, borra solo el borrador y repite los trabajos fallidos. Si está publicada, baja sus archivos y comprueba `SHA256SUMS.txt` y `gh attestation verify`, porque al repetir solo se miran nombres y tamaños; si no son fiables, avisa en sus notas y publica una versión nueva. Si GitHub no responde, no repitas todavía. |
| Apareció una versión superior | No publiques a mano la anterior como la última. Borra su borrador y sigue con la superior. |
| La etiqueta está en otro commit y no hay release | Repite la ejecución de aquel commit. Si ya no se puede, sube la versión. |
| GitHub no deja crear la etiqueta (403) | Créala a mano en el commit de esa ejecución y repite los trabajos fallidos. |
| El fallo está en el código | Arréglalo y llévalo a `main`: si la versión no llegó a publicarse y no tiene etiqueta, sale con el commit nuevo. |

Las reglas están en [scripts/publicar.py](scripts/publicar.py) y se prueban sin publicar nada con `python -m unittest discover -s scripts`.

## Publicar la wiki

La wiki se escribe en `wiki/`, para que cada cambio se revise junto con el código. La que se lee en GitHub es otro repositorio y **no se actualiza sola**: se copia al publicar una versión, cuando la versión ya está publicada. Antes hablaría de cosas que nadie puede descargar, y sus imágenes, que apuntan a `main`, no existirían.

Desde la raíz del repositorio, en `main` y al día:

```sh
git clone https://github.com/ErvingMiranda/Maestro-Toolbox.wiki.git ../Maestro-Toolbox.wiki
cp wiki/*.md ../Maestro-Toolbox.wiki/
cd ../Maestro-Toolbox.wiki
git add -A
git status --short         # solo debe salir lo que cambió en esta versión
git commit -m "docs: wiki de la versión X.Y.Z"
git push
```

Si una página se quitó de `wiki/`, bórrala también allí. Después abre las páginas nuevas desde el [README](README.md) y desde el índice de la wiki: un enlace a una página que no existe lleva a la portada, sin avisar.

## Qué encaja

- **Una cosa que se reconoce por sí misma.** Si la persona tiene que recordar una opción, probablemente no es para la bandeja.
- **Un propósito por cosa.** Hace algo evidente y nada más.
- **Rápido.** Un comando local contesta al instante. Nada de red ni de trabajo pesado mientras se escribe.
- **Igual en todas partes.** Si vive en `crates/core`, funciona en la terminal, en la interfaz de terminal y en la ventana.

Si trabajas con un agente de código, dale [AGENTS.md](AGENTS.md): tiene el mapa del repositorio, las órdenes y las reglas. `CLAUDE.md` apunta al mismo archivo.

El paso a paso para añadir una está en la [wiki](https://github.com/ErvingMiranda/Maestro-Toolbox/wiki/Arquitectura#añadir-una-cosa-nueva).

## Qué no encaja

- Orquestar agentes o lanzar tareas de IA. Se quitó a propósito al pasar a la 1.0. Las rutinas ejecutan los programas que cada persona elige, sin saber qué son: nada en ellas debe depender de un proyecto o una herramienta concretos.
- Telemetría, cuentas propias o servicios intermedios.
- Borrar sin pasar por la Papelera, cerrar programas ajenos o «optimizar» el equipo.
- Escribir en Moodle sin mostrar antes el efecto y pedir confirmación.
- Sistemas de complementos, archivos de configuración largos u opciones para casos que nadie ha tenido. Los ajustes son pocos y se ven al momento: tema, estilo de lectura y atajo. Una rutina se crea y se cambia en la ventana; escribir su archivo a mano es posible, nunca necesario.
- Una dependencia nueva para lo que se resuelve en pocas líneas.

## Seguridad y convivencia

Los fallos de seguridad van por el [canal privado](SECURITY.md), no por un issue. Al participar aceptas el [código de conducta](CODE_OF_CONDUCT.md). Tu aporte se publica bajo la [licencia MIT](LICENSE) del proyecto.
