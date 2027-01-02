## Windows 10 y 11

1. Abre la [última versión publicada](https://github.com/ErvingMiranda/Maestro-Toolbox/releases/latest) y descarga el instalador, `Maestro_1.4.0_x64-setup.exe` (el número cambia con cada versión).
2. Ejecútalo. Se instala solo para tu usuario y no pide permisos de administrador.
3. Si aparece el aviso azul de SmartScreen, lee la sección siguiente.
4. Al terminar tendrás **Maestro** en el menú Inicio, y los comandos `mst` y `maestro` en el PATH.
5. Abre una terminal **nueva**. Las que ya estaban abiertas no conocen el PATH actualizado.

```powershell
mst --version
mst tareas demo
```

### El aviso de SmartScreen

El instalador no tiene firma de código, así que Windows puede decir que protegió tu equipo. Comprueba primero que lo bajaste de la página de Releases de `ErvingMiranda/Maestro-Toolbox`. Si es así, pulsa **Más información** y luego **Ejecutar de todas formas**.

Para ir un paso más allá, compara el archivo con `SHA256SUMS.txt`, publicado en la misma página:

```powershell
Get-FileHash .\Maestro_1.4.0_x64-setup.exe
```

Si usas [GitHub CLI](https://cli.github.com), esta orden comprueba que el archivo se construyó en GitHub a partir de este repositorio:

```powershell
gh attestation verify .\Maestro_1.4.0_x64-setup.exe --repo ErvingMiranda/Maestro-Toolbox
```

Y si prefieres no confiar en un instalador sin firmar, [compílalo tú](#compilar-desde-el-código).

### Si `mst` no se reconoce

El PATH es la lista de carpetas donde la terminal busca programas.

1. Cierra todas las ventanas de la terminal y abre una nueva. La terminal integrada de un editor hereda el PATH del editor: reinícialo también.
2. Comprueba qué encuentra Windows:

   ```powershell
   Get-Command mst, maestro
   ```

## macOS y Linux (experimental)

El código compila y pasa las pruebas en ambos sistemas, pero nadie ha probado la ventana a mano. Si algo falla, [cuéntalo](https://github.com/ErvingMiranda/Maestro-Toolbox/issues/new/choose): ayuda mucho.

Busca el paquete de tu sistema en la [página de Releases](https://github.com/ErvingMiranda/Maestro-Toolbox/releases/latest):

- **macOS**, `.dmg`. Solo para Mac con Apple Silicon. No está certificada por Apple, así que macOS la bloquea la primera vez: intenta abrirla, ve a **Ajustes del Sistema → Privacidad y seguridad** y pulsa **Abrir de todos modos**. Los comandos quedan dentro de ella; para usarlos en la terminal, añade su carpeta al PATH en `~/.zshrc`:

  ```sh
  export PATH="/Applications/Maestro.app/Contents/MacOS:$PATH"
  ```

- **Linux**, `.deb` para Debian y Ubuntu, con la ventana y los comandos, o `.AppImage` para probar la ventana sin instalar nada.

Si el paquete no funciona o no hay uno para tu equipo, [compílalo](#compilar-desde-el-código).

En Linux, Academia guarda la sesión con Secret Service. Necesitas un llavero activo que lo ofrezca, como GNOME Keyring o KWallet.

## Compilar desde el código

Necesitas Git y Rust 1.101 o posterior ([rustup.rs](https://rustup.rs)). La ventana usa Tauri y pide además las [dependencias de tu sistema](https://v2.tauri.app/start/prerequisites/): las herramientas de C++ de Visual Studio en Windows, las de línea de comandos de Xcode en macOS y WebKitGTK en Linux.

```sh
git clone https://github.com/ErvingMiranda/Maestro-Toolbox.git
cd Maestro-Toolbox
cargo build --release --workspace
```

Con `cargo build --release`, sin `--workspace`, compilas solo los comandos. Los programas quedan en `target/release`:

- `mst` y `maestro`: los comandos y la interfaz de terminal.
- `maestro-app`: la ventana.

Cópialos juntos a una carpeta de tu PATH. `mst` busca la ventana **en su misma carpeta**; si los separas, `mst apuntes.md` no la encontrará. Por ejemplo, en Linux:

```sh
mkdir -p ~/.local/bin
cp target/release/mst target/release/maestro target/release/maestro-app ~/.local/bin/
```

## Actualizar

Escribe `actualizar` en la ventana y pulsa **Consultar**, o ejecuta `mst actualizar`. Solo entonces se consulta GitHub. Verás tu versión, la última estable y la fecha de publicación.

Si hay una versión más reciente, elige **Descargar y verificar** o copia la orden completa que muestra la terminal. En Linux elige el mismo formato que ya utilizas. Puedes cancelar en la ventana o interrumpir la orden con Ctrl+C. La cancelación puede tardar mientras GitHub responde.

Maestro comprueba el tamaño, la huella SHA-256 y la procedencia firmada del paquete. Guarda la descarga verificada en una carpeta nueva dentro de `descargas`, en la carpeta de datos de Maestro. No abre ni instala el archivo. Si falla la verificación, descarta la descarga. Consulta la [página de versiones](https://github.com/ErvingMiranda/Maestro-Toolbox/releases/latest) si necesitas la vía manual.

Cierra Maestro antes. En Windows, el instalador pregunta si quitar primero la versión anterior: elige **No desinstalar** y conservarás también el icono que tengas anclado en la barra de tareas. Con cualquiera de las dos opciones siguen ahí tus notas, ajustes, favoritas, rutinas y el atajo de teclado.

## Desinstalar

1. Si conectaste Moodle, [[cierra la sesión|Academia#cerrar-la-sesión]] antes. El desinstalador no borra el almacén de credenciales.
2. Si usas rutinas, elimina las que guardan una contraseña, por lo mismo, y borra lo que haya en **Copias de trabajo**, que puede ocupar mucho. Si ya desinstalaste, las copias están en `%LOCALAPPDATA%\Maestro\entornos` (Windows), `~/Library/Caches/Maestro/entornos` (macOS) o `~/.cache/maestro/entornos` (Linux).
3. Si pusiste una clave de YouTube, quítala con `mst desconectar youtube`.
4. Si conectaste Claude Code, escribe `mst desconectar claude`. Mira [[Límites|Limites#quitarlo]].
5. En Windows, ve a **Configuración → Aplicaciones → Aplicaciones instaladas → Maestro → Desinstalar**. Si lo compilaste, borra los tres programas.
6. Tus notas, el tema y los recientes siguen en `%APPDATA%\Maestro` (Windows) o `~/.config/maestro` (macOS y Linux). Borra esa carpeta solo si no quieres conservarlos.
