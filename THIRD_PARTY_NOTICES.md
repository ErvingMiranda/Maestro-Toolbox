# Avisos de terceros

La [licencia MIT](LICENSE) de Maestro cubre su propio código y documentación. Lo que aparece aquí pertenece a sus autores y conserva su licencia.

## Incluido en el repositorio

Estos archivos están en `app/ui/vendor` y viajan dentro de la aplicación. El único cambio es la hoja de estilos de KaTeX, que solo enlaza las fuentes en formato WOFF2.

| Componente | Versión | Licencia | Texto completo |
| --- | --- | --- | --- |
| [KaTeX](https://katex.org), con sus fuentes | 0.16.47 | MIT | [LICENSE](app/ui/vendor/katex/LICENSE) |
| [Mermaid](https://mermaid.js.org) | 12.4.1 | MIT | [LICENSE](app/ui/vendor/mermaid/LICENSE), [avisos](app/ui/vendor/mermaid/THIRD_PARTY_NOTICES) |
| [highlight.js](https://highlightjs.org) | 11.13.0 | BSD-3-Clause | [LICENSE](app/ui/vendor/highlight/LICENSE) |
| [Figtree](https://github.com/erikdkennedy/figtree) | Fontsource 5.3.1 | OFL-1.1 | [Licencia](app/ui/vendor/fonts/figtree-LICENSE.txt) |
| [Gabarito](https://github.com/naipefoundry/gabarito) | Fontsource 5.3.1 | OFL-1.1 | [Licencia](app/ui/vendor/fonts/gabarito-LICENSE.txt) |

## Bibliotecas de Rust

Se descargan al compilar y quedan enlazadas en los programas. [Cargo.lock](Cargo.lock) fija la versión exacta de cada una.

Las que Maestro usa directamente:

| Biblioteca | Para qué | Licencia |
| --- | --- | --- |
| [tauri](https://crates.io/crates/tauri) y [tauri-build](https://crates.io/crates/tauri-build) | Ventana | Apache-2.0 o MIT |
| [tauri-plugin-dialog](https://crates.io/crates/tauri-plugin-dialog) | Elegir archivos y carpetas | Apache-2.0 o MIT |
| [ratatui](https://crates.io/crates/ratatui) | Interfaz de terminal | MIT |
| [pulldown-cmark](https://crates.io/crates/pulldown-cmark) | Markdown | MIT |
| [ureq](https://crates.io/crates/ureq) | HTTPS con Moodle y GitHub, y saber si un programa ya responde | MIT o Apache-2.0 |
| [keyring](https://crates.io/crates/keyring) | Almacén de credenciales | MIT o Apache-2.0 |
| [serde](https://crates.io/crates/serde) y [serde_json](https://crates.io/crates/serde_json) | JSON | MIT o Apache-2.0 |
| [chrono](https://crates.io/crates/chrono) | Fechas | MIT o Apache-2.0 |
| [regex](https://crates.io/crates/regex) | Búsqueda en texto | MIT o Apache-2.0 |
| [sigstore-verify](https://crates.io/crates/sigstore-verify), sigstore-types y sigstore-trust-root (0.18.0) | Verificación de procedencia y raíz de confianza incluida | Apache-2.0 |
| [sha2](https://crates.io/crates/sha2) | Resúmenes SHA-256 | MIT o Apache-2.0 |
| [getrandom](https://crates.io/crates/getrandom) | Contraseñas desechables de las rutinas | MIT o Apache-2.0 |
| [sysinfo](https://crates.io/crates/sysinfo) | Procesador, memoria y discos | MIT |
| [rayon](https://crates.io/crates/rayon) | Medir carpetas en paralelo | MIT o Apache-2.0 |
| [trash](https://crates.io/crates/trash) | Papelera | MIT |
| [windows](https://crates.io/crates/windows) | Aplicaciones, accesos directos y lo que suena en Windows | MIT o Apache-2.0 |
| [tauri-plugin-single-instance](https://crates.io/crates/tauri-plugin-single-instance) | Una sola ventana | Apache-2.0 o MIT |
| [base64](https://crates.io/crates/base64) | Imágenes incrustadas y declaraciones firmadas | MIT o Apache-2.0 |

Entre las que llegan a través de ellas, estas no se ofrecen bajo la licencia MIT, o piden algo más. La tabla corresponde a la versión de Windows:

| Biblioteca | Llega con | Licencia |
| --- | --- | --- |
| [cssparser](https://crates.io/crates/cssparser), cssparser-macros, [selectors](https://crates.io/crates/selectors), dtoa-short, option-ext | tauri | MPL-2.0 |
| [aws-lc-rs](https://crates.io/crates/aws-lc-rs) y aws-lc-sys | rustls | ISC y Apache-2.0, con partes MIT y BSD-3-Clause |
| [rustls-webpki](https://crates.io/crates/rustls-webpki), [untrusted](https://crates.io/crates/untrusted) | rustls | ISC |
| [webpki-roots](https://crates.io/crates/webpki-roots) | ureq | CDLA-Permissive-2.0 |
| [subtle](https://crates.io/crates/subtle), alloc-no-stdlib, alloc-stdlib | rustls, brotli | BSD-3-Clause |
| [brotli](https://crates.io/crates/brotli) | tauri | BSD-3-Clause y MIT |
| [foldhash](https://crates.io/crates/foldhash) | varias | Zlib |
| [tao](https://crates.io/crates/tao) | tauri | Apache-2.0 |
| [ryu](https://crates.io/crates/ryu) | ratatui | Apache-2.0 o BSL-1.0 |
| Familia [ICU4X](https://crates.io/crates/icu_provider) | url | Unicode-3.0 |

El código fuente de las bibliotecas MPL-2.0 se usa sin cambios y está disponible en crates.io.

La lista completa, con la licencia de cada paquete según la declara su autor:

```sh
cargo tree --workspace -e normal --prefix none -f "{p} {l}"
```
