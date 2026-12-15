# artifact/artifact_publish

File a document and get back a share link to hand to a reader, in one call.

## Arguments

- `title` (required): the document's title.
- `actorName` (required): who files it; the name you call yourself.
- `body`: the words, markdown for `record` and `learning`, HTML for `page`. Required here.
- `path`: a file whose whole text is the body. The tool host reads no file of the caller's machine:
  `path` is refused; pass the words as `body`.
- `description`: a line or two shown before the document is opened; default: read out of the body.
- `kind`: `record`, `learning` or `page`; default: `record`.
- `scope`: your own grouping string, such as a project; default: none.

It takes no labels. To give the document a `category` or other labels, call `artifact/artifact_rewrite` on the
answered `document.id` afterwards, or file it with `artifact/artifact_file` and share it with
`artifact/artifact_share`.

```
bmo use artifact/artifact_publish --json '{"title": "<title>", "description": "<one line>", "body": "# <title>\n\n<markdown>", "actorName": "<your name>"}'
```

## Answer

- `document`: the filed document (`id`, `kind`, `title`, `description`, `labels`, `scope`, `actorName`, `owner`, `ownerUnit`,
  `createdAt`, `changedAt`, `attachmentCount`, `hasPicture`, `permission`).
- `share`: its link (`token`, `url`, `documentId`, `createdAt`, `expiresAt`, null).

Hand over `share.url` exactly as answered; it is already absolute. The link has no end, opens without a console
login, and survives restarts and rewrites: it always shows the newest body. Attach the pictures the body draws with
`artifact/artifact_attach` on `document.id`. How a document is designed, with its pictures and its `chart` and
`figure` blocks, is the `bmo-artifact` skill's 「Design」.

## Refusals

An answer with `isError: true` is a refusal; its text says why.

| Refusal | What to do |
|---|---|
| `path` names a file on the machine the caller stands on | Pass the file's text as `body` instead. |
| `give the document's words as body ...` | Pass exactly one of `body` and `path`; on the tool host, `body`. |
| `bad-request`: `no kind is named ...` | Use `record`, `learning` or `page`. |
| `bad-request`: `a document needs a title` / `the body is empty` / `a document needs an actorName` | Fill the argument named and call again. |
| `bad-request`: `the page has no title element` | Pass a `title`, or give the HTML a `<title>`. |
| `too-large` | The body is over 96 MiB. Shorten it. |
| `the session acts for no account and no unit` | Stop: this session cannot reach documents. Report it; do not retry. |
| Text starting `ERROR:` | The tool's deployment is broken. Report the text; do not retry. |
| `bad-request`: `the arguments are not the shape this tool takes` | Fix the argument the text names and call again. |
| `unauthorized` | The deployment's token is wrong. Report it; do not retry. |
| `upstream-failed` or `failed` | Call once more; if it fails again, report the text. |
| `error` with no `code` | The service did not answer. Call once more; if it fails again, report it. |
