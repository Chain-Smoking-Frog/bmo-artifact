# artifact/artifact_share_password

Set, change or take off the password a share link opens with. A reader of a link with a password types it on the
share page before anything of the document opens; a password changed or taken off closes every page opened with the
old one.

## Arguments

- `token` (required): the link's `token`, from `artifact/artifact_share` or `artifact/artifact_shares`.
- `password`: the new password, 4 to 128 characters; null or left out takes the password off.

```
bmo use artifact/artifact_share_password --json '{"token": "<token>", "password": "<password>"}'
```

## Answer

The link: `token`, `url`, `documentId`, `createdAt`, `expiresAt`, `password` (whether one guards it now). The
password itself is never answered; hand it to the reader apart from `url`.

## Refusals

An answer with `isError: true` is a refusal; its text says why.

| Refusal | What to do |
|---|---|
| `bad-request`: `password is 4 to 128 characters` | Pass 4 to 128 characters, or null to take it off. |
| `not-found`: `no live share link has this token` | List the live links with `artifact/artifact_shares` and use a token from there. |
| `forbidden`: `this reader reads document <id> alone` | It is shared with you to read; only its owner sets its link's password. |
| `the session acts for no account and no unit` | Stop: this session cannot reach documents. Report it; do not retry. |
| Text starting `ERROR:` | The tool's deployment is broken. Report the text; do not retry. |
| `bad-request`: `the arguments are not the shape this tool takes` | Fix the argument the text names and call again. |
| `unauthorized` | The deployment's token is wrong. Report it; do not retry. |
| `upstream-failed` or `failed` | Call once more; if it fails again, report the text. |
| `error` with no `code` | The service did not answer. Call once more; if it fails again, report it. |
