# Lotaki Studio

Studio is where you look after your data in Lotaki. It's a Next.js app made of plugins, and it runs on example data for now, because the database it's for is still in design.

## Run it

You'll need pnpm and Node 22, from 22.18 on. That's the version it's tested with. Node 27 can't run it, because Next.js 16.5 gives an error on every page there, so Studio says so and stops.

```bash
pnpm install
```

```bash
pnpm dev
```

That's the standard edition, on http://localhost:3418. `pnpm dev:example` starts the example edition on http://localhost:3438, and both can run at the same time.

For the finished files, build first and then serve them. The example edition has `build:example` and `start:example`.

```bash
pnpm build
```

```bash
pnpm start
```

The build lands in `out/standard/`. It's plain files, so any web server can hand them out as long as it uses `index.html` for a folder and answers everything else with `404.html`. Don't start two builds at once, since Next.js uses `.next/` for both of them.

## Write a plugin

Let's say you want a page that lists who has access. Make a folder, `plugins/people/`, with two files. The first one says what the plugin adds:

```ts
// plugins/people/index.ts
import { definePlugin } from '@lotaki/studio';

export type PeopleService = { list: () => Promise<string[]> };

declare module '@lotaki/studio' {
  interface Services {
    people: PeopleService;
  }
}

export default definePlugin({
  id: 'people',
  name: 'People',
  about: 'Who has access to a tenant.',
  adds: {
    page: [
      {
        id: 'people',
        title: 'People',
        menu: { group: 'Running it', icon: 'users' },
        load: () => import('./page'),
      },
    ],
  },
});
```

The second one is the screen. `useAsk` asks your service, and asks again when you switch tenants or when something changed. `Answer` shows grey shapes until the answer is there, or the server's own words if you're refused, so you only write the part where it worked:

```tsx
// plugins/people/page.tsx
'use client';

import { Answer, Title, useAsk } from '@lotaki/studio/ui';

export default function People() {
  const people = useAsk('people', (s) => s.list());
  return (
    <>
      <Title name="People." lead="Who has access to this tenant." />
      <Answer of={people}>{(all) => <p className="nt">{all.join(', ')}</p>}</Answer>
    </>
  );
}
```

You can say what the page looks like, and then nothing jumps when it's there. If the words after its name are always the same, put them in your `index.ts` too, as `lead: 'Who works here.'`, and leave them out of `Title`. Put `shape: 'split'` next to `load` in your `index.ts`, and `shape="split"` on the `Answer`. `Shape` in [core/index.ts](core/index.ts) has the ones you can pick. Without one a page gets the shape of a table, and an `Answer` gets a few lines of words.

Now it needs data and a place in an edition. Add `people: () => ({ list: async () => ['You'] })` to the makers in `connections/example/index.ts`, and add the plugin to the list in `editions/standard/index.ts`. Restart `pnpm dev`, because Studio reads the list of pages when it starts, and you'll find People in the menu.

A few things to know:

- `index.ts` holds data and `import()` calls. Components and styles go in the files it loads, which keeps your code out of every other page.
- Put your styles inside `[data-plugin='people'] { }` so they can't reach anybody else's screen. The fonts are CSS variables, at the top of `core/studio.css`, and so are the colours, in `core/colors.css`.
- There's a light and a dark theme, and each colour name stands for one of each. Use the names and no colours of your own, or your screen can only be read in one of them. A test checks your styles for that, and another reads every word on every screen in both. If you draw on a canvas, `useTheme()` says which one it is. Colours that mean something in your data, like the paper of a branch, stay the same in both.
- Import from `@lotaki/studio`, `@lotaki/studio/ui`, `@lotaki/studio/paper` and your own folder, and nothing else in here. A test checks that.
- To keep something small in the browser, use `keep` and `recall` from `@lotaki/studio/ui`, or `kept(name)` if the screen has to follow it. `isFixed(name)` says whether the edition decided it for everybody, and then your control has nothing to choose. A browser can block `localStorage`, and then reading it yourself takes your page down. Start the name with `lotaki-studio-`, and Settings lists it under This browser and can forget it. To say there what it is, add a `settings/kept`.
- `say('Saved.')` tells people what happened. Give it a button for a way back: `say('It is gone.', 'done', { name: 'Undo', do: bringItBack })`.
- Want to use a piece of another plugin? If it's in that plugin's `share/` or `pieces/` folder, list the plugin in your `needs` and import it from there, as in `@lotaki/studio/plugins/tables/pieces`.
- `useAct()` runs a change and tells people when the server refuses. Give it words for when it worked: `act(() => keys.setRevoked(id, true), 'It is revoked.')`. Without words it only speaks up when it didn't. `useOnce()` is the same for a button that makes something: two quick clicks are one.
- Code has the same colours everywhere: put `<Coloured text={query} language="dql" />` in a `<code>` or a `<pre>`. It knows `rust`, `dql`, `dtl` and `rules`, which is for access rules.
- An icon can show what's going on: `<Icon name="table-2" mood="loading" />`. The moods are `loading`, `thinking`, `live`, `done`, `warning` and `error`, each with its own movement and colour. Change them with `moves`, `color` and `pace`. Without any of the four, the icon is drawn once and never moves.
- Say `--lh: 1.4em` where you'd write `line-height: 1.4`. The core rounds it to whole pixels, so the lines under your text stay sharp.
- For a list with things you open next to it, use `<Editor>` with `useTabs()`. That gives you the tabs, a list you can resize or fold, the full window, and the phone layout. `<Divider>` is the line you drag, for any other two parts of a screen. Tables, Queries, Schema and the agent builder are all made with it. If what you opened has a list of its own, `back` and `up` say what the link back on a phone is called and where it goes.
- For a text in a language of its own, use `<CodeText>` from the pieces of Queries. You give it the language, what could come next and the mistake, and it does the rest. `draftsOf()` next to it keeps what people typed and haven't saved.
- `useStudio()` tells you the tenant and the branch you're in. `useAsk` already asks in that branch, so most screens don't need to know. Put `follows: true` on a page that shows what's in the branch, and the menu says so over its group.
- `fills: true` on a page makes it as tall as the window, and then you put what scrolls in a `<Scroll>`. When only some of its screens are like that, give it a function of the address: `fills: (rest) => rest.length > 0`. `useWhole()` gives your page the whole window for a while, without the menu.
- Some classes are there for every screen: `lk` is a link in the middle of words, `bk` is the way back to a list, `pfk` is a small tag for a word of code, `win` is a box and `btn` a button.
- On a phone (760 px and less) a bar with the first pages covers the bottom of the window. `var(--foot)` is how tall it is, so take that off anything that's as tall as the window or sticks to the bottom. `useSize()` says 'phone', 'middle' or 'wide', for when styles aren't enough.
- Things that move by themselves have to stop when someone pauses motion. Styles do that on their own. For a timer, use `useEvery`, and for the rest, ask `useMotion()`.
- `right: 'people'` on a page hides it from someone without that right. Your service has to refuse them as well, because hiding a page protects nothing.

You can also add to what others made. `command` is an entry in the list on Cmd K or Ctrl K, `commands` makes entries from what's in another point, `scope` is something to choose next to the tenant, with a line in the switcher and a list in its popover, `bar` is a line over every page, `tables/panel` is a part of what you read when you press the kind of a table, such as Rows, `tables/cell` draws one kind of value, and `settings/section` is a part of Settings. To take over something, use its `id` and say who you're replacing, as in `replaces: 'tables'`. And if you want others to add to your screen, open a point of your own and put a `<Slot>` where their boxes go. `tests/outside-edition/boxes.tsx` is the shortest example of that.

### Make it an app of its own

A page or two belong in the menu of Studio, next to everybody else's. A plugin with a whole subject can be an app inside Studio: one line in the menu, and behind it a space with a menu of its own. Auth is one, in `plugins/auth/`. You choose by what you add:

```ts
adds: {
  app: [{ id: 'staff', title: 'Staff', menu: { group: 'Access', icon: 'users' }, right: 'access' }],
  page: [
    { id: 'staff/teams', title: 'Teams', menu: { group: 'Who', icon: 'users' }, load: () => import('./teams') },
    { id: 'staff/shifts', title: 'Shifts', menu: { group: 'When they work', icon: 'date' }, load: () => import('./shifts') },
  ],
}
```

- A page is in the app when its id starts with the app's id and a slash. That's its address too, so Teams is at `/staff/teams/`.
- The line in the menu and the address `/staff/` both open the first page you may see. Nobody sees the line when they may see none of them.
- Inside, the menu has only the pages of the app, in groups you name, with a way back to where you were on top. On a phone the bar at the bottom changes the same way.
- `right` on the app counts for every page in it. A page can ask for another one as well. The server still has to refuse on its own.
- What waits in the pages is added up on the line in the menu. The list on Cmd K has every page, and finds them by the name of the app too.
- Link to a page as always: `<Go page="staff/teams" rest={['support']}>`. `page="staff"` goes to the app.
- Another plugin can add a page to your app, if it lists yours in its `needs`. `useStudio().app` is the app you're in, with its `id` and its `title`.

An app and a page can't have the same id, because they'd have the same address. Neither can be called `api`, `auth`, `mcp`, `live` or `health`: the server keeps those for itself, at the same address. That's why Auth is at `/signing-in/`. Restart `pnpm dev` after adding one.

### Add a setting

A setting is only data, and you don't write a screen for it. This one adds a line to the part called Agents and money:

```ts
adds: {
  'settings/setting': [
    {
      id: 'people.most',
      in: 'agents',
      title: 'People in this tenant',
      about: 'How many may sign in.',
      kind: { type: 'number', least: '1', none: 'No limit' },
      right: 'settings',
    },
  ],
}
```

That gives you the field, the check on what's typed, the undo, the lock for who may not change it, a place in the search and one on Cmd K. A `kind` is `switch`, `choice`, `number`, `time`, `size` or `words`. For a change that's hard to take back, `asks` gives the question that comes first. The value comes from the `settings` service of your connection, which has to refuse what isn't allowed, because the lock protects nothing. For something that's only yours, give it `keeps: 'lotaki-studio-...'` and it stays in the browser. For a part of its own, add a `settings/section`, and give that a `load` if a list of settings isn't enough. `group: 'server'` puts the part under This server, where only people with the right for the server see it. The service has to answer for those in `server()` and refuse everybody else.

## Make an edition

An edition is a list of plugins with a name, a mark, an accent colour and a connection. Look at `editions/example/`: it adds a page with data of its own, puts a box on the tables screen and a part in Settings, shows dates another way, changes the name and the logo, and decides on the light theme for everybody. Nothing outside its folder knows about it. It's there to show how it's done and it isn't a product.

To decide something of the kind you'd find under You in Settings, put it in `fixed`, by the name it's kept under: `fixed: { 'lotaki-studio-theme': 'light' }`. Settings shows it locked with your edition's name. That holds in your Studio only, so whatever has to hold for the data belongs on the server.

To make yours, copy that folder to `editions/<name>/` and build it with `STUDIO_EDITION=<name> pnpm build`. If two plugins want the same thing, the build stops and tells you which two. `node scripts/check.mjs <name>` checks that in a second, without a build.

An edition can live in a repository of its own too. Make it a package whose main export is the edition, install it here, and build with the package's name:

```bash
STUDIO_EDITION=@your-company/studio pnpm build
```

`tests/outside-edition/` is a package like that.

## Check your work

```bash
pnpm check
```

```bash
pnpm types:check
```

```bash
pnpm test
```

`pnpm test` checks the plugin rules, builds three editions, tries them in a real browser at widths from 360 to 2560 px, and then lists every piece of code that never ran in all that. It fails if there's any. The numbers come from the browser and from Node themselves, counted over what ran in tests, while building and in the pages. An `if` without an `else` is one thing they can't tell you about: you'll see it when the inside never ran, and not when the condition was always true.

The core's browser tests are in `tests/browser.test.mjs`, and they run on the edition in `tests/outside-edition/`. The ones for a screen go in `tests/screens/`, in a file for each plugin. A short one looks like this:

```js
import { studios } from '../lib.mjs';

const { look, atEveryWidth } = studios('standard');

look('a tenant without keys', 'standard', '/keys/#Initech', async (ui) => {
  await ui.says(ui.page.locator('.emp'), 'Nothing can connect yet.');
});
atEveryWidth('standard', '/keys/#Acme');
```

`look` gives a test a page of its own and fails if the browser reports an error. `atEveryWidth` checks the layout from 360 to 2560 px, with a mouse and with a finger.

The browser tests need Playwright and a Chromium, and neither is a dependency of this project. Point `PLAYWRIGHT` at the `index.mjs` of an installed `playwright-core`, and `CHROME` at the browser.

[ARCHITECTURE.md](ARCHITECTURE.md) has the reasons behind all this, what's still unknown, and where the parts of a new screen go.

The fonts are Instrument Sans and JetBrains Mono, both under the SIL Open Font License. It's in `app/fonts/LICENSE.txt`.
