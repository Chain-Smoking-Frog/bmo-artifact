import { Lexer } from "marked";

import type { Token } from "marked";
import type { ArtifactAttachment, ArtifactDocument, ArtifactKind } from "../../shared/types";
import type { Translate } from "bmo-ui/shared/wording";

// How the document screens read what the service answers: a document's kind in the catalogue, its
// category, number and progress, its contents out of its headings, its body drawn under its title without the
// title said again at the body's head, the files its body names and those it does not, and the sounds
// heard at its head.

/** The kind a document's word names in the catalogue; null while the catalogue is unread. */
export function kindOf(kinds: readonly ArtifactKind[], name: string | null | undefined): ArtifactKind | null {
  return kinds.find((kind) => kind.name === name) ?? null;
}

/** The label a document's category is kept under, the filer's own word for the work that made it (`docs/artifact.md`, "Where a person reads it"). */
export const CATEGORY_LABEL = "category";

/** A document's category: its `category` label's word, null where it carries none. */
export function categoryOf(document: Pick<ArtifactDocument, "labels">): string | null {
  const word = document.labels[CATEGORY_LABEL]?.trim() ?? "";

  return word === "" ? null : word;
}

/** The list's narrowing by a category, as `GET /documents` takes it. */
export function categoryFilter(word: string): string {
  return `${CATEGORY_LABEL}:${word}`;
}

/** The four categories the list's filter stands at once, in the order the screens name them, however
 *  few documents carry them. `report` is what a filer marks; the other three are filled from a kept
 *  file's nature where the filer gave none. The words are the store's own: the service fills the same
 *  words from a file's extension (`docs/artifact.md`, "A document's category"). */
export const STANDING_CATEGORIES: readonly string[] = ["report", "presentation", "spreadsheet", "document"];

/** The label naming what a document still lacks, the parts its filer has not yet given it (`docs/artifact.md`, "A document that lacks a part"). */
export const PENDING_LABEL = "pending";

/** What a document still lacks, in its filer's words; null for a document whole. */
export function lacksOf(document: Pick<ArtifactDocument, "labels">): string[] | null {
  const words = (document.labels[PENDING_LABEL] ?? "")
    .split(",")
    .map((word) => word.trim())
    .filter((word) => word !== "");

  return words.length === 0 ? null : words;
}

/** The label a document's instruction is kept under, the words it was asked for with (`docs/artifact.md`, "Where a person reads it"). */
export const INSTRUCTION_LABEL = "query";

/** A document's instruction, null where it carries none. */
export function instructionOf(document: Pick<ArtifactDocument, "labels">): string | null {
  const words = document.labels[INSTRUCTION_LABEL]?.trim() ?? "";

  return words === "" ? null : words;
}

/** A document's labels but its instruction, which its screen offers behind an action of its own. */
export function labelsBesideInstruction(labels: Readonly<Record<string, string>>): Record<string, string> {
  return Object.fromEntries(Object.entries(labels).filter(([name]) => name !== INSTRUCTION_LABEL));
}

/** A document's number as a person reads, says and copies it. */
export function numberText(id: number): string {
  return `#${id}`;
}

/** The site a page is on, without the prefix nobody reads. */
export function hostOf(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return url;
  }
}

/** What a page's thumbnail falls back to when it has no picture. */
export function hostInitial(url: string): string {
  return (hostOf(url).match(/[\p{L}\p{N}]/u)?.[0] ?? "?").toUpperCase();
}

// Every token of a markdown text, the inline ones inside the blocks among them.
function walk(tokens: readonly Token[], visit: (token: Token) => void): void {
  for (const token of tokens) {
    visit(token);

    const inner = (token as { tokens?: Token[] }).tokens;
    const items = (token as { items?: Token[] }).items;

    if (inner !== undefined) walk(inner, visit);
    if (items !== undefined) walk(items, visit);
  }
}

/** One line of a document's table of contents: what it is called, how deep it sits and its mark. */
export interface ContentsEntry {
  slug: string;
  text: string;
  depth: number;
}

/**
 * A markdown body's contents to its kind's depth: its headings counted by rank, the shallowest depth the
 * body writes being its first level, each with the mark its heading is stamped with in the text.
 */
export function contentsOf(markdown: string, depth: number): { entries: ContentsEntry[]; slugs: string[] } {
  const headings: { depth: number; text: string }[] = [];

  walk(new Lexer().lex(markdown), (token) => {
    if (token.type === "heading") headings.push({ depth: (token as { depth: number }).depth, text: (token as { text: string }).text });
  });

  const levels = [...new Set(headings.map((heading) => heading.depth))].sort((a, b) => a - b);
  const slugs = headings.map((_, at) => `section-${at + 1}`);
  const entries = headings
    .map((heading, at) => ({ slug: slugs[at]!, text: heading.text, depth: levels.indexOf(heading.depth) + 1 }))
    .filter((entry) => entry.depth <= depth);

  return { entries, slugs };
}

/**
 * The contents entry of the section being read: the last heading passed, or the nearest one before it that the
 * contents list; the first entry before any is passed, and null for no contents.
 */
export function activeEntry(entries: readonly ContentsEntry[], slugs: readonly string[], passed: string | null): string | null {
  const listed = new Set(entries.map((entry) => entry.slug));
  const behind = passed === null ? [] : slugs.slice(0, slugs.indexOf(passed) + 1);

  return behind.findLast((slug) => listed.has(slug)) ?? entries[0]?.slug ?? null;
}

// The plain words of a heading's inline tokens, every leaf's raw joined and strong and em and code
// unwrapped to what they say, for the comparison `bodyWithoutRepeatedTitle` makes.
function plainWords(tokens: readonly Token[]): string {
  return tokens
    .map((token) => {
      const inner = (token as { tokens?: readonly Token[] }).tokens;

      return inner === undefined ? token.raw : plainWords(inner);
    })
    .join("");
}

/**
 * A markdown body as its screen draws it under the masthead (`docs/artifact.md`, "How a document is drawn"):
 * where the body opens with a heading saying the document's title again, that heading is left out, so the
 * title stands once. The body as filed is never changed by it; one that does not open with the title stands
 * as it is.
 */
export function bodyWithoutRepeatedTitle(markdown: string, title: string): string {
  const called = title.trim();

  if (called === "") return markdown;

  // marked reads a line ending as it is written, so the cut is made in the text with every ending a plain
  // newline, the same reading `sectionsOf` takes (document-reading).
  const source = markdown.replaceAll("\r\n", "\n").replaceAll("\r", "\n");
  const opening = new Lexer().lex(source).find((token) => token.type !== "space");

  if (opening?.type !== "heading") return markdown;

  const said = (opening.tokens === undefined ? opening.text : plainWords(opening.tokens)).trim();

  if (said !== called) return markdown;

  return source.slice(source.indexOf(opening.raw) + opening.raw.length).replace(/^\n+/, "");
}

// Whether a text is a web address, or any address with a scheme, rather than a path.
function isAddress(text: string): boolean {
  try {
    new URL(text);

    return true;
  } catch {
    return false;
  }
}

/**
 * The names a picture's or a link's target may name a kept file by, its percent-encoding undone: the target
 * whole, and where it is a path with no scheme, its last part. A web address names no kept file but by its
 * whole.
 */
export function keptNames(href: string): string[] {
  let target = href;

  try {
    target = decodeURIComponent(href);
  } catch {
    // A target whose percent-encoding does not decode is read as it stands.
  }

  const last = target.slice(target.lastIndexOf("/") + 1);

  return last === target || last === "" || isAddress(target) ? [target] : [target, last];
}

/** The kept file a target names as `keptNames` reads it; the first of two that share a name, null where none is. */
export function keptFile(attachments: readonly ArtifactAttachment[], href: string): ArtifactAttachment | null {
  for (const name of keptNames(href)) {
    const found = attachments.find((one) => one.name === name);

    if (found !== undefined) return found;
  }

  return null;
}

/** Where each file a document keeps is served, for a target that names it as `keptFile` reads one. */
export function fileAddresses(attachments: readonly ArtifactAttachment[], address: (attachment: ArtifactAttachment) => string): (href: string) => string | null {
  return (href) => {
    const file = keptFile(attachments, href);

    return file === null ? null : address(file);
  };
}

// What a file's name says of the language it is in (`docs/artifact.md`, "Attachments"): the name with that
// part taken out, and the language's two-letter code, for a name whose last part before the extension is a
// code some language is known by; null for any other name.
function spokenIn(name: string): { rest: string; language: string } | null {
  const found = /^(.+)-([a-z]{2})(\.[^.]+)$/i.exec(name);

  if (found === null) return null;

  const language = found[2]!.toLowerCase();

  return languageName(language) === null ? null : { rest: `${found[1]}${found[3]}`, language };
}

/** A language's name in its own words, null for a code no language is known by. */
export function languageName(language: string): string | null {
  try {
    return new Intl.DisplayNames([language], { type: "language", fallback: "none" }).of(language) ?? null;
  } catch {
    return null;
  }
}

/** The language a file's name says it is in, named in its own words; null where the name says none. */
export function languageOf(attachment: ArtifactAttachment): string | null {
  const spoken = spokenIn(attachment.name);

  return spoken === null ? null : languageName(spoken.language);
}

/**
 * The sounds heard at a markdown document's head, in the reader's listen band (`docs/artifact.md`, "How a
 * document is drawn"): every sound marked `head`, and beside a head sound whose name carries a language,
 * every sound named as it is in another language, in the order they were kept.
 */
export function headSounds(attachments: readonly ArtifactAttachment[]): ArtifactAttachment[] {
  const sounds = attachments.filter((one) => one.kind === "audio");
  const heads = sounds.filter((one) => one.role === "head");
  const told = new Set(heads.flatMap((one) => spokenIn(one.name)?.rest ?? []));

  return sounds.filter((one) => one.role === "head" || told.has(spokenIn(one.name)?.rest ?? ""));
}

/**
 * The files shown after a markdown document's body (`docs/artifact.md`, "A file in the body"): every file whose
 * address is not among those the body names, but for the sounds heard at its head, in the order they were kept.
 */
export function filesAfterBody(attachments: readonly ArtifactAttachment[], address: (attachment: ArtifactAttachment) => string, named: ReadonlySet<string>): ArtifactAttachment[] {
  const heads = headSounds(attachments);

  return attachments.filter((one) => !heads.includes(one) && !named.has(address(one)));
}

/** How many lines of an attached text its preview shows. */
const PREVIEW_LINES = 40;

/**
 * The start of an attached text as its preview shows it, out of the bytes a ranged read brought. A read
 * cut inside a character loses that character, and a text that goes on past what is shown ends in an
 * ellipsis. The range header says how long the whole file is.
 */
export function textPreview(bytes: Uint8Array, contentRange: string | null): string {
  const total = Number(/\/(\d+)\s*$/.exec(contentRange ?? "")?.[1] ?? bytes.byteLength);
  const decoded = new TextDecoder("utf-8").decode(bytes).replace(/�+$/, "");
  const lines = decoded.split("\n");
  const shown = lines.slice(0, PREVIEW_LINES).join("\n").trimEnd();

  return total > bytes.byteLength || lines.length > PREVIEW_LINES ? `${shown}\n…` : shown;
}

/** A kind's name in the pack's word for it, and as written where the pack has none. */
export function kindName(t: Translate, name: string): string {
  const key = `artifact.kind.${name}`;
  const said = t(key);

  return said === key ? name : said;
}
