// What a console offers a screen it frames in a panel, offered here where a test asks for it by the address.
export default defineNuxtPlugin((nuxtApp) => {
  if (new URLSearchParams(window.location.search).has("framed")) nuxtApp.vueApp.provide("bmo-console-framed", {});
});
