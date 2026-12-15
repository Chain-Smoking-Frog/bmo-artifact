// A fenced `figure` block: a picture with places marked on it, written as JSON
// (`docs/artifact.md`, "How a document is drawn").

// The language a fenced block names to be an annotated picture.
const LANGUAGE = "figure";

// One marked place: where it stands as shares of the picture's width and height, and what it says.
export interface Mark {
  x: number;
  y: number;
  label: string;
}

export interface Figure {
  // A kept file's name or a picture's web address.
  image: string;
  caption: string;
  marks: Mark[];
}

export function isFigure(language: string | undefined): boolean {
  return (language ?? "").trim().split(/\s+/)[0]?.toLowerCase() === LANGUAGE;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function isShare(value: unknown): value is number {
  return typeof value === "number" && value >= 0 && value <= 1;
}

function isMark(value: unknown): value is Mark {
  return isRecord(value) && isShare(value["x"]) && isShare(value["y"]) && typeof value["label"] === "string";
}

// The figure a source writes, or null where it writes none: every mark on the picture, each with its words.
export function figureOf(source: string): Figure | null {
  let written: unknown;

  try {
    written = JSON.parse(source);
  } catch {
    return null;
  }

  if (!isRecord(written)) return null;

  const { image, caption = "", marks } = written;

  if (typeof image !== "string" || typeof caption !== "string" || !Array.isArray(marks) || !marks.every(isMark)) return null;

  return { image, caption, marks };
}
