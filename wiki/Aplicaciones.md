Tus aplicaciones en un solo lugar, y Maestro a una tecla de distancia. Todo lo de esta página funciona, por ahora, solo en Windows.

## Abrir una aplicación

| Dónde | Cómo |
| --- | --- |
| Terminal | `mst abrir spotify`. Basta con parte del nombre |
| Bandeja de la ventana | Escribe `abrir spotify` y pulsa Enter |
| Vista **Apps** | Búscala y pulsa Enter, o haz clic |

![Vista Apps](https://raw.githubusercontent.com/ErvingMiranda/Maestro-Toolbox/main/docs/assets/apps.png)

Maestro muestra las del menú Inicio, también las de Microsoft Store. Si no conoce el nombre, no intenta abrir nada parecido a un programa: te lo dice.

## Favoritas

Pulsa la estrella junto a una aplicación. Aparecerá arriba en **Apps** y también en la pantalla de inicio. Pulsa otra vez para quitarla.

## Abrir Maestro con el teclado

```powershell
mst atajo m
```

Desde ese momento, **Ctrl + Alt + M** abre Maestro estés donde estés. Si ya está abierto, lo trae al frente. Vale cualquier letra menos la Q y la E.

| Escribes | Qué pasa |
| --- | --- |
| `mst atajo` | Dice cuál tienes |
| `mst atajo k` | Lo cambia a Ctrl + Alt + K |
| `mst atajo no` | Lo quita |

### Cómo funciona

El atajo se guarda en el acceso directo de Maestro del menú Inicio, y es Windows quien está atento a las teclas. Maestro no arranca con el equipo ni se queda en segundo plano.

### Si no responde

- Otro programa puede estar usando la misma combinación. Prueba con otra letra.
- Si borraste Maestro del menú Inicio, vuelve a instalarlo: el atajo vive ahí.
- La Q y la E no se pueden usar: Windows trata `AltGr` como `Ctrl+Alt`, y con esas letras se escriben `@` y `€`.
