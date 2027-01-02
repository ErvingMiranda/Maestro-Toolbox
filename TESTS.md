# Guía de pruebas

Para elegir una prueba útil y saber cuándo hace falta comprobar más.

- [Antes de escribir o cambiar una prueba](#antes-de-escribir-o-cambiar-una-prueba)
- [Qué ejecutar](#qué-ejecutar)
- [Cuándo ampliar](#cuándo-ampliar)
- [Una útil y una frágil](#una-útil-y-una-frágil)
- [Pruebas a vigilar](#pruebas-a-vigilar)

## Antes de escribir o cambiar una prueba

También al revisar la de otra persona, contesta:

1. **¿Qué fallo detecta?** Dilo en una frase.
2. **¿Qué resultado observable protege?** Un archivo, un mensaje, una escritura que no debe ocurrir, un formato público.
3. **¿Llega al código real?** Si todo lo que ejercita es de mentira, no prueba Maestro.
4. **¿Qué añade a las que ya hay?** Repetir entre capas solo vale si cada capa garantiza algo distinto.

Una refactorización correcta debería dejarla en verde. La lógica nueva lleva además [una prueba que falla sin ella](CONTRIBUTING.md#antes-de-enviar-un-cambio).

- El resultado esperado se escribe a mano: no lo calcules con la misma fórmula que pruebas. No copies configuración, traducciones ni detalles internos, salvo que sean un contrato.
- La accesibilidad, los formatos públicos (como el [de las rutinas](wiki/Formato-de-rutinas.md)) y lo que se pidió expresamente sí se comprueban.
- Datos inventados y entornos aislados. Moodle, la red, los agentes y el almacén de credenciales se simulan.
- Si una prueba falla, averigua por qué antes de tocarla. Junta dos solo si la que queda detecta lo mismo.

## Qué ejecutar

Las órdenes vigentes están en [AGENTS.md](AGENTS.md#órdenes) y en [CONTRIBUTING.md](CONTRIBUTING.md#antes-de-enviar-un-cambio). Lo que se exige en cada Pull Request está en [ci.yml](.github/workflows/ci.yml).

| Cambias | Empieza por |
| --- | --- |
| `crates/` | `cargo test` |
| `app/src/` | `cargo test -p maestro-app` |
| `app/ui/` | `node --test app/pruebas/ventana.test.js` |
| `scripts/publicar.py` | `python -B -m unittest discover -s scripts` |
| Una rutina de ejemplo | `cargo run -- comprobar <archivo>` |
| Solo documentación | Lee el diff y abre cada enlace |

Mientras trabajas, filtra por nombre (`cargo test -p maestro-core rechazo`). Antes de entregar código, pasa [la lista completa](CONTRIBUTING.md#antes-de-enviar-un-cambio).

Al probar a mano, no toques tus datos. En PowerShell:

```powershell
$env:MAESTRO_HOME = Join-Path $env:TEMP "maestro-prueba"
```

## Cuándo ampliar

Cubre el recorrido principal y los fallos probables o graves. Un caso raro merece prueba si puede perder datos, filtrar una contraseña o dejar el equipo a medias.

| Si el cambio toca | Comprueba además |
| --- | --- |
| Rutinas | Detener, fallar y recoger; que tu repositorio quede igual |
| Archivos | Nombres con espacios y tildes, archivo ausente u ocupado, y que nada se pise sin avisar |
| Terminal | Lo que imprime y lo que deja hecho, no solo el código de salida |
| Ventana | Los dos temas, solo teclado y movimiento reducido |
| Instalación | En un Windows aislado (por ejemplo, Windows Sandbox): instalación limpia y actualización; versión y programas instalados, PATH y atajo |
| Recuperación | Cortar a la mitad y repetir: no duplica ni da por hecho lo que falta |
| Varios sistemas | Espera a los tres de la CI; tu equipo solo prueba el tuyo |

## Una útil y una frágil

**Útil:** [`un_rechazo_nunca_se_cuenta_como_exito`](crates/core/src/academia/tests.rs). Un Moodle de mentira rechaza una entrega; la prueba exige que Maestro lo diga y cuenta qué escrituras llegaron a salir. Ejecuta el código real de Academia sin red ni datos de nadie, y sobrevive a que lo reorganices.

**Frágil:** «el instalador terminó con código 0, así que funciona». Puede salir con 0 y dejar un programa sin copiar, la versión anterior o el PATH cambiado de orden.

**Alternativa:** instala el paquete real en un Windows aislado y mira el resultado: que estén los programas, que digan la versión nueva y que PATH y atajo sigan como debían. Una prueba de las funciones del instalador ayuda, pero no sustituye esto.

## Pruebas a vigilar

Muestra tomada de registros de CI ya existentes (2 de enero de 2027, Windows); no se revisó todo el conjunto. No hay duración por prueba ni datos sobre redundancia.

| Prueba | Señal | Qué protege | Decisión |
| --- | --- | --- | --- |
| `un_rechazo_nunca_se_cuenta_como_exito` | Falló en el caso `save-denied` en el [primer intento](https://github.com/ErvingMiranda/Maestro-Toolbox/actions/runs/53336385904/attempts/1) y pasó al repetir; causa sin determinar | Un rechazo no se anuncia como entrega | Conservar; investigar, y que el fallo muestre el mensaje recibido |
| [`una_contrasena_escrita_en_un_archivo_no_se_guarda`](crates/core/src/routines/tests.rs) | Más de 60 s en los dos intentos de esa ejecución | Ninguna contraseña queda escrita en disco | Conservar; medirla sola antes de reescribir |
| [`una_condicion_que_nunca_se_cumple_no_se_guarda`](crates/core/src/routines/tests.rs) | Más de 60 s en los dos intentos de esa ejecución | No se guarda una rutina con un paso que nunca correría | Conservar; medirla sola antes de reescribir |
