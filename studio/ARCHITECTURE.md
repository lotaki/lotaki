# How Studio is built

Status: draft 1, 30 December 2026. The structure in here exists and runs on example data. The engine it's for doesn't exist yet, so everything that depends on the engine is marked.

Studio is where you look after your data in Lotaki, and where you'll build agents. It's a Next.js app of its own, apart from the website. A small core draws the frame, and everything you see inside the frame is a plugin. An edition is a list of plugins with a name, a mark and a colour. You make a variant by writing another list, and you never copy the core.

[README.md](README.md) shows how to run it, write a plugin and make an edition. This page is about why it's shaped this way.

## The parts

```
app/            Next.js: two small files that join an edition to the core
core/           the frame, the plugin rules, the pieces every screen shares
plugins/        one folder for each part of Studio, such as tables and keys
connections/    where data comes from. Only "example" today
editions/       standard, and example
scripts/        reads an edition before a build, and serves a finished one
tests/          the plugin rules, the core and every screen in a browser, and which code ran
```

A plugin imports `@lotaki/studio` (types and `definePlugin`), `@lotaki/studio/ui` (hooks and pieces for its screens) and, if it draws reliefs, `@lotaki/studio/paper`. That last one is apart so the drawing code is only fetched by a page that uses it. The built-in screens have the same interface as everybody else, and a test fails if one reaches further into the core. Apart from React, the two packages under the grid (`@tanstack/react-table` and `@tanstack/react-virtual`) are the only others a plugin in this folder may use. If a built-in screen can't be written with the public interface, the interface is what gets fixed.

`core/` never imports a plugin, a connection or an edition. Another test checks that, and the core's own browser tests run on an edition without any of the plugins in here.

## What the core owns

| Part | Why a plugin can't have it |
|---|---|
| The frame, the menu and phone layout (`core/small.css`) | There's one of each, and every plugin counts on it being there. On a phone the first four pages of the menu are in a bar at the bottom, so the order of an edition's plugins decides which. In an app it's the way back and its first three |
| Addresses | Two plugins mustn't fight over one. A plugin names a page, and the core gives it `/that-name/`, or `/app/that-name/` in an app |
| The session, the tenant, the branch and the connection | A plugin is handed a connection that's already tied to one tenant and one branch, so it can't ask for another tenant's rows by mistake |
| Whether things move | One button pauses everything, and it's off when your computer asks for less |
| What you're told when the server refuses | It should read the same everywhere |
| Colours, type and spacing | They're CSS variables, and an edition may change the accent. Every colour has a light and a dark value (`core/colors.css`) |
| Light or dark | It's what your computer asks for until you choose, and your browser keeps the choice. It's set before anything is drawn, so a page never flashes in the other one |
| The command list, on Cmd K or Ctrl K | One list, with every page in it already |
| Loading plugins and catching their crashes | It has to keep working when they don't |

## What you can plug into

The core has six points of its own: `page`, `app`, `command`, `commands`, `scope` and `bar`. A plugin can open more points, and other plugins fill those. Order, replacing, switching off and crash handling work the same way for all of them, because there's one mechanism.

| Point | Opened by | What you give it |
|---|---|---|
| `page` | core | An address, a title, a place in the menu, the right it needs, the screen, and two numbers for the menu: how many there are and how many wait for you |
| `app` | core | A space with a menu of its own, for a plugin with many pages. You give it a title, one place in the menu of Studio and the right it needs |
| `command` | core | A title and what it does |
| `commands` | core | A function that makes commands from what's in another point, such as one for each setting |
| `scope` | core | Something to choose next to the tenant, such as a branch. It's drawn twice: a line in the switcher, and a list in its popover |
| `bar` | core | A line over every page. It may draw nothing |
| `tables/panel` | the tables plugin | A panel beside a table's rows. It's told which table |
| `tables/cell` | the tables plugin | How one kind of value is drawn, such as a date |
| `agents/part` | the agents plugin | A part of the agent builder, with its screen, its line in the list and what it checks |
| `settings/section` | the settings plugin | A part of the settings page, for you, the tenant or the whole server, with a screen of its own if it needs one |
| `settings/setting` | the settings plugin | One setting as data: its name, what kind of value it has, the right it takes, and what to ask before a risky change |
| `settings/kept` | the settings plugin | What a name in the browser's storage is for, in words |

When a plugin opens a point it says in TypeScript what goes in there, so a panel for the wrong screen doesn't compile.

### A page, or an app

Most plugins add a page to the menu of Studio, and that's still the usual way. A subject with many pages, such as signing in, would fill that menu for everybody who isn't busy with it. So a plugin can add an `app`. It's one line in the menu, and when you open it the menu shows its pages and a way back.

- **The address decides what's in it.** The pages of the app `signing-in` are `signing-in/accounts`, `signing-in/sessions` and so on. There's no second list that could say something else, and a link shows where it goes. One slash is all there is: an app has pages and no apps in it. The server keeps `api`, `auth`, `mcp`, `live` and `health` for itself at the same address, so a page or an app can't have one of those names, and the plugin `auth` brings the app `signing-in`.
- **It's the same frame.** The core draws the menu, the bar on a phone, the tenant, the branch and the command list. An app brings pages and groups, so it can't look or behave like a different product, and nothing in a page has to know that it's in one.
- **Out is where you were.** The way back goes to the page you came from, with what you had open. If you came straight to an address in the app, it goes to the first page of the edition. After switching to another tenant or branch it's only the page, since what you had open may not be there.
- **The right of the app is asked with the one of the page.** Without either, the page says that you can't open it, as with any other.
- **Other plugins can add pages.** They have to need the plugin of the app, so their pages go off with it.

The agent builder is made of `agents/part`. Purpose, start, brain, knowledge, memory, tools, changes, limits, test and versions are ten entries in it, and a plugin can add more or replace one. The first eight are settings, with the picture of the agent on the right and the checks and the schema under them. The last two have `whole`, so they get all of that room:

```ts
type AgentPart = Panel<{ agent: Agent; edit: (settings: Partial<Settings>) => void }> & {
  /** Which parts it's with in the list. */
  group: GroupId;
  /** The square in the list. */
  color: string;
  /** After its name in the heading, as one sentence. */
  lead: string;
  /** Under the picture of the agent. */
  caption: string;
  /** A few words for the list, such as "2 tools". */
  summary: (kit: Kit, agent: Agent) => string;
  /** The square is only an outline, because there's nothing in it. */
  empty?: (kit: Kit, agent: Agent) => boolean;
  /** What to look at while you build. */
  checks?: Look[];
  /** It has the whole editor, without the picture and without the checks under it. */
  whole?: boolean;
};
```

Studio never makes up words of the schema language. A setting that has no word yet is listed in plain words next to the schema. An agent that's in your schema goes live with your code, so Studio keeps a draft of it and gives you the text to copy. Only an agent you made in Studio goes live from Studio.

The checks in the builder are there for the person who builds. The server looks at the settings again before it keeps them and before a version goes live. What a plugin adds in `checks` runs only on screen, so a rule that has to hold belongs in the engine too.

That's the interface half only. A new harness, tool or guard is a plugin for the engine, as [agents.md](../docs/agents.md) describes. Studio asks the engine which ones there are.

### Plugins that build on another one

Queries draws the same cells as Tables and reads the same model of a table. What a plugin has for others goes in two folders. `plugins/<id>/share/` is for types and plain functions, and `plugins/<id>/pieces/` is for components and their styles. They're imported as `@lotaki/studio/plugins/<id>/share` and `@lotaki/studio/plugins/<id>/pieces`. Only a plugin that lists `<id>` in `needs` may do that, so the shared code can't be there without the plugin it belongs to. A connection may import `share/` too. It can't have the pieces, because the tests read a connection with plain Node. A test checks all of this.

Styles for the pieces go in the same folder as they do, inside `[data-share~='<id>'] { }`. The core puts a plugin's own id and the ones it needs on the element around it, so they reach exactly those plugins.

### What we left out

- **Menu items apart from pages.** Every item opens a page, so it's a field on the page.
- **Themes from plugins.** Two plugins can't both choose the colours. The core has a light and a dark theme, and the edition picks the accent. You give the accent for dark, and Studio makes it dark enough to read on light.
- **Data sources from plugins.** A plugin that could swap the data under every other plugin could also change what they show. The edition names one connection. New kinds of data come through an engine plugin, on the server.
- **Login providers.** The server signs people in and has the sign-in page, as [plugins.md](../docs/plugins.md) says, and Studio is told who you are. The Studio half of `lotaki-auth` is an app with ordinary pages, for accounts, sessions, invitations and the ways to sign in. It shows and changes what the server keeps, and signs nobody in.
- **Hooks into another plugin's screen that it didn't open.** If you need one, ask for a point. Reaching into someone else's markup breaks on their next change.

## Editions

```ts
export default defineEdition({
  id: 'example',
  brand: { name: 'Example Studio', mark: [...], accent: '#f3b65f' },
  home: 'tables',
  plugins: [...standard.plugins, example],
  connection: () => import('./connection'),
  fixed: { 'lotaki-studio-theme': 'light' },
});
```

`fixed` is optional. It decides something for everybody that you'd otherwise choose in your own browser, by the name the browser would keep it under. It's read where every such value is read, in `core/kept.ts`, so the screen, the menu and Settings can't disagree, and the theme is in the page's HTML before any code runs.

That's all an edition is. The core doesn't know what kind of edition it's in, and has no setting that asks. If a variant needs something the core can't do, the core gets a point that any plugin could use.

A private variant lives in its own repository as a package whose default export is an edition. You install it next to Studio and build with its name:

```bash
STUDIO_EDITION=@your-company/studio pnpm build
```

Nothing in this folder changes. `pnpm test` does exactly this with the throwaway package in `tests/outside-edition/`, and checks its pages in a browser.

**Order.** By an optional `order` number, then by the plugin's place in the edition's list, then by its place in the plugin. The edition's author decides, and it never depends on which file loaded first.

**Replacing.** Give your item the same `id` and name the plugin you're taking it from: `replaces: 'keys'`. It takes over the address, so links keep working. A second plugin can replace the replacement by naming that one.

**Leaving out and turning off.** An edition leaves a plugin out by not listing it, and then none of its code is in the build. You can also turn one off in Settings, for your own browser. Whatever needs it goes off with it, and Settings says so. If you open a page whose plugin is off, the page tells you and has a button that turns it on, together with what it needs. A plugin marked `required` can't be turned off.

**Conflicts.** These stop the build, with a sentence that names both plugins:

- two plugins with one id, or two items with one id where neither says it replaces the other
- two plugins that both replace the same item
- replacing something that isn't there, or needing a plugin that isn't there
- filling a point nobody opened, or opening one under another plugin's name
- a page or an app whose name can't be an address, or a home page that doesn't exist
- an app without a page, a page in an app that nobody adds, or an app and a page with one address
- a page in another plugin's app without needing that plugin

Turning plugins off can only take things away, so there's nothing new to clash while Studio runs.

**Crashes.** Every page, panel, cell and section has a boundary of its own. When one throws or its file doesn't load, you see which plugin it came from and a button to try again, and the rest of the screen stays. A cell is too small for that, so it shows its plain value. A scope becomes one line in the switcher and one in its popover. A command that fails says so. A number that fails isn't shown. If it was the server that refused, you read the server's words, because nothing stopped working.

That's protection against mistakes and not against attacks. A plugin's code runs in the same page as everything else, so it can loop forever, and it can read what you can read. Adding one means trusting it like your own code, which is the rule [plugins.md](../docs/plugins.md) has for native plugins. Plugins from strangers would need a frame of their own in the browser, and that belongs with WASM plugins in 2.0.

## At build time and while it runs

| Decided when you build | Decided while it runs |
|---|---|
| Which edition, plugins, points and addresses | Which tenants you have, and your rights in each |
| Order, replacements and conflicts | Which plugins you turned off |
| Name, mark and accent | The data |

Next.js draws the frame, titles and icon while it builds. The screens are client components, since all their data is behind a login that the build doesn't have.

A plugin's `index.ts` holds only data and `import()` calls. That keeps it small enough to load everywhere, and it means a page's code is fetched when you open that page and not before. A page you have no right to is never fetched at all. Code that isn't in the edition isn't in the build: a test searches each build for the other one's words.

One thing we found by trying: if Next.js's own server code imports the list of plugins, it puts every screen into every page. So `next.config.mjs` reads the edition with plain Node, checks it, and hands Next.js only the addresses and the titles. It also means that you restart `pnpm dev` after adding a page.

## Lines, text and icons

Most of a screen is boxes with thin lines, so a line that's half a pixel off shows. These rules keep them straight:

- **`--lh` is the line height.** Set that, and leave `line-height` alone. It's rounded to whole pixels, so whatever comes under a text starts on one.
- **A line between two parts has one owner.** The lines are see-through, and two on top of each other look brighter than the rest. `lineProblems` in `tests/screens/help.mjs` finds lines that lie next to each other, lie between two pixels, or stop just short of the one they should meet.
- **`--in` is the left edge inside an editor.** The first column of a table, the notes and the line of facts at the bottom all start there.
- **Every line in `public/icons.svg` has `pathLength="1"`.** The movement counts on it, so an icon you add needs it too, and a test checks that. Logos are filled shapes and don't move.
- **Nothing moves when somebody paused motion or asked their computer for less of it.** That goes for icons as well.

## Hiding isn't a permission

The server decides what you may read and do. The session brings a list of rights for each tenant, and one for the whole server if you look after that. Studio uses them to leave out menu items and to say "you can't open this" early. If somebody changes those lists in their browser they get a menu item and an error, because the server refuses the call itself.

The example connection behaves that way too. In the tenant Globex you have no right to keys, so there's no menu item, `/keys/` says why, and asking the connection directly is refused as well. A test does the third one.

A sealed column is the same kind of rule. What's in it never leaves the server, and that has to stay true after somebody drops the column in a branch. So the example server leaves dropped columns out of rows and out of the history, and it refuses a new column with the name of a dropped one, which would otherwise get the old values. A real connection has to do both.

The names of the rights are ours for now. The engine hasn't got a list yet.

## Data

A plugin says in TypeScript what it needs to ask, and a connection answers:

```ts
interface KeysService {
  list(): Promise<Key[]>;
  setRevoked(id: string, revoked: boolean): Promise<void>;
}
```

`connections/example/` answers from memory. When the engine exists, `connections/lotaki/` will answer from a server, with the same types, and no screen changes. A connection also says when something may have changed, and then the screens ask again.

A private plugin brings its own service and its own answers, and its edition adds them to the connection.

A branch is a copy of a tenant's data to try things in. It's part of the scope, next to the tenant: `connection.open(service, tenant, branch)`, where an empty name is the main one. The core doesn't know which branches there are. It hands over the name from the address, and the connection refuses one it doesn't have. A service that lists the branches should answer from an unknown one too, or there's no way out of it. An edition without a plugin for branches shows no trace of them.

What a branch does to a column belongs to that column and not to its name. The branch it came from can take the column back and add another one with the same name, and then nothing old may count for the new one: words don't end up in a column for dates, and it isn't personal because the one before it was. So the server keeps the column with every change to it, and with every value written in it, in `of`. A page never has to send that, and the server doesn't believe it when one does.

Unknown until the engine is designed that far, and left open on purpose:

- how Studio talks to the server, and what the calls look like. [crates.md](../docs/crates.md) has an admin API and a TypeScript client, and neither is specified
- how a live query reaches a screen. Today it's "something changed, ask again", and `@lotaki/react` will probably do better
- the names of rights, how a session is kept, and who you're signed in as
- how an engine plugin's own actions are called from its Studio half
- paging and large results. The example has a handful of rows
- jobs: how a schedule is written in the schema, whether it has a time zone and what happens when the clocks change, what becomes of turns that were missed while the server was off, how long past runs are kept, and whether you can make a schedule in Studio at all. The example has cron and intervals, a time zone for each schedule, and schedules made in Studio, so you can judge them
- branches: whether saved queries belong to a branch the way rows and the schema do. The example treats them like that
- signing in: which fields another service needs, and how long helping somebody from outside may last. The example says an hour

## How it reaches you

[crates.md](../docs/crates.md) says the console is served from the engine's own binary. A Next.js app can do that as a static export.

| | Static export, served by the binary | A separate Node server |
|---|---|---|
| To run Lotaki | One process, as planned | Two, and Node on every machine |
| Login | The same address as the API, so one cookie | A second server that holds or forwards logins |
| Versions | Studio always matches its engine | They can drift apart |
| Next.js features | No server code: no server actions, middleware or pages made on request | All of them |
| Changing the edition | Another build of the binary | Another deploy of the Node server |
| Building | Node on the build machine only | The same |

**We recommend the static export, and this app builds one.** Studio has no use for a server of its own, because the engine is the server. The finished folder is plain files that any web server can hand out.

It has costs. Addresses have to be known when you build, so a page is a path and the place inside it comes after a `#`, as in `/tables/#Acme@new-pricing/ticket/1042`. That's the tenant, the branch, and the place on the page. Without an `@` it's the main branch, and an `@` in a name is written `%40`. That turned out well: the part after `#` never reaches a server, so row keys don't end up in its logs. The tenant is in there too, so a link you send opens the tenant you meant. Studio also has to sit at the top of its own address, because a path like `/studio` has to be known at build time. And Next.js puts small scripts into its pages, so a strict content security policy needs their hashes.

The binary has to hand out the files as they are, use `index.html` for a folder, and answer everything else with `404.html` and the status 404. `scripts/serve.mjs` is those rules in a few lines.

### The Studio half of an engine plugin

[plugins.md](../docs/plugins.md) lets an engine plugin bring pages and panels, and calls that its Studio half. It's always optional. Here that half is an npm package next to the crate, and it's an ordinary Studio plugin. To use it, you install it, add it to an edition's list and build Studio again.

So `lotaki build --with <crate>` can put the ready-made files of Studio into your server, and that needs no Node. It only needs Node when you also want the crate's Studio half. That's the price of putting plugins in at build time, and it's the choice the engine made for native plugins too.

The plan has "adding Studio pages without building it again" for 1.2. This structure doesn't do that yet. A page that arrives later has to share one copy of React with Studio, its conflicts have to be found while Studio runs, and the server has to know its address. The interface for writing a plugin can stay the same, because `load` doesn't care where the code comes from.

## Decisions for you

| Decision | Recommendation |
|---|---|
| Static export in the engine's binary, or a separate Node server | Static export |
| Which address Studio gets | Its own port or host name. A fixed path is possible if you pick it before the first release |
| When the plugin interface becomes a promise | We use it from the start and call it unstable. The login plugin (piece 5.28) is the first one from outside this folder, so promise it in 1.0, after that one has tried it |
| Whether your theme and the other settings of yours follow you to another computer | Not yet. It needs an account to keep them with. [SETTINGS.md](SETTINGS.md) has the other decisions about settings |
| Whether turning a plugin off is kept for each browser or for the tenant | For each browser until there's a server to keep it |
| When a plugin should be an app | When it has more than about three pages of its own. Auth is the only one today |
| The names `@lotaki/studio` and "standard" for the open edition | Keep both, unless you have better ones |

What a company variant contains and what it costs isn't decided, and nothing here assumes anything about it. The `example` edition only shows that one can be made.

## Lines in `docs/` this changes

Nothing in `docs/` has been edited. The line numbers are from 30 December 2026 at 03:13. Those files are still changing, so look for the words if a number is off.

| Where | Suggested wording |
|---|---|
| `crates.md` 106 | `lotaki-studio`: "The finished files of Studio, handed out by the server. The app itself is the npm package `@lotaki/studio`" |
| `crates.md`, in the same table | A new line, `@lotaki/studio`: "Studio, a Next.js app built from plugins, and the interface for writing one" |
| `crates.md` 129 | "`lotaki-studio`, with the app in `studio/`" |
| `plugins.md` 58 | "Pages, and panels on other pages, in Studio. An npm package next to the crate. Always optional" |
| `plugins.md` 145, after `lotaki build --with <crate>` | "If you want the crate's Studio half too, this builds Studio again and needs Node on the machine that builds. Running it never does." |
| `building.md` 268, piece 5.18 | "Admin API, and Studio's first screens connected to it" |
| `building.md` 269, piece 5.19 | `build --with` can also build Studio with a crate's Studio half |
| `building.md` 270, piece 5.20 | The container is built with Studio's files in it. It needs Node to build and not to run |
| `building.md` 380, piece 11.15 | "Studio's agent builder connected to the engine, with a point for each part, ..." and the rest as it is |
| `fabriq-match.md` 121 | "Admin API and Studio" and the rest as it is. Each of those screens is a plugin |
| `project-plan.md` 103 | Once you've agreed: "Studio is exported as plain files and served from Lotaki's own binary. A plugin's Studio half is an npm package that goes in when Studio is built. [Studio's own plan](../studio/ARCHITECTURE.md) has the reasons" |
| `project-plan.md` 137 | "studio pages beyond the basics" can stay. Each is a plugin, so leaving one out is one line in the edition |

These mention Studio and stay true: `agents.md` 57, 152 and 322, `building.md` 267, `cases.md` 400, `crates.md` 12, `fabriq-match.md` 122, `languages.md` 51, `plugins.md` 78, and `project-plan.md` 49, 99, 110, 160 and 161.

## Where the parts of a screen go

Every screen in the standard edition is a plugin, and so is the next one you add. The README has a first one to copy. For a screen with data of its own:

1. Make `plugins/<name>/index.ts` with `definePlugin` and one `page`. `plugins/keys/` is a small one to start from.
2. Write down what the screen asks and what it changes, as a service. For `approvals` that's `list()` and `answer(id, approved)`. If other plugins or the connection need its types, put them in `share/`.
3. Put the example rows and the functions that change them in `connections/example/`. Things that touch two screens go there as well: approving a refund changes invoices, so `answer` does both and says that something changed.
4. Draw it with `useAsk` and `useService`, and keep its styles inside `[data-plugin='<name>'] { }`.
5. Add the plugin to `editions/standard/index.ts`. `pnpm check` tells you what doesn't fit.
6. Write down what you can do on the screen in `tests/screens/<name>.test.mjs`. `pnpm test` names every line that never ran, and it has to be none.
