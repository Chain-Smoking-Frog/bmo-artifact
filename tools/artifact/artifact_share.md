# artifact/artifact_share

Make a share link to a filed document. A document has one link: asking again answers the link it already has.

## Arguments

- `documentId` (required): the document's `id`.
- `expiresAt`: when the link stops opening, in epoch milliseconds, still to come; default: no end.
- `password`: the password the link opens with, 4 to 128 characters; default: none. It guards a link made by this
  call alone: a link that already stands keeps the password it has, which `artifact/artifact_share_password` sets.

```
bmo use artifact/artifact_share --json '{"documentId": <id>}'
```

## Answer

The link: `token`, `url`, `documentId`, `createdAt`, `expiresAt` (null for no end), `password` (whether one
guards it). Hand over `url` exactly as
answered; it is already absolute and opens without a console login.

## Refusals

An answer with `isError: true` is a refusal; its text says why.

| Refusal | What to do |
|---|---|
| `bad-request`: `expiresAt is a time still to come` | Pass a future time, or leave `expiresAt` out. |
| `bad-request`: `password is 4 to 128 characters` | Pass 4 to 128 characters, or leave `password` out. |
| `not-found` | Check `documentId` with `artifact/artifact_search`. |
| `forbidden`: `this reader reads document <id> alone` | It is shared with you to read; only its owner shares it. |
| `the session acts for no account and no unit` | Stop: this session cannot reach documents. Report it; do not retry. |
| Text starting `ERROR:` | The tool's deployment is broken. Report the text; do not retry. |
| `bad-request`: `the arguments are not the shape this tool takes` | Fix the argument the text names and call again. |
| `unauthorized` | The deployment's token is wrong. Report it; do not retry. |
| `upstream-failed` or `failed` | Call once more; if it fails again, report the text. |
| `error` with no `code` | The service did not answer. Call once more; if it fails again, report it. |
