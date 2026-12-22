import { onBeforeUnmount, ref, shallowRef, watch } from "vue";

import { footnoteJumps } from "./footnote-jumps";
import { backMarkAt, citeId, entryId, markAt, sourceOf } from "./footnotes";

import type { Ref } from "vue";
import type { MarkSource } from "./footnotes";

// The source a footnote mark cites, brought forward over the mark in a popover or in a dialog, and the jumps
// between a mark and its entry, in the text `shown` holds (docs/artifact.md, "How a document is drawn").

export function useMarkSource(shown: Readonly<Ref<HTMLElement | null>>) {
  // A footnote mark brings its source forward in a popover over it, above where there is room. A pointer
  // resting on the mark opens it and it stays while the pointer is on the mark or in the popover; a press
  // opens it without following the mark's link. A finger has no pointer to rest, so a tap opens the source in a
  // dialog centred on the screen instead, and follows no link either: the text never moves under the reader.
  const SOURCE_PLACE = {
    side: "top",
    sideOffset: 4,
    collisionPadding: 8,
    // Brought up by the pointer, it takes no focus, and gives none back to a trigger it does not have; brought
    // up by a key, the focus goes into it and comes back to the mark.
    onOpenAutoFocus: (event: Event) => {
      if (!openedByKey) event.preventDefault();
    },
    onCloseAutoFocus: (event: Event) => {
      event.preventDefault();

      if (openedByKey) sourceMark.value?.focus({ preventScroll: true });
    }
  } as const;

  // How long a pointer rests on a mark before its source comes up, and how long the source stays once the
  // pointer has left both, so a pointer crossing the gap between the two never loses it.
  const HOVER_OPEN_MS = 100;
  const HOVER_CLOSE_MS = 200;

  const sourceOpen = ref(false);
  const dialogOpen = ref(false);
  const sourceMark = shallowRef<HTMLAnchorElement | null>(null);
  const source = shallowRef<MarkSource | null>(null);
  let openedByKey = false;
  let hoverTimer: ReturnType<typeof setTimeout> | undefined;

  function stopHoverTimer(): void {
    clearTimeout(hoverTimer);
    hoverTimer = undefined;
  }

  // The source of a mark brought forward, over the mark or in the dialog; a mark whose text carries no entry for it
  // opens nothing.
  function showSource(mark: HTMLAnchorElement, byKey: boolean, inDialog = false): void {
    const name = mark.dataset["mark"] ?? "";
    const found = shown.value === null ? null : sourceOf(shown.value, name, mark.textContent?.trim() ?? name);

    stopHoverTimer();

    if (found === null) return;

    openedByKey = byKey;
    sourceMark.value = mark;
    source.value = found;

    if (inDialog) {
      sourceOpen.value = false;
      dialogOpen.value = true;
    } else {
      sourceOpen.value = true;
    }
  }

  function closeSource(): void {
    stopHoverTimer();
    sourceOpen.value = false;
  }

  function hovering(event: PointerEvent): boolean {
    return event.pointerType === "mouse" || event.pointerType === "pen";
  }

  function onPointerOver(event: PointerEvent): void {
    const mark = shown.value === null || !hovering(event) ? null : markAt(event.target, shown.value);

    if (mark === null) return;

    stopHoverTimer();

    if (sourceOpen.value && sourceMark.value === mark) return;

    hoverTimer = setTimeout(() => showSource(mark, false), HOVER_OPEN_MS);
  }

  function onPointerOut(event: PointerEvent): void {
    const mark = shown.value === null || !hovering(event) ? null : markAt(event.target, shown.value);

    if (mark === null || (event.relatedTarget instanceof Node && mark.contains(event.relatedTarget))) return;

    leaveSource(event);
  }

  function holdSource(): void {
    stopHoverTimer();
  }

  function leaveSource(event: PointerEvent): void {
    if (!hovering(event)) return;

    stopHoverTimer();

    if (sourceOpen.value && !openedByKey) hoverTimer = setTimeout(closeSource, HOVER_CLOSE_MS);
  }

  // A press on a footnote mark, told from any other. A tap opens the mark's source in the dialog, and a key opens it
  // over the mark. A click scrolls the text to the mark's entry, as a press on an entry's mark scrolls it back to the
  // mark's first place, each a jump the back gesture takes back (domain/footnote-jumps). None of them follows the
  // mark's link, so the address never changes.
  const jumps = footnoteJumps();

  // The place a mark leads to, if the text holds it, jumped to from the mark pressed.
  function bringForward(place: HTMLElement | null, from: HTMLElement): void {
    if (place !== null) jumps.jump(place, from);
  }

  function pressMark(event: MouseEvent): boolean {
    const root = shown.value;
    const mark = root === null ? null : markAt(event.target, root);

    if (mark !== null) {
      event.preventDefault();

      const touched = (event as PointerEvent).pointerType === "touch";

      if (touched || event.detail === 0) {
        showSource(mark, event.detail === 0, touched);

        return true;
      }

      closeSource();
      bringForward(root!.querySelector<HTMLElement>(`#${CSS.escape(entryId(mark.dataset["mark"] ?? ""))}`), mark);

      return true;
    }

    const back = root === null ? null : backMarkAt(event.target, root);

    if (back !== null) {
      event.preventDefault();

      bringForward(root!.querySelector<HTMLElement>(`#${CSS.escape(citeId(back.dataset["markBack"] ?? ""))}`), back);

      return true;
    }

    return false;
  }

  // A press outside the popover puts it away, but a press on the mark it stands over is the mark's own, and
  // so is the focus that press gives the mark. The library asks on the pressed element, on the way down.
  const OUTSIDE = ["dismissableLayer.pointerDownOutside", "dismissableLayer.focusOutside"];

  function keepForMark(event: Event): void {
    const detail = (event as CustomEvent<{ originalEvent: Event }>).detail;
    const target = detail?.originalEvent?.target ?? event.target;

    if (sourceMark.value !== null && target instanceof Node && sourceMark.value.contains(target)) event.preventDefault();
  }

  watch(shown, (element, before) => {
    for (const name of OUTSIDE) {
      before?.removeEventListener(name, keepForMark, true);
      element?.addEventListener(name, keepForMark, true);
    }
  });

  onBeforeUnmount(() => {
    stopHoverTimer();
    jumps.giveUp();
  });

  return { SOURCE_PLACE, sourceOpen, dialogOpen, sourceMark, source, closeSource, holdSource, leaveSource, onPointerOver, onPointerOut, pressMark };
}
