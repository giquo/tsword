# tSword

```
    _  (O)
    \ \//
     \ \
    /// \
   /// \_\
  ///
 ///
|_/  t S w o r d
```

Una Biblia para la terminal, escrita en Rust.

- **Comando:** `tsword`
- **Traducciones libres**, descargadas y guardadas localmente desde los repositorios SWORD (CrossWire, eBible.org y otros): unos 2100 módulos en cientos de idiomas.
- **Números Strong** en el texto y **diccionarios Strong** hebreo y griego.
- **TUI con vim motions**: versiones en paralelo, panel Strong (`K`), búsqueda, marcadores y gestor de paquetes (`gp`). Ver [docs/DISENO.md](docs/DISENO.md).

## TUI

```sh
tsword        # abre la TUI (? o F1 muestra las teclas)
```

`j`/`k` versículo · `{`/`}` capítulo · `[[`/`]]` libro · `:Jn 3:16` ir a · `/` buscar · `g/` reanudar la búsqueda · `w`/`W` palabra · `K` Strong (en su panel, `w`/`b` recorren las referencias a otros números, `Enter` salta y `Retroceso` vuelve) · `gd` diccionario · `s` mostrar Strong · `gv`/`gb`/`gc` elegir versión, libro y capítulo · `Ctrl-w v` paralelo · `Ctrl-w b` enlazar/soltar panel · `gp` paquetes · `Espacio q` cerrar diccionario o panel · `Espacio ,` ajustes · `:q` salir.

Con ratón o pantalla táctil: toca un panel para enfocarlo y una palabra para poner ahí el cursor (otra vez para ver su número Strong); toca una referencia del panel Strong para ir a ese número; toca la versión, el libro o el capítulo para elegirlos; la rueda o deslizar desplaza. Para seleccionar texto con el ratón de la forma habitual, mantén `Shift`.

### Comandos

Los comandos van en inglés; `Tab` completa sus opciones y `↑`/`↓` (o `Ctrl-p`/`Ctrl-n`) recuperan los anteriores que empiecen por lo que lleves escrito.

| Comando | Para qué |
|---|---|
| `:find TEXT` | buscar en toda la Biblia |
| `:strong G26` | número Strong |
| `:v MOD` | cambiar de versión |
| `:vs MOD` · `:split MOD` · `:close` · `:only` | paneles |
| `:dict NAME\|all\|auto` | diccionarios del panel Strong |
| `:set dict=right\|left\|bottom` · `:set strongs` | ajustes |
| `:hl yellow\|blue\|green\|orange\|user` · `:hl x` | resaltar |
| `:theme NAME` | colores |
| `:lang en\|es\|pt\|fr\|it\|de` | idioma de la interfaz |
| `:settings` (o `Espacio ,`) | todos los ajustes en un cuadro |
| `:pkg` · `:help` · `:about` · `:q` | paquetes, ayuda, acerca de, salir |

Al volver a abrirla, la TUI queda exactamente como se dejó: paneles, versículos, panel Strong y tema.

## CLI

```sh
tsword refresh                         # descarga los catálogos
tsword update                          # actualiza tsword
tsword search -l es -s                 # Biblias en español con Strong
tsword search reina valera
tsword info SpaRV1909
tsword install SpaRV1909 StrongsHebrew StrongsGreek
tsword read SpaRV1909 "Juan 3:16-18"
tsword read SpaRV1909 -s "1 Jn 4:8"     # con números Strong
tsword strong G26
tsword list
tsword remove SpaRV1909
tsword import ~/Downloads/MyBible      # módulos de MyBible
```

La interfaz está en inglés, español, portugués, francés, italiano y alemán. La primera vez se usa el idioma del sistema; `:lang pt` lo cambia y queda guardado. `--ui-lang` o `TSWORD_LANG` lo fijan por una vez.

## Módulos de MyBible

`tsword import` lee los `.SQLite3` de [MyBible](https://mybible.zone) que ya tengas (un archivo o una carpeta): Biblias, con sus títulos y números Strong, y diccionarios Strong, como el español. Comentarios, referencias cruzadas y subtítulos todavía no. Solo entran los libros y versículos de la numeración protestante.

tsword no descarga ni descifra módulos, y no incluye ninguno: cada traducción conserva su licencia, así que no los redistribuyas.

## Instalar

Linux (x86_64) y Termux en Android (aarch64 y armv7), sin Rust ni compilar:

```sh
curl -fsSL https://raw.githubusercontent.com/giquo/tsword/main/get.sh | sh
```

Queda una sola copia: en `~/.cargo/bin` si tienes Rust, si no en `~/.local/bin` (Termux: `$PREFIX/bin`); si había otra en la otra carpeta, se borra. Con `--prefix DIR` eliges tú y no se borra nada.

Para actualizarlo: `tsword update`, que baja el binario ya compilado cuando lo hay, también si se instaló con cargo. La TUI avisa cuando hay una versión nueva (consulta GitHub una vez al día; se quita con `:set nocheckupdates`).

Para quitarlo: el mismo comando con `| sh -s -- --uninstall`. Las Biblias, los ajustes y los resaltados no se tocan.

Para publicar una versión: súbela en `Cargo.toml`, haz commit y empuja el tag `vX.Y.Z`; GitHub Actions compila los binarios y crea el release.

## Compilar

```sh
cargo build --release
./target/release/tsword --help
```

## Licencia

El código es GPL-3.0-or-later. Cada módulo bíblico tiene su propia licencia, que se muestra en `search` e `info`.

Las tablas de versificación (`src/sword/versification_data.rs`) se generan con `tools/gen_versification.py` a partir de los datos de la biblioteca [SWORD](https://crosswire.org/sword/) de CrossWire.
