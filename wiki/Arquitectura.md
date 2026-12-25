Hay un solo cerebro y tres formas de hablarle. Quien decide qué es cada cosa es `crates/core`; la terminal, la interfaz de terminal y la ventana solo preguntan y muestran.

```mermaid
flowchart TD
    cmd["mst y maestro<br/>crates/cli"]
    tui["Interfaz de terminal<br/>crates/cli/src/tui.rs"]
    win["Ventana<br/>app"]

    subgraph core["crates/core"]
        detect["detect<br/>¿qué es esto?"]
        thing(["Thing"])
        describe["describe<br/>título y contenido"]
        run["run<br/>hacerlo"]
        detect --> thing
        thing --> describe
        thing --> run
    end

    cmd --> detect
    tui --> detect
    win --> detect
    run --> store[("Notas, ajustes<br/>y recientes")]
    run --> moodle["Moodle"]
    run --> codex["Agentes de código"]
    run --> eq["Equipo, espacio<br/>y aplicaciones"]
    run --> os["Navegador o aplicación<br/>del sistema"]
```

- `detect` recibe texto y devuelve una `Thing`. No escribe nada ni usa la red, porque se ejecuta con cada tecla.
- `describe` da el título y el contenido que se enseñan antes de actuar.
- `run` hace lo que corresponda y devuelve lo que hay que decir, o el error.

La visión completa, con cada módulo y las decisiones de fondo, está en [docs/arquitectura.md](https://github.com/ErvingMiranda/Maestro-Toolbox/blob/main/docs/arquitectura.md).

## Añadir una cosa nueva

Supón que quieres que `mst 0b1010` responda `10`. Tocas tres archivos de `crates/core/src`: `lib.rs`, `detect.rs` y `action.rs`.

**1. Dale un nombre** en `enum Thing`:

```rust
Binary(u64),
```

**2. Reconócela** en `detect`:

```rust
if let Some(n) = low
    .strip_prefix("0b")
    .and_then(|b| u64::from_str_radix(b, 2).ok())
{
    return Thing::Binary(n);
}
```

El orden importa. `0b1010` también son seis dígitos hexadecimales, así que esto va **antes** de la comprobación de colores. Pregúntate siempre qué otra cosa podría parecerse a la tuya.

**3. Descríbela** en `describe`:

```rust
Thing::Binary(n) => ("Un binario", n.to_string()),
```

**4. Hazla** en `run`. Si basta con mostrar el resultado, súmala al grupo que devuelve la descripción:

```rust
| Thing::Binary(_) => Ok(describe(t).1),
```

El compilador te avisa si olvidas el paso 3 o el 4: ambos `match` cubren todos los casos.

**5. Pruébala**, incluido lo que no debe atrapar:

```rust
assert_eq!(detect("0b1010"), Thing::Binary(10));
assert_eq!(detect("0b12ff"), Thing::Color(11, 18, 255));
```

Con esto ya funciona en los tres sitios. En la ventana aparece como texto; si quieres letra grande y botón de copiar, añade su caso en `think`, en `app/src/main.rs`.

Si es una orden con nombre, como `tareas`, súmala también a `COMMANDS` para que las erratas la sugieran, y a la ayuda en `crates/cli/src/lib.rs`.

Antes de enviar el cambio, mira [CONTRIBUTING.md](https://github.com/ErvingMiranda/Maestro-Toolbox/blob/main/CONTRIBUTING.md).
