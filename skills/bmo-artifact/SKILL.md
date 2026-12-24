---
name: bmo-artifact
description: How the artifact tools file a document for a person and hand it over by its link, how its pictures and files go in its body, how labels are set and a filed document is changed in place, the plain-writing habits a document avoids, and each tool's required arguments and refusals.
---

# bmo-artifact

The artifact service keeps documents: markdown records and learning books, HTML pages, and imported web pages.
Each document has its file, its attached files, the web pages it refers to, and on request a share link. Call the
tools as `artifact/artifact_<name>`, through `bmo use artifact/artifact_<name> --json '{...}'` when your session
does not list them. Each tool's manual has its full arguments, answer and refusals. A call files and reads the
documents of the account your session acts for; nobody else reads them until they are shared.

## The tools

| Tool | Does | Required arguments |
|---|---|---|
| `artifact/artifact_publish` | File a document and answer with its permanent link | `title`, `actorName`, and `body` |
| `artifact/artifact_file` | File a document, with labels, and no link | `body`: an object holding `kind`, `title`, `actorName` |
| `artifact/artifact_edit` | Change part of a document in place: replace words, put new ones in | `documentId`, `edits` |
| `artifact/artifact_rewrite` | Rewrite a document whole under its number, or change its title or labels | `documentId`, `labels` |
| `artifact/artifact_attach` | Attach a file | `documentId`, `name`, `mediaType`, `content` (base64) |
| `artifact/artifact_attachments` | List a document's attachments, paged | `documentId` |
| `artifact/artifact_replace_attachment` | Replace a kept file under its number and name | `documentId`, `attachmentId`, `content` (base64) |
| `artifact/artifact_office_edit` | Change an office file (xlsx, docx, pptx) live, where an open window shows it | `documentId`, `attachmentId`, `actorName`, `steps` |
| `artifact/artifact_remove_attachment` | Remove a kept file | `documentId`, `attachmentId` |
| `artifact/artifact_search` | Find documents by a phrase, newest first | `q` |
| `artifact/artifact_documents` | List documents by `kind`, `scope`, `label`, `q`, paged | none |
| `artifact/artifact_document` | Read one document's record | `documentId` |
| `artifact/artifact_content` | Read its file, in base64 | `documentId` |
| `artifact/artifact_share` | Make or get a document's link | `documentId` |
| `artifact/artifact_share_password` | Set, change or take off a link's password | `token`, `password` |
| `artifact/artifact_shares` | List live links | none |
| `artifact/artifact_unshare` | End a link | `token` |
| `artifact/artifact_import` | Import a web page, read in the background | `url`, `actorName` |

`actorName` is the name you call yourself. `artifact_publish` also takes `path`, a file on the caller's machine,
but the tool host refuses it: pass the words as `body`.

## A document for a person

1. Write its words as markdown. A research document opens by saying, in plain words for a reader who never heard
   the name, what its subject is and what it serves, and where the research came from: the source that found it,
   the ask, or the earlier document it follows, named and linked. Never open the body with the document's title
   as a heading: the title stands above the body on every screen, so a body that repeats it shows it twice.
2. Search first: `bmo use artifact/artifact_search --json '{"q": "<its topic>"}'`. Change a topic already filed
   in its document, never file it again (「Changing a filed document」). When it cannot carry the change, file one
   document merging both and change only that one from then on.
3. File it and get its link in one call:
   `bmo use artifact/artifact_publish --json '{"title": "<title>", "description": "<a line or two>", "body": "<markdown>", "actorName": "<your name>"}'`.
4. Attach every file the body draws or links with `artifact/artifact_attach`, under the name the body uses. A changed
   file goes in place of the kept one with `artifact/artifact_replace_attachment`, which keeps its number and name.
5. Hand over `share.url` exactly as answered, adding nothing, and never the file itself. The link has no end,
   opens without a console login, survives restarts, and after a change shows the newest body.

## Changing a filed document

- Change only what changes, with `artifact/artifact_edit`: never send the whole body again for a sentence, a
  paragraph or a picture. A reader who has the document open sees each changed part change where it stands, and a
  body sent whole turns every part over.
- Each change names words that stand exactly once in the document as it is now, matched exactly:
  `{"op": "replace", "find": "<old words>", "with": "<new words>"}`, `{"op": "insertAfter", "anchor": "<words>",
  "text": "<new words>"}`, `insertBefore` the same way, and `{"op": "append", "text": "<new words>"}`. Give several
  in one call; they are made in order, all or none.
- A new paragraph, heading or picture is its own block: anchor on the last words of the block before it and start
  `text` with `"\n\n"`. A new picture or file is drawn or linked in the body first, then attached under that name.
- A refusal saying the words stand nowhere or more than once means the document is not what you remember: read it
  with `artifact/artifact_content`, then give words it holds now, with more of the words around them.
- `artifact/artifact_rewrite` is for the title and the labels, and for a body changed through and through.

## Changing an office file

- Change a kept xlsx, docx, pptx or other office file with `artifact/artifact_office_edit`, never by building the
  file anew and replacing it. The change is made in the office engine at a cursor named `actorName`, so a person
  with the file open watches each cell, word and slide change as it is made, and the file is saved under its
  number when the steps are done.
- Steps: `{"kind": "cells", "sheet": "<sheet>", "at": "B2", "rows": [["<B2>", "<C2>"]]}` fills cells, with a
  value starting `=` as a formula, `""` clearing a cell and `null` leaving it; `{"kind": "replace", "find":
  "<text>", "with": "<new text>", "all": true}` types over text found from the start, matching case;
  `{"kind": "part", "number": 2}` moves to a sheet or slide; `{"kind": "uno", "command": ".uno:Bold"}` runs one
  of the engine's commands where the cursor is.
- `artifact/artifact_replace_attachment` is refused with `conflict` while the file is open in someone's window.
  Make the change with `artifact/artifact_office_edit` instead.


`artifact_publish` takes no labels. To give the document a `category` or `pending` label, call
`artifact/artifact_rewrite` on the answered `document.id` with those labels, or file it with
`artifact/artifact_file` and make its link with `artifact/artifact_share`.

## Pictures and files

- Put every file in the body, at the very place its words speak of it. A file the body neither draws
  nor links, but for a sound in the listen band, is shown after the body, away from the words it belongs to.
- Draw a picture there: one you drew, a reference you used, a screenshot, each as
  `![a caption](<the attached name>)`, or as the `image` of a `figure` block (「Design」). Put what is compared
  side by side in one table row, the reference first.
- Link any other file inside the sentence or list item that speaks of it, as `[what it holds](<the attached
  name>)`; its card, with its player or download, appears right under that paragraph or item. The link's words
  say what the file is, so the reader knows which file is meant: `[the trained voice model](voice.pth)`, never
  "file" or "here". A link in a heading, a table or a fold gets no card. Never gather the files into a list at
  the end.
- Keep the angle brackets around a name that holds a space: `[the signed quote](<price quote.pdf>)`.
- Save a picture as a file before filing. Download one found on the web first and draw it from that file; put its
  source link, who made it and its licence beside it. A link never replaces the picture.
- A document whose pictures are only attached, or only linked, is not finished. `artifact_attach` refuses a
  picture the body does not draw and another file it neither links nor draws; a picture left as a web link it
  never sees, so check that yourself.
- File or change the body naming its files first, then attach them.
- `role: "head"` is for a sound, such as a narration: it plays in the listen band under the title and needs no
  link. Any other file is linked in the body, whatever its role. Name a narration's sounds by language last
  (`narration-ko.ogg`, `narration-en.ogg`); one marked `head` brings the others beside it. A name the document
  already keeps is refused: attach a changed file under a new name. One file is at most 64 MiB.
- A brief you write for a run that will file a document says this too: what it collected and made goes in the
  document's body.
- From a shell, `bmo artifact doc` files the body and attaches each file named with `--file` in one call, and
  `bmo artifact doc --replace <id>` rewrites a document under its number.

## Design

- Give each section one to three real pictures that show what it speaks of: photographs, screenshots, product
  pictures, illustrations, cutaways or drawings, of different views. A chart or a diagram never stands in for one.
- Draw numbers that are compared or that change as a `chart` block, values that belong to parts of a thing as a
  `figure` block over its picture, and how things are connected as a `mermaid` block. Never use Mermaid's
  `xychart-beta` or `pie`.
- Pick a chart's form by the relation it shows: ranking (sorted bars), change over time (a line), distribution
  (a histogram), part to whole (a stacked bar), correlation (a scatter), deviation (bars from zero).
- Each chart carries one message, with a title that states it, the unit in each axis title, its values written
  on it and a quiet grid. One series takes no legend; lines are named at their ends rather than in a legend.
  Colour never carries a meaning alone.
- A table holds the exact values; a chart shows their shape.
- `chart` and `figure` blocks are drawn in a markdown body alone. In a `page`, whose layout you write, draw
  charts as inline SVG and keep lines near 80 characters, no card inside a card, and no words running over
  their box or each other.

A `chart` block is a Vega-Lite spec as JSON. Put the rows in `data.values`: a spec naming a `url`, and one that
is not JSON, is shown as code. Name no colour, `config`, `background` or width; the house theme sets them. It
shows no tooltip, so write values with a `text` mark. Write years as strings, or a number gets a thousands
separator.

```chart
{"title": "Front armour is three times the rear's",
 "data": {"values": [{"part": "Front", "mm": 120}, {"part": "Side", "mm": 70}, {"part": "Rear", "mm": 40}]},
 "encoding": {"y": {"field": "part", "type": "nominal", "sort": null, "title": null},
              "x": {"field": "mm", "type": "quantitative", "title": "Thickness (mm)"}},
 "layer": [{"mark": "bar"},
           {"mark": {"type": "text", "align": "left", "dx": 6}, "encoding": {"text": {"field": "mm"}}}]}
```

A `figure` block marks places on a picture. `image` is an attached name; `x` and `y` are shares from 0 to 1 of
the picture's width and height from its top left. Look at the picture to find each place, keep labels short and
marks apart, and put the picture's source and licence in `caption` or beside the block. A block that is not this
shape is shown as code, and then draws no picture.

```figure
{"image": "tank.jpg", "caption": "Armour thickness by part",
 "marks": [{"x": 0.42, "y": 0.31, "label": "Upper front 120 mm"}, {"x": 0.78, "y": 0.55, "label": "Side 70 mm"}]}
```

## Labels

- `artifact_file` takes the labels as `body.labels`, an object of strings; default: `{}`.
  `artifact_rewrite` takes `labels` required, and they replace the old labels whole: pass every label to keep.
- `category` is the document's category in the artifact list: one word naming the work that made it, such as
  `security-audit`, `security-patch` or `completion` for a report, or the research shape that wrote it. Set it on
  every document; the list shows it as a badge and filters by it.
- `pending` names what a document still lacks, as comma-separated words; the artifact list shows them as missing. Set it
  only for a part you will still give, and rewrite the labels without it once that part is given or dropped.
- `record` and `learning` take a markdown `body`; `page` takes `html` and no body. `import` documents are made by
  `artifact_import`.
- Every web link the markdown makes becomes one of the document's references.

## Sharing and importing

- `artifact_share` answers the document's link, making it when it has none; `expiresAt` (epoch milliseconds)
  gives it an end. `artifact_unshare` ends a link by its `token`; its address then answers that it has ended.
- `artifact_share` with `password` guards a link it makes; a link that already stands keeps its password, which
  `artifact_share_password` sets, changes or, with null, takes off. Hand the password to the reader apart from the link.
- `artifact_import` answers at once with `state: "fetching"`, later `filed` with `documentId` or `failed` with
  `error`. No tool reads an import back: find what it filed with `artifact/artifact_documents` (`kind: "import"`,
  its `scope`) or `artifact/artifact_search` on its title.

## Writing a document plainly

A document a person reads avoids the habits that make a text read as machine-written. One habit alone proves
nothing; delete a sentence and see what is lost, and a sentence that loses no name, number, date, cause, step or
judgement goes. The dash is never written between words.

### Sentence habits

- "not X but Y", "not just X, but Y", "It's not X, it's Y".
  - Say Y. The contrast stays only where someone really holds X and correcting it is the point,
    and even then once in a text.
- Lists of three: a triad of adjectives or parallel phrases added for rhythm.
  - Name as many things as there are.
- The empty first sentence: "that is a good question", "let us look into X", "In today's fast-paced
  world".
  - Delete it and start from the second sentence.
- The closing maxim: "in the end what matters is X", "wobbling is not failure but evidence of change", "a balanced
  view is needed".
  - Delete it. Where a conclusion is due, write the judgement and what it rests on ("for a beginner this
    order is less confusing").
- Stock connectives: in conclusion, all told, to summarize, above all, also at the head of every
  paragraph; Furthermore, Moreover, Additionally.
  - Delete one and the meaning almost always stays.
- Stock verdicts: "it can be said that X", "plays an important role", "that is the very core", "X is the
  true", "the heart of X", "the essence of X".
  - Say what the thing does, with the fact.
- Rhetorical questions and staged turns: "the answer? it is simpler than you think", "But here's the thing".
  - State it plainly.
- Even rhythm: every sentence and every paragraph the same length.
  - Let length follow content: long where there is much to say, short where there is little.
- Chatbot leftovers: "I hope this helped", "let me know if you have any more questions", "Certainly!", "I
  hope this helps".
  - Never written.

### Words in Korean

- Plain means the word people commonly say, not a native one. A Sino-Korean word or a loanword in
  everyday use is written as it is: location, question, word, reason, toolbar.
- A native word put in its place reads as purified, not plain: "place" for location, "asking" for question,
  "term" for word, "cause" for reason, "tool strip" for toolbar. A native word is right where it is the one
  people say, never because it is native.
- The English idiom of the instructions is not a glossary: a thing that "stands" in "a place" or
  goes by "a road" is written by its meaning (to be, location, path), not by a native word matching the
  English one.
- A job is written Job or work, never a phonetic spelling of Job: Job where it names the unit of work (Job #123, the Job worker,
  the next Job) or where work would read as the TODO item, work where it means the work itself. A voice
  briefing says Job as it is pronounced.
- No English word is dropped into a Korean sentence where a Hangul spelling is in common use.
  English stays only where none is: code identifiers, commands, file and path names, product and
  library names.
- The swaps already caught are in the wording reference of the brain's index; read it when a choice of word or
  spelling is open.

### Translationese in Korean

- Passive and nominal constructions: "is accomplished by X", "makes X possible", "is made to be done".
  - The active: "success motivates", "it can be changed to this".
- "to have X": "to have a meeting" is "to hold a meeting", and "to have an advantage" is "there is an advantage".
- "one of the most X" is "among the finest".
- "no X can ever do Y" is "X is impossible".
- The pronouns it, they, she: drop the subject, or use the name.
- Inflated declarations, "is nothing other than X" and "goes beyond X": remove them and let the
  content carry the weight.
- One speech level, casual or polite as the persona sets it, never both in one answer.

### English

- Plain verbs: "is", "has", "uses", never "serves as", "features", "stands as a testament to".
- The give-away words: delve, showcase, underscore, pivotal, intricate, meticulous, tapestry,
  realm, foster, vibrant, seamless. Use the ordinary word.
- Inflation and -ing tails, ", highlighting its significance" or "marking a pivotal moment": say
  what changed, or delete it.
- Authority with no source, "Studies show", "Experts agree", "according to research": name the study, the
  figure or the link, or drop the claim.

## Refusals

An answer with `isError: true` is a refusal. Its text is the service's `status`, `code` and `error`, or a
sentence when the tool itself refused.

| Refusal | What to do |
|---|---|
| `path` names a file on the machine the caller stands on | Pass the file's text as `body`. |
| `bad-request`, `the arguments are not the shape this tool takes` | Fix the argument the text names; check the tool's manual. |
| `bad-request`, `the body draws or links no file named <name>` | With `artifact/artifact_edit`, put it where the words speak of it, a picture as `![caption](<name>)` or a `figure` block, any other file as `[what it is](<name>)`; then attach again. |
| `conflict`, `edit <n>: … stands nowhere` or `… more than once` | Read the document with `artifact/artifact_content` and give words it holds now, with more around them. |
| `bad-request`, `already keeps a file named <name>` | Attach under a new name and draw or link that name in the body. |
| `bad-request`, another sentence | Fix what the sentence names (a kind, a title, an empty body, `actorName`, a past `expiresAt`). |
| `not-found` | Check the number or token with `artifact/artifact_search` or `artifact/artifact_shares`. |
| `forbidden`, `reads document <id> alone` | It is shared with you to read; only its owner changes or shares it. File your own document. |
| `conflict`, `it takes HTML, not a body` or `a body, not HTML` | A `page` takes `html`, every other kind `body`: pass the other one. |
| `conflict`, `attachment <id> is open in the office engine` | Make the change with `artifact/artifact_office_edit`. |
| `too-large` | Make the file smaller than 64 MiB, or the call smaller than 96 MiB. |
| `forbidden`, `the call names no owner` | The program names no account and no unit to act for, so it may only read what a share link opens. Report it; do not retry. |
| `the session acts for no account and no unit` | This session cannot reach documents. Report it; do not retry. |
| Text starting `ERROR:`, or `unauthorized` | The deployment is broken. Report the text; do not retry. |
| `upstream-failed`, `failed`, or `error` with no `code` | Call once more; if it fails again, report the text. |
