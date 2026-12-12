import type { Messages } from '../types'

/** English text of the "shell" namespace. Full key: "shell.<key>". See ../README.md. */
const messages = {
  // Page titles (title bar) and the navigation rail, which share their names.
  'route.home': 'Home',
  'route.dex': 'Pokédex',
  'route.species': 'Pokémon',
  'route.living': 'Living Dex',
  'route.homedex': 'HOME Dex',
  'route.journal': 'Journal',
  'route.achievements': 'Achievements',
  'route.settings': 'Settings',
  'route.kit': 'Component kit',
  'route.notFound': 'Not found',

  'nav.label': 'Main',
  'nav.tagline': 'Living Dex',
  'nav.progress.eyebrow': 'Living Dex',
  'nav.progress.count': '{caught} of {total} caught',
  'nav.progress.tooltip': 'Living Dex: {count} ({percent})',
  'nav.progress.label': 'Living Dex progress: {count}',
  'nav.progress.ring': 'Living Dex completion',

  'topbar.fixture': 'Fixture data',
  'topbar.fixtureHint': 'The real datasets were not found, so a small development fixture is loaded. Run npm run data.',
  'topbar.notSaved': 'Not saved',
  'topbar.search': 'Search Pokémon…',
  'topbar.shiny.on': 'Shiny view is on',
  'topbar.shiny.off': 'Shiny view is off',
  'topbar.shiny.showing': 'Showing shiny sprites',
  'topbar.shiny.show': 'Show shiny sprites',

  // The window buttons, drawn in the top bar (the window has no native title bar).
  'window.label': 'Window',
  'window.minimize': 'Minimize',
  'window.maximize': 'Maximize',
  'window.restore': 'Restore',
  'window.close': 'Close',

  // The jog wheel in the rail; on a Pokémon's page it steps through the Pokédex.
  'jog.label': 'Previous or next Pokémon',

  // The assistant's speech bubble in the top bar: one short line about where you stand.
  // <b> marks the words it highlights. {name} is the trainer name.
  'assistant.greeting.morning': 'Good morning, {name}!',
  'assistant.greeting.afternoon': 'Good afternoon, {name}!',
  'assistant.greeting.evening': 'Good evening, {name}!',
  // {greeting} is one of the three greetings above.
  'assistant.home.start': '{greeting} Log your first catch and I will keep count.',
  // {region} is a region name ("Kanto"); {count} how many Pokémon it still needs.
  'assistant.home.closest': { one: '{greeting} <b>{region}</b> is {count} Pokémon away from complete.', other: '{greeting} <b>{region}</b> is {count} Pokémon away from complete.' },
  'assistant.home.left': { one: '{greeting} <b>{count}</b> slot left to fill.', other: '{greeting} <b>{count}</b> slots left to fill.' },
  'assistant.home.complete': '{greeting} Every slot is filled. Your Living Dex is complete!',
  'assistant.dex': 'Find any Pokémon by name or number with <b>Ctrl K</b>, from any page.',
  // {name} is a Pokémon.
  'assistant.species.caught': '<b>{name}</b> is in your Living Dex.',
  'assistant.species.missing': '<b>{name}</b> is not caught yet. Where to find it is on this page.',
  'assistant.living': { one: '<b>{count}</b> slot is still empty.', other: '<b>{count}</b> slots are still empty.' },
  'assistant.living.complete': 'Every box is full. Nicely done.',
  'assistant.homedex': { one: '<b>{count}</b> Pokémon is caught but not in HOME yet.', other: '<b>{count}</b> Pokémon are caught but not in HOME yet.' },
  'assistant.homedex.done': 'Everything you caught is in HOME.',
  'assistant.homedex.empty': 'Log a catch, and this page tracks whether it is in Pokémon HOME.',
  'assistant.journal': { one: '{count} entry so far. The newest is at the top.', other: '{count} entries so far. The newest are at the top.' },
  'assistant.achievements': '<b>{unlocked}</b> of {total} achievements unlocked.',
  'assistant.settings': 'Shell colour, screen and language are under Appearance.',
  // Just after logging a catch. {name} is the Pokémon; {count} the slots still empty.
  'assistant.catch.new': { one: '<b>{name}</b> fills a new slot. {count} to go.', other: '<b>{name}</b> fills a new slot. {count} to go.' },
  'assistant.catch.shiny': 'A shiny <b>{name}</b>! Logged.',
  'assistant.catch.again': '<b>{name}</b> logged. That slot was already filled.',
  'assistant.catch.complete': '<b>{name}</b> was the last one. Your Living Dex is complete!',

  'skipToContent': 'Skip to content',
  'pageError': 'This page ran into a problem',
  'appError': 'Pelagix ran into a problem',
  'notFound.title': 'Uncharted waters',
  'notFound.description': 'There is no page at this address.',
  'notFound.back': 'Back to Home',

  'boot.step.save': 'Loading your save',
  'boot.step.dex': 'Surfacing Pokédex data',
  'boot.retry': 'Try again',
  'boot.reload': 'Reload app',
  'boot.dataMissing.title': 'The Pokédex datasets are missing',
  'boot.dataMissing.hint': 'Run <code>npm run data</code> to build the datasets, then try again.',
  'boot.dataMissing.detail': 'The dataset could not be loaded.',
  'boot.saveFailed.title': 'Your save could not be loaded',
  'boot.saveFailed.hint': 'Nothing has been overwritten. Make sure the save file is readable, then try again.',

  'loadReport.newer': 'This save comes from a newer Pelagix',
  'loadReport.repaired': 'Your save was repaired while loading',

  // The pop-up that asks for the language once. Shown in the language that is highlighted.
  'language.title': 'Choose your language',
  'language.description': 'Pelagix and the names of Pokémon, games and places will be shown in this language. You can change it later in Settings.',
  'language.list': 'Language',
  'language.confirm': 'Continue'
} satisfies Messages

export default messages
