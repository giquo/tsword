# tSword: diseño

Biblia para la terminal escrita en Rust. Comando: `tsword`.

## Objetivos

1. Leer la Biblia en la terminal con una TUI cómoda y navegación con vim motions.
2. Usar solo traducciones libres o de distribución gratuita, descargadas y guardadas localmente, para leer sin conexión.
3. Mostrar números Strong y consultar el diccionario Strong (hebreo y griego) sin salir del texto.
4. Buscar, instalar y quitar versiones en muchos idiomas desde un catálogo.

## Fuente de los paquetes: repositorios SWORD

Usamos el formato **SWORD** de CrossWire, el estándar de Xiphos, BibleTime, AndBible y otros programas. Entre los repositorios HTTPS de la lista maestra de CrossWire hay unos 2100 módulos (~1890 sin contar los cifrados de pago):

| Repositorio | Módulos | Notas |
|---|---:|---|
| CrossWire | ~430 | Biblias, diccionarios Strong, comentarios |
| eBible.org | ~1530 | Biblias en cientos de idiomas, varias con Strong |
| CrossWire Beta / Attic / Wycliffe | ~140 | |
| Bible.org, DBG, Lockman | ~10 | Algunos cifrados (de pago) |

Cada módulo trae un `.conf` con metadatos. De ahí sacamos:

- **Strong**: `Feature=StrongsNumbers` o un filtro `*Strongs` en el texto. Para los diccionarios, `Feature=HebrewDef` / `GreekDef`.
- **Licencia** (`DistributionLicense`), idioma, tamaño, versificación y morfología.
- **Bloqueado**: `CipherKey=` vacío significa que hay que comprar la clave. Esos módulos se ocultan por defecto.

> El dato de Strong viene del `.conf`, que escribe quien publica el módulo, y no siempre es cierto. Por ejemplo, `SpaRV` dice traer Strong pero el texto actual no los incluye. En cambio, `SpaRV1909` y `spaRV1909eb` sí los traen.

### Biblioteca local

Los módulos se guardan con la misma estructura que una biblioteca SWORD, así que son compatibles con otros programas:

```
~/.local/share/tsword/
  mods.d/<módulo>.conf
  modules/texts/ztext/<módulo>/{ot,nt}.{bzs,bzv,bzz}
  modules/lexdict/...
~/.cache/tsword/catalogs/<repo>.tar.gz
```

`TSWORD_HOME=<dir>` cambia ambas rutas (útil para pruebas).

Antes el programa se llamaba `console-word`: si existen sus carpetas y las de `tsword` no, se mueven solas al arrancar.

### Lector SWORD propio, en Rust puro

No dependemos de la biblioteca C++ de SWORD. Implementamos:

- [x] `.conf` (claves repetidas, continuación de línea, `About` en RTF).
- [x] `zText` / `zText4` (bloques zlib) y `RawText` / `RawText4`.
- [x] `zLD` / `RawLD` / `RawLD4`: diccionarios, incluidos los `@LINK`.
- [x] Las 18 versificaciones de SWORD (KJV, NRSV, Catholic, Vulg, Synodal, LXX...), generadas desde `canon*.h` con `tools/gen_versification.py`.
- [x] Cifrado Sapphire, para los módulos libres que vienen cifrados con clave pública (p. ej. `SpaRV1909`).
- [x] Marcado OSIS, GBF y ThML: palabras de Jesús, palabras añadidas, títulos, notas y números Strong.
- [ ] Compresión LZSS (~9 módulos antiguos), XZ y BZIP2.
- [ ] `RawGenBook` (libros) y comentarios `zCom`.
- [ ] Mapeo entre versificaciones, para comparar versiones en paralelo.

## CLI (etapa 1, ya funciona)

```
tsword refresh                    # descarga catálogos
tsword update                     # actualiza tsword
tsword search [texto] [-l es] [-s] [-t bible|dictionary|commentary|book|all]
tsword info SpaRV1909
tsword install SpaRV1909 StrongsHebrew StrongsGreek
tsword list | remove <módulo>
tsword read SpaRV1909 "Juan 3:16-18" [-s]
tsword strong H7225 | G26
```

Las referencias aceptan nombres en español e inglés, abreviaturas, sin importar tildes ni mayúsculas: `Jn 3.16`, `1 Juan 1:9`, `Sal 23`, `Gn 1:31-2:3`, `John.3.16`. Si la abreviatura es ambigua (`Jo`), se listan las opciones.

## TUI (etapa 2, ya funciona)

`tsword` sin argumentos abre la TUI, hecha con `ratatui`. Si no hay ninguna Biblia instalada, abre el gestor de paquetes.

Al volver a abrirla, todo queda como estaba: versiones, distribución de los paneles (`Ctrl-w v` / `Ctrl-w s`), cuáles están sueltos y dónde, el panel con foco, el desplazamiento de cada uno, la palabra bajo el cursor, la entrada abierta en el panel Strong, los marcadores, el historial de saltos, la última búsqueda, el tema, si se muestran los Strong y si el diccionario está fijo. Todo se guarda en `<datos>/state.txt` en cuanto cambia (escribiendo primero un archivo temporal), así que se conserva aunque se cierre la ventana de la terminal sin `:q`.

Los versículos resaltados van aparte, en `<datos>/highlights.txt`, por referencia OSIS (`John.3.16=amarillo`): no dependen de la versión, así que un resaltado se ve en todas.

```
 Libros       ░ Cap. ░ SpaRV1909 · Juan 3                 ░ Diccionario
 Lucas        ░ 2    ░   14 Y como Moisés levantó la      ░ ἀγάπη  agape
 Juan         ░ 3    ░      serpiente en el desierto...   ░
 Hechos       ░ 4    ░ ▌ 16 Porque de tal manera amó Dios ░ from 25; love, i.e.
 Romanos      ░ 5    ░      al mundo, que ha dado á su    ░ affection or
 ...          ░ ...  ░      Hijo unigénito...             ░ benevolence...
 NORMAL  Juan 3:16  SpaRV1909                                       Strong ✓  es
```

Paneles de lectura y diccionario Strong (`K` lo llena; en pantallas anchas está siempre, salvo que se oculte con `gd`). Los paneles no llevan borde: cada uno tiene un fondo algo más claro que el de la pantalla, que asoma entre ellos, y en su primera fila tres selectores: versión, libro y capítulo. `Ctrl-w v` añade otro panel al lado y `Ctrl-w s` debajo.

### Keymap (vim motions)

| Tecla | Acción |
|---|---|
| `j` / `k` | versículo siguiente / anterior (`5j` acepta contador) |
| `w` / `b` (`e` = `w`) | palabra siguiente / anterior: el cursor de palabra, para Strong |
| `W` / `B` | palabra siguiente / anterior **con número Strong** (sin salir del capítulo) |
| `0` / `$` | primera / última palabra del versículo |
| `}` / `{` | capítulo siguiente / anterior |
| `]]` / `[[` | libro siguiente / anterior |
| `gg` / `G` | primer / último versículo; `12G` = versículo 12 |
| `H` / `M` / `L` | versículo arriba / al medio / abajo de la pantalla |
| `Ctrl-d` / `Ctrl-u`, `Ctrl-f` / `Ctrl-b`, `Ctrl-e` / `Ctrl-y` | media página / página / una línea |
| `zz` / `zt` / `zb` | centrar / arriba / abajo |
| `/` | diálogo de búsqueda en toda la Biblia: busca mientras se escribe, sin importar tildes; `Tab` / `Shift-Tab` cambia de versión, `↑` `↓` (o `Ctrl-p` `Ctrl-n`) mueve, `Enter` va al versículo, `Esc` pasa a modo normal (`j` `k` `g` `G` `Ctrl-d` `Ctrl-u` mueven, `i` vuelve a escribir, `Esc` o `q` cierra). Junto a la lista se ve el capítulo del resultado marcado. Después, `n` / `N` para siguiente / anterior |
| `g/` | reanudar la búsqueda: el diálogo como se dejó, en modo normal |
| `:find TEXTO` | abre el mismo diálogo con ese texto ya escrito |
| `K` | diccionario Strong de la palabra bajo el cursor (la primera con Strong, si no hay cursor) |
| `gd` | mostrar / ocultar el panel del diccionario en pantallas anchas (oculto, `K` lo vuelve a abrir mientras haya una entrada) |
| `s` | mostrar / ocultar números Strong |
| `Ctrl-w v` / `Ctrl-w s` | abrir otra versión al lado / debajo (los paneles enlazados siguen el mismo versículo; se pueden combinar) |
| `Ctrl-w b`, `:set sync` / `:set nosync` | enlazar / soltar el panel con foco: uno suelto ("suelto" en el título) se mueve por su cuenta; al enlazarlo, los demás enlazados saltan a su versículo |
| `Ctrl-h` / `Ctrl-j` / `Ctrl-k` / `Ctrl-l` (o `Ctrl-w h/j/k/l`), `Ctrl-w w` | moverse (según la posición en pantalla) entre los paneles y el panel Strong (con foco: `j`/`k` desplazan) |
| en un selector | escribir filtra; `↑` `↓` o `Ctrl-p` `Ctrl-n` mueven (en la cuadrícula de capítulos, también `h` `j` `k` `l`), `Tab` / `Shift-Tab` pasa a otro selector, `Enter` elige (tras el libro, el capítulo), `Esc` cierra |
| `Ctrl-w q` / `Ctrl-w o` | cerrar este panel / dejar solo este |
| `:set dict=derecha` / `izquierda` / `abajo` | dónde va el diccionario (se recuerda; en pantallas estrechas va abajo) |
| `:about` | logo, versión y licencia |
| `/` + `G26` / `H430` | versículos con ese número Strong, sus traducciones y los libros donde más sale; `Enter` en el panel Strong abre lo mismo |
| `:dic NOMBRE` / `todos` / `auto` | diccionario del panel Strong (`auto`: los del idioma de la interfaz); `Tab` muestra las opciones |
| `?` / `F1` | ayuda por secciones: `/` busca, `h`/`l` pliegan y abren, `Enter` ejecuta la tecla |
| `gv` / `gb` / `gc` | selector de versión / libro / capítulo del panel con foco |
| `:v` + `Tab` | menú con las versiones instaladas (también en `:vs`, `:sp` y `:tema`) |
| `r` + color | abre un cuadro con los colores y su número; resalta la selección del modo visual o el versículo actual (`3r1`: este y los dos siguientes): `1`/`a` amarillo, `2`/`z` azul, `3`/`v` verde, `4`/`n` naranja, `5`/`u` propio, `x` quitar. El mismo color otra vez lo quita. Los colores salen del tema: una tonalidad apagada para temas oscuros y otra pastel para claros |
| `m{a-z}` / `'{a-z}` / `''` | poner marcador / ir al marcador / volver al salto anterior |
| `Ctrl-o` / `Ctrl-i` (Tab) | historial de saltos: atrás / adelante |
| `gp` | gestor de paquetes |
| `?`, `F1`, `:help` | ayuda con las teclas |
| `Espacio q` | cerrar el panel Strong o, si no está abierto, el panel actual (`q` sola no cierra; para salir, `:q`) |

### Ratón y pantalla táctil

Un toque enfoca el panel y pone el cursor en el versículo o la palabra; en la palabra que ya lo tiene, abre su número Strong. Los botones de versión, libro y capítulo abren sus listas, donde se elige tocando; tocar fuera las cierra. La rueda (o deslizar) avanza por el texto, el diccionario y las listas. En los demás cuadros los toques todavía no hacen nada.

### Comandos `:`

| Comando | Acción |
|---|---|
| `:Jn 3:16`, `:Sal 23`, `:1 Juan 4` | ir a una referencia (español o inglés) |
| `:16`, `:3:16` | versículo del capítulo actual / capítulo y versículo del libro actual |
| `:v MÓDULO` (Tab completa) | cambiar la versión del panel |
| `:vs MÓDULO` / `:sp MÓDULO` | abrir una versión al lado / debajo |
| `:close`, `:only` | cerrar el panel / dejar solo este |
| `:strong G26` | buscar un número Strong |
| `:hl COLOR`, `:hl x` | resaltar (amarillo, azul, verde, naranja, user) / quitar el resaltado de la selección o el versículo |
| `:hl user #RRGGBB` | elegir el color propio (`user`) |
| `:set strongs`, `:set nostrongs`, `:set strongs!` | mostrar / ocultar / alternar los Strong |
| `:set dict`, `:set nodict`, `:set dict!` | mostrar / ocultar / alternar el panel del diccionario |
| `:pkg` | gestor de paquetes |
| `:tema`, `:tema NOMBRE` | cuadro de temas con vista previa (Jeremías 9:23) / poner un tema directo: Noche, Bosque, Océano, Vino, Sepia, Carbón (también `:colo`) |
| `:q` | salir |

### Gestor de paquetes (`gp`)

Lista los módulos de los catálogos, quitando los bloqueados y los repetidos. Arranca en el idioma de la interfaz; el idioma es un filtro aparte del texto.

`j`/`k` mover · `/` filtrar (una palabra que es un código de idioma, como `es` o `grc`, filtra por idioma; las demás buscan en el nombre y la descripción) · `l` idioma (un código; vacío, todos) · `I` solo instalados, de cualquier tipo e idioma (otra vez: como estaba) · `s` solo con Strong · `t` tipo (Biblias / diccionarios / todo) · `Enter` instalar (en segundo plano) · `x` quitar · `u` actualizar catálogos · `q` cerrar.

## Temas

Por ahora solo temas oscuros, en `src/tui/theme.rs`:

- `terminal` (por defecto): los colores y el fondo de la terminal.
- Nightfox: `nightfox`, `duskfox`, `nordfox`, `terafox`, `carbonfox`.
- Catppuccin: `catppuccin-mocha`, `catppuccin-macchiato`, `catppuccin-frappe`.
- Tokyo Night: `tokyonight-night`, `tokyonight-storm`, `tokyonight-moon`.

`:colo tokyonight` o `:colo catppuccin` eligen el primero de la familia. Con un tema, toda la pantalla usa su fondo; hace falta una terminal con color verdadero (24 bits).

## Idioma de la interfaz

Textos en `locales/es.ftl` y `locales/en.ftl` (`clave = texto`, con `{marcadores}`), incrustados en el binario. Por defecto la interfaz está en español. Se cambia con `--ui-lang en` o `TSWORD_LANG=en`. Más adelante también se podrá cambiar desde la configuración.

## Pendientes / ideas

- Diccionario Strong **en español** libre: SWORD no tiene uno (hoy se puede importar el de MyBible). Opciones: buscar uno de dominio público, o generar uno desde los léxicos libres de STEPBible (CC BY) con glosas traducidas.
- MyBible: comentarios, referencias cruzadas y subtítulos.
- Búsqueda de texto completo (índice local).
- Archivo de configuración (`~/.config/tsword/config.toml`).
- Exportar pasajes (texto / Markdown).
