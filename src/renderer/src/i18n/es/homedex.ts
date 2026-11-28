import type { Translation } from '../en'

const messages: Translation<'homedex'> = {
  'hero.title': 'HOME Dex',
  'hero.titleShiny': 'HOME Dex variocolor',
  'hero.ring': 'HOME Dex completada',
  'hero.ringShiny': 'HOME Dex variocolor completada',
  'hero.count': { one: '{inHome} de {count} en HOME', other: '{inHome} de {count} en HOME' },
  'hero.countShiny': { one: '{inHome} de {count} variocolor en HOME', other: '{inHome} de {count} variocolores en HOME' },
  'hero.countGame': { one: '{inHome} de {count} de {game} en HOME', other: '{inHome} de {count} de {game} en HOME' },
  'hero.countShinyGame': { one: '{inHome} de {count} variocolor de {game} en HOME', other: '{inHome} de {count} variocolores de {game} en HOME' },
  'hero.unit': 'en HOME',
  'hero.unitShiny': 'variocolores en HOME',
  'hero.unitGame': 'de {game} en HOME',
  'hero.unitShinyGame': 'variocolores de {game} en HOME',
  'hero.pending': { one: '<b>{count}</b> sin enviar', other: '<b>{count}</b> sin enviar' },
  'hero.missing': { one: '<b>{count}</b> sin capturar', other: '<b>{count}</b> sin capturar' },
  'hero.missingGame': { one: '<b>{count}</b> sin capturar en {game}', other: '<b>{count}</b> sin capturar en {game}' },
  'hero.missingShiny': { one: '<b>{count}</b> sin variocolor', other: '<b>{count}</b> sin variocolor' },
  'hero.missingShinyGame': { one: '<b>{count}</b> sin variocolor en {game}', other: '<b>{count}</b> sin variocolor en {game}' },
  'hero.mode': 'Modo de la HOME Dex',
  'hero.mode.normal': 'HOME Dex',

  'filters.label': 'Mostrar',
  'filters.noShiny': 'Sin variocolor',
  'hint': 'Haz clic en un Pokémon capturado para marcarlo como en Pokémon HOME, y otra vez para quitar la marca.',

  'saveFailed': 'No se ha podido guardar',
  'box.marked': '{box} marcada como en HOME',
  'box.marked.body': { one: '{count} Pokémon marcado. Deshacer vuelve a quitar la marca.', other: '{count} Pokémon marcados. Deshacer vuelve a quitar la marca.' },
  'box.undo': 'Deshacer',
  'box.unmarked': '{box} desmarcada',
  'box.unmarked.body': { one: '{count} Pokémon ya no está marcado como en HOME.', other: '{count} Pokémon ya no están marcados como en HOME.' },

  'empty.noSlots.title': 'No hay Pokémon que mostrar',
  'empty.noSlots.description': 'Los datos de la Pokédex no contienen ningún Pokémon, así que aún no hay huecos que llenar.',
  'empty.game.title': 'Nada que coleccionar en {game}',
  'empty.game.description': 'Ningún Pokémon de tu Living Dex se puede conseguir en este juego sin un evento.',
  'empty.gameNothing.title': 'Aún no hay capturas en {game}',
  'empty.gameNothing.description': 'Aquí solo cuentan los Pokémon conseguidos en {game}. Registra una captura de ese juego y aparecerá, lista para marcarla como enviada.',
  'empty.noShiny.title': 'Aún no hay Pokémon variocolor',
  'empty.noShiny.description': 'La HOME Dex variocolor solo cuenta Pokémon variocolor. Registra una captura como variocolor y aparecerá aquí, lista para marcarla como enviada.',
  'empty.noShiny.action': 'Mostrar la HOME Dex normal',
  'empty.nothing.title': 'Aún no hay nada que enviar',
  'empty.nothing.description': 'La HOME Dex muestra cuáles de tus Pokémon has enviado a Pokémon HOME. Registra antes una captura; aparecerá aquí y con un clic la marcarás como enviada.',
  'empty.nothing.action': 'Abrir la Pokédex',
  'empty.filter.home.title': 'Aún no hay nada en HOME',
  'empty.filter.home.description': 'Marca un Pokémon capturado como enviado y aparecerá aquí.',
  'empty.filter.pending.title': 'Todo lo que has capturado está en HOME',
  'empty.filter.pending.description': 'No queda nada por enviar.',
  'empty.filter.missing.title': 'No falta nada',
  'empty.filter.missing.description': 'Todos los huecos están ocupados.',
  'empty.filter.action': 'Mostrar todos los huecos',

  'slot.marked': '{name} marcado como en HOME',
  'slot.unmarked': '{name} ya no está marcado como en HOME'
}

export default messages
