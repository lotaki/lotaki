# The settings page

Status, 30 December 2026: steps 1 to 3 are built, which is every section below, and a theme that an edition decides for everybody. What's left is step 4, a real server.

The engine doesn't exist yet, so everything about a tenant and the server runs on example data, and nothing you change there reaches a server. The names and defaults come from [scale.md](../docs/scale.md), [permissions.md](../docs/permissions.md) and [agents.md](../docs/agents.md). Where those pages don't say something, it's listed at the end and not filled in here.

## What you see

On the left there's a list of sections with a search field above it, and on the right the one you picked. The list is in groups, because the first thing you want to know about a setting is who else it changes.

| Group | Who it changes things for | Who sees the group |
|---|---|---|
| You | You, in this browser | Everybody |
| Acme (the tenant's own name) | Everybody in that tenant | Everybody. Without the right to change it, it's locked |
| This server | Every tenant | Whoever has the right for the server. For everybody else it isn't in the list, the search or Cmd K, and its address says which right it takes |

Each section has its own address, such as `/settings/#Acme/access-log`, so you can send somebody a link to it. On a phone the list is the page, and a section opens over it with a way back.

### The sections

| Group | Section | What's in it |
|---|---|---|
| You | Appearance | Theme (your device's, light, dark), movement, whether the menu is folded |
| You | Pages | The pages of this Studio, each one on or off. In the code they're plugins |
| You | This browser | What Studio keeps here: pinned tables, open tabs, widths, whether a query saves itself. One button forgets all of it |
| Tenant | General | Its name, which you can only look at so far, and its time zone. Daily limits count in that zone |
| Tenant | Access log | `edits`, `reads` and `refused` on or off, `soon` or `wait`, how long it's kept (a year), and how much of its room is used |
| Tenant | Agents and money | The budget above every run's own, the smaller one for agents your customers made, and a switch that pauses all of them |
| Tenant | Limits | Storage, writes and live queries, each with how much is used now |
| Server | Tenants' minimums | What a tenant may raise and not lower: which parts of the log are on, how sure, how long, how much room |
| Server | Model providers | Which ones there are, whether a key is set, and the price list. You can replace a key and never read it |
| Server | Performance | Profile, memory, the limits on one query, jobs, `durability`. Each one has its line for `lotaki.toml`, which you can copy |
| Server | About | Version, edition, the plugins it's made of, what Studio is connected to |

### One setting

Every setting is drawn the same way: its name, a sentence on what it does, the control, and one line under it that says where the value comes from. That's what `lotaki config explain` prints, so both give the same answer.

| Comes from | What the line says | Can you change it? |
|---|---|---|
| Lotaki's default | "This is the default" | Yes |
| Somebody | "Mika changed this on 12 December. The default is UTC." With a button that puts it back | Yes |
| The server's minimum or maximum | "At least 90 days on this server" | Within it. If that leaves one choice, it's locked |
| The config file or the environment | "Set in lotaki.toml. The default is 2." With the line to edit | No. Change it in the file |
| The edition | "Example Studio decided this for everybody" | No |
| Your rights | The name of the right you'd need, once over the section if it's all of them | No |

A change is saved at once, and the message that tells you so has an Undo. There's no Save button at the bottom of the page to forget. A number is saved when you leave the field or press Enter, and a wrong one stays there with the reason beside it.

The server's own values are only shown so far. One you haven't set has a line you can add to the file, and one that's in the file has the line you'd edit.

A provider's key is the exception, since secrets are sealed on the server and don't belong in that file. You can give a provider another one, and the server only ever answers whether there is one and since when. The example server checks that you typed something and throws it away.

Four changes can't be undone that easily, and they ask first and say what you'd lose:

- a shorter time for the access log, which only counts for new entries
- turning a part of the access log off, which is itself logged
- `durability`, since a faster value can lose the last writes in a power cut. It's only shown for now, so it doesn't ask yet
- pausing every agent, which takes effect before their next step

### Finding one

The search goes through names, sentences and the engine's own names, so `access.keep` finds "How long it's kept". It looks in all groups. Every setting is in the list on Cmd K as well, and "Changed from the default" shows only those.

## What doesn't belong here

- **Things with a page of their own.** Keys, backups, jobs and branches keep their pages, also for how they're set up. People, roles and sessions come as pages with the login plugin.
- **What's in your schema.** Search, history and rules for each table are in your code. Schema shows them, and Settings doesn't pretend you can change them.
- **One agent's limits.** They're in the builder. Only the budget above all of them is here.

## How it's built

A setting is data in a plugin's manifest, as a page or a command is:

```ts
adds: {
  'settings/section': [
    { id: 'access-log', title: 'Access log', about: '...', group: 'tenant' },
  ],
  'settings/setting': [
    {
      id: 'access.keep',
      in: 'access-log',
      title: "How long it's kept",
      about: 'A shorter time only counts for new entries.',
      kind: { type: 'time', least: '1 day', most: '10 years' },
      asks: (from, to) => isShorter(to, from) && { why: 'New entries go after ...', yes: 'Keep them shorter' },
      right: 'access',
    },
  ],
}
```

That gives you the search, the entry on Cmd K, the line about where it comes from, the undo and the locked state without writing any of them. There are six kinds: `switch`, `choice`, `number`, `time`, `size` and `words`. How each one is read, written out and compared is in `plugins/settings/share/kinds.ts`, which the example server uses for its own checks too. A section that's more than a list, such as Plugins or Model providers, brings a `load` with a screen of its own, as today.

The values come through one service. The server's come in one answer of their own, because it takes another right:

```ts
interface SettingsService {
  list(): Promise<Record<string, Value>>;
  set(id: string, to: string | null): Promise<void>; // null puts the default back
  server(): Promise<{ values: Record<string, Value>; providers: Provider[]; version: string }>;
  setKey(provider: string, key: string): Promise<void>;
}
type Value = {
  is: string;
  default: string;
  by?: string; // who changed it, and when. Without this it's the default
  when?: string;
  least?: string; // what the server allows in every tenant
  most?: string;
  locked?: string; // why nobody can change it in here
  used?: string;
  line?: string; // the line for lotaki.toml, for one that's set there
};
```

The server decides what's allowed. Studio hides or locks a control to save you the trip, and `set` is refused anyway if you call it yourself. Settings under "You" never leave the browser. Each one gives the name it's kept under, and the menu's own buttons for the theme, movement and folding use the same names, so they always agree. It also works when a browser blocks storage, until you reload.

If a server doesn't know a setting that a plugin adds, its line says so. The example edition has one like that, and one of yours.

### Company editions

Settings are items like all others, so most of it needs nothing new:

| An edition wants to | How |
|---|---|
| Add a section, such as single sign-on | A plugin with a `settings/section` |
| Add one setting to a section that's there | A plugin with a `settings/setting` whose `in` names it |
| Decide something under "You" for everybody, such as the theme | `fixed` in the edition, by the name it's kept under. The setting is locked, the line under it says who decided, and the button in the menu goes |
| Change what a setting looks like or asks | An item with the same `id` and `replaces: 'settings'` |
| Leave a section out | Don't list the plugin that has it |

```ts
export default defineEdition({
  id: 'example',
  fixed: { 'lotaki-studio-theme': 'light' },
  // ...
});
```

The first plan was to put the fixed value in an item too. That's too late for the theme: plugins load in the browser, and by then the page would've been drawn in the other one. In the edition it's part of the page's HTML, so it's right from the first frame. What you chose yourself stays in your browser, and counts again in a Studio that leaves it to you. An edition can't fix movement, since not everybody can work with things that move.

Settings has no idea which edition it's in, and a fixed value in an edition is only a convenience. If it has to hold, it's the server's minimum.

The example edition does both: it adds the part called Notes with a screen of its own, and it decides on the light theme. You don't look after the server there, so it also shows Settings without that group.

## In which order

| Step | What you get | Needs |
|---|---|---|
| 1, built | The page with its list, search, addresses and phone layout, and everything under "You", including the theme | The light theme |
| 2, built | The four tenant sections on example data, with rights, locks, minimums, undo and the questions before a risky change. In the tenant Globex you may look and not change | Step 1 |
| 3, built | The server group on example data, and a section and a fixed theme in the example edition, to prove that a variant can do both | Step 2 |
| 4 | The same screens on a real server | The engine's settings (piece 5.19) and the admin API (5.18) |

Each step comes with its tests: every kind of setting, each source and lock, a refused change, no storage, both themes, 360 to 2560 px, and 100% coverage.

## Decisions for you

| Decision | Recommendation |
|---|---|
| Can Studio change the server's settings, or only show them? | Show them first, with the exact line for `lotaki.toml`. Two places that write the same value are hard to reason about, and a server is often set up from a repository |
| If a value is in the config file, does the file win? | Yes, and Studio shows it locked with the file's name |
| Save each change at once, or with a button? | At once, with Undo, and a question before the four risky ones |
| Does your theme follow you to another computer? | Not yet. That needs an account to keep it with, and it can move there later without a change you'd notice |

## Not decided in `docs/` yet

- What the right for the whole server is called, and whether looking and changing are two rights. The example calls it `server`. It comes with the session and not with a tenant, because permissions.md says operators have roles of their own
- What a tenant's minimums are called in `lotaki.toml`. The example has `least.access.keep` and so on, and shows no line for them, since you'd copy something that doesn't exist
- How providers and the price list are written down. The example charges by the call, as its agents do
- Whether a key for a provider can also come from the environment, and what Studio says then
- What the right to change a tenant's settings is called, and if looking is a right of its own. The example calls it `settings`, with `access` for the log, because permissions.md says turning a part off needs its own. Everybody may look
- What the money settings are called and what time a budget is for. The example has `agents.budget`, `agents.customers` and `agents.paused`, and counts by the day
- What happens past `max_storage` and `max_writes`, so the page doesn't say
- Whether Agents and Runs show that everything is paused. On the example data they don't yet
- Whether `log.keep`, `merge.keep` and the 7 days for an unused branch can be set for each tenant, or only for the whole server. Until that's settled they aren't in the table above
- Whether a tenant can be renamed, and where its time zone is kept
- What the admin API calls these, and how a change reaches a second open window
