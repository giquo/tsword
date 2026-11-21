# English UI. `{name}` is a placeholder.
cli.about = A Bible for the terminal, with free translations and Strong's numbers.
cli.ui_lang = Interface language (es, en)
cli.update = Download the repositories' catalogs
cli.repos = List the module repositories
cli.search = Search the catalogs for Bibles and other modules
cli.search.text = Words to look for in the name or description
cli.search.lang = Only modules in this language (code: es, en, grc, he...)
cli.search.strongs = Only modules with Strong's numbers
cli.search.type = Module type
cli.search.repo = Only from this repository
cli.search.locked = Include locked modules (paid, encrypted)
cli.info = Show a module's details
cli.install = Download and install modules
cli.list = List installed modules
cli.remove = Uninstall modules
cli.read = Show a passage from an installed Bible
cli.read.module = Module (for example KJV)
cli.read.reference = Reference: "John 3:16", "Ps 23", "Gen 1:1-5", "Rom 8:28-9:5"
cli.read.strongs = Show Strong's numbers
cli.read.raw = Show the text with its original markup (for debugging)
cli.strong = Look up a Strong's number in the installed dictionaries
cli.strong.number = Strong's number: H7225 (Hebrew), G25 (Greek)
cli.strong.dict = Dictionary to use (otherwise all for that language)
tui.soon = The TUI is not ready yet; for now there are these commands.

update.first = No catalogs downloaded yet; downloading…
update.modules = {n} modules
update.failed = could not download any catalog

col.module = MODULE
col.lang = LANG
col.strong = STRONG
col.size = SIZE
col.license = LICENSE
col.description = DESCRIPTION
search.none = No modules found.
search.count = {n} modules (* = installed). Details: console-word info <MODULE>
search.locked = locked
strong.dict_h = dict. H
strong.dict_g = dict. G
strong.dict_hebrew = is a Hebrew Strong's dictionary
strong.dict_greek = is a Greek Strong's dictionary

kind.bible = Bible
kind.commentary = Commentary
kind.dictionary = Dictionary
kind.book = Book
kind.other = Other

info.installed = (installed)
info.description = Description
info.repo = Repository
info.kind = Type
info.lang = Language
info.version = Version
info.license = License
info.size = Size
info.versification = Versification
info.strongs = Strong's numbers
info.morph = Morphology
info.locked = Locked
yes = yes
no = no

install.start = Installing {module} from {repo}…
install.done = {module} installed ({size})
install.some_failed = some modules were not installed
list.empty = No modules installed. Find one with: console-word search
remove.done = {module} uninstalled

read.empty = This module has no text for that passage.
ref.unknown_book = unknown book in "{ref}"
ref.ambiguous = ambiguous book, it could be: {books}
ref.syntax = cannot understand the reference "{ref}"
ref.range = "{ref}" is out of range

strong.bad_number = "{number}" is not a Strong's number (examples: H7225, G25)
strong.no_dict = no Strong's dictionary installed; try: console-word install {module}
strong.not_found = {number} is not in the installed dictionaries

error.not_found = not found on the server
error.locked = encrypted module; needs an unlock key
error.no_repo = no repository named "{repo}" (see: console-word repos)
error.no_module = no module "{module}" in the catalogs (try: console-word update)
error.not_installed = module "{module}" is not installed
error.not_bible = "{module}" is not a Bible or commentary
error.unsupported = not supported yet: {what}
