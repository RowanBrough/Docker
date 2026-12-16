// How players join each game. Used by the Help page and the "How to join"
// card on a server's page. Keyed by template id.
//
// In the steps, {address} becomes "host:port", {host} the host alone and
// {port} the port alone, when a real server is known.

export interface JoinGuide {
  /** Steps in the game, in order. */
  steps: string[]
  /** Extra notes: passwords, first start, things that trip people up. */
  notes?: string[]
  /** true when the game uses a code instead of an address. */
  usesCode?: boolean
  /** What the game calls its code, e.g. "Invite code". Default "Game ID". */
  codeLabel?: string
}

export const JOIN_GUIDES: Record<string, JoinGuide> = {
  'minecraft-java': {
    steps: [
      'Open Minecraft Java Edition and pick the same version as the server (the launcher\'s Installations tab).',
      'Click Multiplayer, then Add Server.',
      'Type {address} into Server Address and click Done.',
      'Double-click the server in the list to join.',
    ],
    notes: [
      'Modded servers (Forge, Fabric, NeoForge) need the same loader and mods on your side.',
      'Bedrock Edition (consoles, phones, Windows store version) can\'t join a Java server.',
    ],
  },
  '7-days-to-die': {
    steps: [
      'Open 7 Days to Die and click Join a Game.',
      'Click Connect to IP.',
      'Type {host} as the IP and {port} as the port, then click Connect.',
    ],
    notes: [
      'Your game version must match the server (same alpha or version and build).',
      'The first start downloads the whole server, so it can take 10 minutes or more before it accepts players.',
    ],
  },
  valheim: {
    steps: [
      'Open Valheim, pick your character and click Start.',
      'Click Join Game, then Add Server.',
      'Type {address} and click Connect.',
      'Enter the server password when asked.',
    ],
    notes: ['The password is set by whoever created the server. Ask them for it.'],
  },
  enshrouded: {
    steps: [
      'Enshrouded has no box for an address in the game, so add it through Steam.',
      'In Steam, open View, then Game Servers, and go to the Favorites tab.',
      'Click the + (Add a Server) button, type {address} and click OK.',
      'Pick the server and click Connect, which starts Enshrouded and joins.',
    ],
    notes: [
      'You can also find it in Enshrouded\'s own server list by searching for its name.',
      'If Steam doesn\'t find it, try the port plus one.',
    ],
  },
  palworld: {
    steps: [
      'Open Palworld and click Join Multiplayer Game.',
      'At the bottom of the server list, type {address} into the address box.',
      'Click Connect, and enter the password if the server has one.',
    ],
  },
  'v-rising': {
    steps: [
      'Open V Rising, click Play, then Online Play.',
      'Click Show All Servers, then Direct Connect.',
      'Type {address} and click Connect.',
    ],
    notes: ['The first start can take about 10 minutes while the server installs.'],
  },
  satisfactory: {
    steps: [
      'Open Satisfactory and click Server Manager.',
      'Click Add Server, type {host} as the address and {port} as the port, and click Confirm.',
      'The first person to connect claims the server and sets its admin password. After that, pick the server and click Join Game.',
    ],
    notes: ['Ask the server creator before claiming a new server, because whoever claims it becomes its admin.'],
  },
  factorio: {
    steps: [
      'Open Factorio and click Multiplayer.',
      'Click Connect to address.',
      'Type {address} and click Connect.',
    ],
    notes: ['Mods download automatically when you join, if the server uses any.'],
  },
  'project-zomboid': {
    steps: [
      'Open Project Zomboid and click Join.',
      'Fill in the server details: IP {host} and port {port}.',
      'Pick a username and password for your character on this server. It is saved the first time you join.',
      'Enter the server password if it has one, then click Join Server.',
    ],
    notes: ['Workshop mods download automatically when you join.'],
  },
  'terraria-tmodloader': {
    steps: [
      'Open tModLoader (it is free on Steam if you own Terraria).',
      'Click Multiplayer, then Join via IP.',
      'Pick a character, type {host} as the address, then {port} as the port.',
    ],
    notes: ['You need tModLoader, not plain Terraria. Mods download automatically when you join.'],
  },
  romestead: {
    steps: [
      'Open Romestead and create or pick your character.',
      'Click Advanced/LAN.',
      'Type {host} as the address and {port} as the port, then click Connect.',
    ],
  },
  'core-keeper': {
    usesCode: true,
    steps: [
      'Copy the Game ID from the server\'s page. It appears there once the server has started.',
      'Open Core Keeper, click Join Game, and paste the Game ID.',
      'Click Join.',
    ],
    notes: ['No address or port is needed. The Game ID changes if the server is rebuilt.'],
  },
  'garrys-mod': {
    steps: [
      'Open Garry\'s Mod and press the ~ key to open the console (turn it on under Options, Keyboard, Advanced if it doesn\'t open).',
      'Type connect {address} and press Enter.',
    ],
    notes: [
      'You can also add {address} to Steam\'s Game Servers favourites and connect from there.',
      'Workshop content from the server\'s collection downloads when you join, which can take a while the first time.',
    ],
  },
  rust: {
    steps: [
      'Open Rust and press F1 to open the console.',
      'Type client.connect {address} and press Enter.',
    ],
    notes: [
      'The first start downloads the server and builds the map, which can take 15 minutes or more.',
      'The server shows in Rust\'s Community list once it has been up for a while.',
    ],
  },
  'counter-strike-2': {
    steps: [
      'Open Counter-Strike 2. In Settings, Game, set Enable Developer Console to Yes.',
      'Press the ~ key to open the console.',
      'Type connect {address} and press Enter. If the server has a password, type password yourpassword first.',
    ],
    notes: ['The server needs a Steam game server token before it shows up in the server browser.'],
  },
  'ark-survival-evolved': {
    steps: [
      'ARK can\'t join by address in the game, so add the server through Steam.',
      'In Steam, open View, then Game Servers, and go to the Favorites tab.',
      'Click the + (Add a Server) button, type {address} and click OK.',
      'Pick the server and click Connect, which starts ARK and joins.',
    ],
    notes: [
      'You can also open Join ARK in the game, set the filter to Unofficial, and search for the server\'s name.',
      'The first start downloads about 20 GB, so give it a while before it shows up.',
    ],
  },
  'ark-survival-ascended': {
    steps: [
      'Open ARK: Survival Ascended and click Join Game.',
      'Set the filter to Unofficial and tick Show Player Servers.',
      'Search for the server\'s name and click Join.',
    ],
    notes: [
      'Steam favourites don\'t work for ASA, so the name search is the way in.',
      'The first start downloads about 20 GB, so give it a while before it shows up.',
    ],
  },
  'conan-exiles': {
    steps: [
      'Open Conan Exiles and click Play Online.',
      'Click Direct Connect at the bottom.',
      'Type {address} and click Connect.',
    ],
    notes: [
      'Mods on the server must also be installed on your side, in the same order.',
      'The first start installs the game under Wine, which takes a while.',
    ],
  },
  'the-forest': {
    steps: [
      'In Steam, open View, then Game Servers, and go to the Favorites tab.',
      'Click the + (Add a Server) button, type {address} and click OK.',
      'Open The Forest, click Multiplayer, Join, and pick Dedicated Servers.',
      'Find the server in the list (the Favorites filter helps) and join.',
    ],
    notes: ['The server needs a Steam game server token before it will start.'],
  },
  'sons-of-the-forest': {
    steps: [
      'Open Sons of the Forest and click Multiplayer, then Join.',
      'Pick Dedicated and search for the server\'s name.',
      'Click Join and enter the password if it has one.',
    ],
    notes: [
      'You can also add {address} to Steam\'s Game Servers favourites to find it more easily.',
    ],
  },
  'the-isle': {
    steps: [
      'Open The Isle and make sure you are on the Evrima branch (in Steam, Properties, Betas).',
      'Click Play, then open the server browser.',
      'Search for the server\'s name and click Join.',
    ],
    notes: [
      'Admins are set by Steam ID in the server\'s Game.ini.',
      'The first start downloads the server, so it can take a few minutes before it shows up.',
    ],
  },
  windrose: {
    usesCode: true,
    codeLabel: 'Invite code',
    steps: [
      'Copy the invite code from the server\'s page. It appears there once the server has started.',
      'Open Windrose and click Play, then Connect to Server.',
      'Paste the invite code and join. Enter the password if the server has one.',
    ],
    notes: [
      'No address or port is needed, and nothing needs to be forwarded on the router.',
      'The first start downloads the server, so it can take a while before the code appears.',
    ],
  },
}

/** A general guide for games without their own entry. */
export const GENERIC_GUIDE: JoinGuide = {
  steps: [
    'Open the game and look for Multiplayer, Join, Direct Connect or Connect to IP.',
    'Type {address}. If the game asks for the IP and port separately, use {host} and {port}.',
    'Connect, and enter the server password if it has one.',
  ],
}

export function guideFor(templateId: string): JoinGuide {
  return JOIN_GUIDES[templateId] ?? GENERIC_GUIDE
}

/** Fills {address}, {host} and {port} in a step. */
export function fillStep(step: string, address: string | null): string {
  if (!address) {
    return step
      .replace(/\{address\}/g, 'the server address')
      .replace(/\{host\}/g, 'the address')
      .replace(/\{port\}/g, 'the port number')
  }
  const i = address.lastIndexOf(':')
  const host = i > 0 ? address.slice(0, i) : address
  const port = i > 0 ? address.slice(i + 1) : ''
  return step.replace(/\{address\}/g, address).replace(/\{host\}/g, host).replace(/\{port\}/g, port)
}
