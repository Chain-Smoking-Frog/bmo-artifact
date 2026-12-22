((sounds) => {
  const kept = "attachment:";
  const spent = new Set(["src", "controls", "preload", "autoplay", "crossorigin"]);
  const waiting = "data-archive-waiting";
  const written = new WeakMap();

  const found = (address) => {
    if (address === null || !address.startsWith(kept)) return address === null ? null : { play: address, download: address, name: null };

    let name = address.slice(kept.length);

    try {
      name = decodeURIComponent(name);
    } catch {}

    const file = sounds.files[name];

    return file === undefined ? { play: address, download: address, name } : { ...file, name };
  };

  const audioOf = (element) => (element.localName === "audio" ? element : element.localName === "source" ? element.closest("audio") : null);
  const addressOf = (audio) => audio.getAttribute("src") ?? audio.querySelector("source[src]")?.getAttribute("src") ?? null;

  // Takes the address off an element, so nothing is asked for it until its player stands.
  const point = (audio) => {
    let held = written.get(audio);

    if (held === undefined) {
      held = { sound: null, autoplay: false, controls: audio.hasAttribute("controls") };
      written.set(audio, held);
      audio.setAttribute(waiting, "");
      audio.controls = true;
    }

    const own = audio.getAttribute("src");

    // A source parsed after the first was taken off never takes its place.
    held.sound = own !== null ? found(own) : (held.sound ?? found(addressOf(audio)));
    held.autoplay ||= audio.hasAttribute("autoplay");
    audio.removeAttribute("autoplay");

    const sources = audio.querySelectorAll("source");

    if (!audio.hasAttribute("src") && sources.length === 0) return held;

    audio.removeAttribute("src");
    for (const source of sources) source.remove();
    audio.load();

    return held;
  };

  const pointing = new MutationObserver((changes) => {
    for (const change of changes) {
      for (const node of change.addedNodes) {
        const audio = node instanceof Element ? audioOf(node) : null;

        if (audio !== null) point(audio);
      }
    }
  });

  pointing.observe(document.documentElement, { childList: true, subtree: true });

  // Where no player can stand, the element stays the browser's own at the address it was handed.
  const restore = (audio) => {
    const held = point(audio);

    audio.removeAttribute(waiting);
    if (!held.controls) audio.removeAttribute("controls");
    if (held.autoplay) audio.autoplay = true;
    if (held.sound !== null) audio.src = held.sound.play;
  };

  document.addEventListener("DOMContentLoaded", () => {
    pointing.disconnect();

    const player = window.BmoAudioPlayer;
    const audios = [...document.querySelectorAll("audio")];

    if (player === undefined) {
      audios.forEach(restore);

      return;
    }

    player.define({ words: sounds.words, locale: sounds.locale });

    const players = new WeakMap();

    const stand = (audio) => {
      let element = players.get(audio);

      if (element !== undefined) return element;

      const { sound } = point(audio);

      element = document.createElement(player.AUDIO_PLAYER_TAG);
      players.set(audio, element);
      near.unobserve(audio);

      for (const { name, value } of [...audio.attributes]) {
        if (!spent.has(name) && name !== waiting) element.setAttribute(name, value);
      }

      if (sound !== null) {
        element.setAttribute("src", sound.play);
        element.setAttribute("download", sound.download);
      }

      const named = audio.getAttribute("title") ?? sound?.name ?? null;

      if (named !== null) element.setAttribute("name", named);
      if (sounds.scheme !== null) element.setAttribute("scheme", sounds.scheme);

      // A script of the page's that still holds the element moves its player.
      audio.play = () => element.play();
      audio.pause = () => element.pause();
      audio.replaceWith(element);

      return element;
    };

    // Each player is a small app of its own, so one stands only as its place comes near the screen. The root
    // is named, since a sandboxed frame ignores the margin of an unnamed one.
    const near = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) stand(entry.target);
        }
      },
      { root: document, rootMargin: "100%" }
    );

    for (const audio of audios) {
      point(audio);
      // Stood inside the call, so a press that asked for the sound still counts for the player's.
      audio.play = () => stand(audio).play();
      near.observe(audio);
    }
  });
})
