# The Console Word

Una Biblia para la terminal, escrita en Rust.

- **Comando:** `console-word`
- **Traducciones libres**, descargadas y guardadas localmente desde los repositorios SWORD (CrossWire, eBible.org y otros): unos 2100 módulos en cientos de idiomas.
- **Números Strong** en el texto y **diccionarios Strong** hebreo y griego.
- **TUI con vim motions**: versiones en paralelo, panel Strong (`K`), búsqueda, marcadores y gestor de paquetes (`gp`). Ver [docs/DISENO.md](docs/DISENO.md).

## TUI

```sh
console-word        # abre la TUI (? o F1 muestra las teclas)
```

`j`/`k` versículo · `{`/`}` capítulo · `[[`/`]]` libro · `:Jn 3:16` ir a · `/` buscar · `w`/`W` palabra · `K` Strong · `gd` diccionario · `s` mostrar Strong · `Ctrl-w v` paralelo · `Ctrl-w b` enlazar/soltar panel · `gp` paquetes · `:tema` colores · `:q` salir.

Al volver a abrirla, la TUI queda exactamente como se dejó: paneles, versículos, panel Strong y tema.

## CLI

```sh
console-word update                          # descarga los catálogos
console-word search -l es -s                 # Biblias en español con Strong
console-word search reina valera
console-word info SpaRV1909
console-word install SpaRV1909 StrongsHebrew StrongsGreek
console-word read SpaRV1909 "Juan 3:16-18"
console-word read SpaRV1909 -s "1 Jn 4:8"     # con números Strong
console-word strong G26
console-word list
console-word remove SpaRV1909
```

Para usar la interfaz en inglés: `--ui-lang en` o `CONSOLE_WORD_LANG=en`.

## Compilar

```sh
cargo build --release
./target/release/console-word --help
```

## Licencia

El código es GPL-3.0-or-later. Cada módulo bíblico tiene su propia licencia, que se muestra en `search` e `info`.

Las tablas de versificación (`src/sword/versification_data.rs`) se generan con `tools/gen_versification.py` a partir de los datos de la biblioteca [SWORD](https://crosswire.org/sword/) de CrossWire.
