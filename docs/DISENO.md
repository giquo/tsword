# The Console Word: diseño

Biblia para la terminal escrita en Rust. Comando: `console-word`.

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
~/.local/share/console-word/
  mods.d/<módulo>.conf
  modules/texts/ztext/<módulo>/{ot,nt}.{bzs,bzv,bzz}
  modules/lexdict/...
~/.cache/console-word/catalogs/<repo>.tar.gz
```

`CONSOLE_WORD_HOME=<dir>` cambia ambas rutas (útil para pruebas).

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
console-word update                     # descarga catálogos
console-word search [texto] [-l es] [-s] [-t bible|dictionary|commentary|book|all]
console-word info SpaRV1909
console-word install SpaRV1909 StrongsHebrew StrongsGreek
console-word list | remove <módulo>
console-word read SpaRV1909 "Juan 3:16-18" [-s]
console-word strong H7225 | G26
```

Las referencias aceptan nombres en español e inglés, abreviaturas, sin importar tildes ni mayúsculas: `Jn 3.16`, `1 Juan 1:9`, `Sal 23`, `Gn 1:31-2:3`, `John.3.16`. Si la abreviatura es ambigua (`Jo`), se listan las opciones.

## TUI (etapa 2)

Basada en `ratatui` + `crossterm` (igual que tuinamp).

```
┌ SpaRV1909 · Juan 3 ──────────────────────────────┬ Strong G26 ─────────────┐
│ 14 Y como Moisés levantó la serpiente en el      │ ἀγάπη  agape            │
│    desierto, así es necesario que el Hijo del    │                         │
│    hombre sea levantado;                         │ from 25; love, i.e.     │
│ 15 Para que todo aquel que en él creyere, no se  │ affection or            │
│    pierda, sino que tenga vida eterna.           │ benevolence...          │
│▌16 Porque de tal manera amó Dios al mundo, que   │                         │
│    ha dado á su Hijo unigénito...                │ KJV: charity, love      │
│ 17 Porque no envió Dios á su Hijo al mundo...    │                         │
├──────────────────────────────────────────────────┴─────────────────────────┤
│ NORMAL  Juan 3:16                                    [S]trong  RV1909  es │
└────────────────────────────────────────────────────────────────────────────┘
```

### Keymap (vim motions)

| Tecla | Acción |
|---|---|
| `j` / `k` | versículo siguiente / anterior (`5j` acepta contador) |
| `w` / `b` / `e` | palabra siguiente / anterior / fin de palabra (cursor de palabra, para Strong) |
| `}` / `{` | capítulo siguiente / anterior |
| `]]` / `[[` | libro siguiente / anterior |
| `gg` / `G` | inicio / fin del capítulo; `12G` = versículo 12 |
| `Ctrl-d` / `Ctrl-u`, `Ctrl-f` / `Ctrl-b` | media página / página |
| `zz` / `zt` / `zb` | centrar / arriba / abajo |
| `:` | línea de comandos: `:Jn 3:16`, `:v RV1909`, `:set strongs`, `:q` |
| `/` `?` | buscar en el texto (`n` / `N` para siguiente / anterior) |
| `K` | abrir la entrada Strong de la palabra bajo el cursor (como `K` en vim) |
| `Ctrl-w` + `h/j/k/l`, `Ctrl-w v` | moverse entre paneles, dividir para versiones en paralelo |
| `m{a-z}` / `'{a-z}` | marcadores |
| `Ctrl-o` / `Ctrl-i` | historial de navegación (atrás / adelante) |
| `s` | mostrar / ocultar números Strong |
| `gp` | gestor de paquetes (buscar / instalar dentro de la TUI) |
| `q` / `:q` | cerrar panel / salir |

## Idioma de la interfaz

Textos en `locales/es.ftl` y `locales/en.ftl` (`clave = texto`, con `{marcadores}`), incrustados en el binario. Por defecto la interfaz está en español. Se cambia con `--ui-lang en` o `CONSOLE_WORD_LANG=en`. Más adelante también se podrá cambiar desde la configuración.

## Pendientes / ideas

- Diccionario Strong **en español**: SWORD no tiene uno libre. Opciones: buscar uno de dominio público, o generar uno desde los léxicos libres de STEPBible (CC BY) con glosas traducidas.
- Búsqueda de texto completo (índice local).
- Archivo de configuración (`~/.config/console-word/config.toml`).
- Exportar pasajes (texto / Markdown).
