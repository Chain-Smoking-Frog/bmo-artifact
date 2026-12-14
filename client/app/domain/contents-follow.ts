// Which heading of a text the reader has passed, followed as the box it stands in scrolls (`docs/artifact.md`, "Where a
// person reads it"). The headings are read off the page at each scroll, so a text drawn late, drawn again or moved
// into another box is followed as it stands.

// How far under the place a heading is scrolled to it still counts as passed.
const SLACK_PX = 8;

/**
 * Tells `onPassed` the mark of the last heading at or above the top of its scrolling box, null above the first, and
 * the last heading's once the box stands at its end. The returned function stops following.
 */
export function followHeadings(onPassed: (slug: string | null) => void): () => void {
  const scrolled = new Set<Document | Element>();
  let frame = 0;

  function read(target: Document | Element): void {
    const headings = [...target.querySelectorAll<HTMLElement>("[data-heading]")];

    // A box holding no heading, the contents' own among them, says nothing of the text.
    if (headings.length === 0) return;

    const whole = target instanceof Document;
    const box = whole ? target.documentElement : target;
    const top = whole ? 0 : box.getBoundingClientRect().top;
    const ended = box.scrollTop > 0 && box.scrollTop + box.clientHeight >= box.scrollHeight - 1;
    // A heading scrolled to stands its own scroll margin under the top.
    const passed = ended
      ? headings.at(-1)
      : headings.findLast((heading) => heading.getBoundingClientRect().top <= top + (Number.parseFloat(getComputedStyle(heading).scrollMarginTop) || 0) + SLACK_PX);

    onPassed(passed?.dataset["heading"] ?? null);
  }

  function onScroll(event: Event): void {
    scrolled.add(event.target as Document | Element);
    frame ||= requestAnimationFrame(() => {
      frame = 0;
      for (const target of scrolled) read(target);
      scrolled.clear();
    });
  }

  // A scroll does not bubble, so the text's own box is heard on the way down.
  document.addEventListener("scroll", onScroll, { capture: true, passive: true });
  read(document);

  return () => {
    document.removeEventListener("scroll", onScroll, { capture: true });
    cancelAnimationFrame(frame);
  };
}
