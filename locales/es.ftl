# Interfaz en español (idioma por defecto). `{nombre}` es un marcador.
cli.about = Una Biblia para la terminal, con traducciones libres y números Strong.
cli.ui_lang = Idioma de la interfaz (es, en)
cli.update = Descarga los catálogos de los repositorios
cli.repos = Lista los repositorios de módulos
cli.search = Busca Biblias y otros módulos en los catálogos
cli.search.text = Palabras a buscar en el nombre o la descripción
cli.search.lang = Solo módulos en este idioma (código: es, en, grc, he...)
cli.search.strongs = Solo módulos con números Strong
cli.search.type = Tipo de módulo
cli.search.repo = Solo de este repositorio
cli.search.locked = Incluye módulos bloqueados (de pago, cifrados)
cli.info = Muestra los detalles de un módulo
cli.install = Descarga e instala módulos
cli.list = Lista los módulos instalados
cli.remove = Desinstala módulos
cli.read = Muestra un pasaje de una Biblia instalada
cli.read.module = Módulo (por ejemplo SpaRV)
cli.read.reference = Referencia: "Juan 3:16", "Sal 23", "Gn 1:1-5", "Ro 8:28-9:5"
cli.read.strongs = Muestra los números Strong
cli.read.raw = Muestra el texto con su marcado original (para depurar)
cli.strong = Busca un número Strong en los diccionarios instalados
cli.strong.number = Número Strong: H7225 (hebreo), G25 (griego)
cli.strong.dict = Diccionario a usar (si no, todos los del idioma)
tui.soon = La interfaz TUI todavía no está lista; por ahora están estos comandos.

update.first = No hay catálogos descargados; descargándolos…
update.modules = {n} módulos
update.failed = no se pudo descargar ningún catálogo

col.module = MÓDULO
col.lang = IDIOMA
col.strong = STRONG
col.size = TAMAÑO
col.license = LICENCIA
col.description = DESCRIPCIÓN
search.none = No se encontró ningún módulo.
search.count = {n} módulos (* = instalado). Detalles: console-word info <MÓDULO>
search.locked = bloqueado
strong.dict_h = dicc. H
strong.dict_g = dicc. G
strong.dict_hebrew = es un diccionario Strong hebreo
strong.dict_greek = es un diccionario Strong griego

kind.bible = Biblia
kind.commentary = Comentario
kind.dictionary = Diccionario
kind.book = Libro
kind.other = Otro

info.installed = (instalado)
info.description = Descripción
info.repo = Repositorio
info.kind = Tipo
info.lang = Idioma
info.version = Versión
info.license = Licencia
info.size = Tamaño
info.versification = Versificación
info.strongs = Números Strong
info.morph = Morfología
info.locked = Bloqueado
yes = sí
no = no

install.start = Instalando {module} desde {repo}…
install.done = {module} instalado ({size})
install.some_failed = algunos módulos no se instalaron
list.empty = No hay módulos instalados. Busca uno con: console-word search
remove.done = {module} desinstalado

read.empty = Este módulo no trae texto para ese pasaje.
ref.unknown_book = no reconozco el libro en "{ref}"
ref.ambiguous = el libro es ambiguo, puede ser: {books}
ref.syntax = no entiendo la referencia "{ref}"
ref.range = "{ref}" está fuera de rango

strong.bad_number = "{number}" no es un número Strong (ejemplos: H7225, G25)
strong.no_dict = no hay un diccionario Strong instalado; prueba: console-word install {module}
strong.not_found = {number} no está en los diccionarios instalados

error.not_found = no encontrado en el servidor
error.locked = módulo cifrado; requiere una clave de desbloqueo
error.no_repo = no existe el repositorio "{repo}" (mira: console-word repos)
error.no_module = no existe el módulo "{module}" en los catálogos (prueba: console-word update)
error.not_installed = el módulo "{module}" no está instalado
error.not_bible = "{module}" no es una Biblia ni un comentario
error.unsupported = todavía no soportado: {what}
