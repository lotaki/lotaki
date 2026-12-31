# The Lotaki site

The landing page and its sub pages, and the docs. It's a Next.js app with
[Fumadocs](https://fumadocs.dev) for the docs. Studio is an app of its own, in `../studio`.

```bash
pnpm install
pnpm dev
```

Then open http://localhost:3000.

| Where             | What                                                              |
| ----------------- | ----------------------------------------------------------------- |
| `app/(home)`      | The landing page and its sub pages                                |
| `components/site` | What the pages above are made of                                  |
| `app/docs`        | The docs                                                          |
| `lib/files.ts`    | Finds the documents and pictures, and names their pages           |
| `lib/docs.ts`     | Which group a document is in, their order, and what they're about |
| `themes/lotaki`   | The Fumadocs theme                                                |
| `tests`           | Browser tests, and which code they reach                          |

## The docs

The docs are the Markdown files in `../docs`. There's no copy in here: the site reads them from there each
time it makes a page, so while you're developing you edit a file and reload. A new file shows up under
"Also here" until you give it a place in `lib/docs.ts`. Files in a folder called `tools` are left out.

One document's problem stays its own. If a file is too much for the reader, its page shows the text as it's
written, and if its title can't be drawn, the picture you share goes without it. The build names the file
and the reason either way. It also names files nobody can open, and those have no page.

A file starts with its title and how far along it is, and needs no frontmatter:

```md
# Using Lotaki

Status: draft 8, 30 December 2026. Planning only.
```

You can put settings between two lines of `---` at the top if you want to, and there are three:
`title`, `description` and `draft`. A title in the text wins. If there's anything else between those lines,
the whole block is text and you see it on the page. A comment counts as something else.

Links between files go by file name, as in `[ai.md](ai.md)`, and the page shows the title of the other
document. A link to a file that has no page becomes plain text, and the build names it if it looks like a
document. Pictures can be PNG, JPEG, GIF, WebP, AVIF or SVG, anywhere in `docs`, or in `public` if the
address starts with a `/`. One that isn't there leaves its description behind, and the build says so.
Capitals count in both, because they do on most hosts.

HTML does nothing in a document. Its words stay and its tags go, except `<img>`, which is a picture like
any other, and `<br>`, which starts a new line. That goes for links in HTML too, so write those as
Markdown. What isn't an HTML tag stays as you wrote it, so `<String>` is still there, and so is a tag you
never close, such as the `<table>` in a sentence about tables.

Every word you write should be on the page. The build counts the letters of both and tells you when
there are fewer on the page. That happens to words on the first line of a code block, next to the
language, because only a `title="..."` after the language shows up there. The count leaves out what
isn't meant to be read: HTML comments, `[//]: # (a comment)`, the address and the title of a link, and
in a code block the name of the language, `lineNumbers` or `lineNumbers=4`, `noCopy`, and numbers
between `{` and `}`.

The address of a page is the name of its file. Characters that mean something else in an address turn
into a `-`, and if two files would end up with the same one, the second gets a number. A very long name is
cut short and gets a few letters at the end that belong to that file.

The build reads the folder next to this one, so a host has to be allowed to read files outside `site`.

## Tests

```bash
pnpm test
```

It copies the site and the documents to a temporary folder, builds them there twice and runs everything:
once with the real documents, and once with the odd ones in `tests/odd`. At the end it names each line
that never ran. Set `PLAYWRIGHT` to the path of playwright-core and `CHROME` to a browser if they aren't
installed here. `tests/lib.mjs` says how to run one file or one test against a site you started yourself.
Two of them need no site at all: `tests/theme.mjs` and `tests/plain.mjs`.

The numbers come from V8, the engine in Node and Chromium, and the report also names code that no build
contains, such as the inside of `if (false)`. There are a few things it can't tell. It says when the inside
of an `if` never ran, and not when the condition was always true. It doesn't count default values, or the
right side of `??=`, `||=` and `&&=`. When a call always throws, it can take the lines after it for run,
in a `try` or not. The same goes for the last part of a `for (;;)` whose inside never runs. And the shader
in `paper/draw.ts` is one long string to it. So look at those yourself when you change one.

## The theme

| File          | What it does                                                                           |
| ------------- | -------------------------------------------------------------------------------------- |
| `theme.css`   | Colours, dark and light, and everything Fumadocs draws                                 |
| `plugin.tsx`  | A Fumadocs loader plugin that sorts the pages into groups and gives them their squares |
| `settings.ts` | Tells settings at the top of a file from text                                          |
| `markdown.ts` | Turns the text into a page, its index and what search finds                            |
| `remark.ts`   | Reads the title and the draft, takes HTML apart and finds the links                    |
| `heading.tsx` | Headings, also with a link in them                                                     |
| `words.ts`    | Finds the words that one text has and another one doesn't                              |
| `code.ts`     | Colours for code                                                                       |
| `layout.tsx`  | The bar across the top and the index at the side                                       |
| `page.tsx`    | One document                                                                           |
| `front.tsx`   | The first page, with a sheet of paper for each document                                |
