import { GlobalRegistrator } from "@happy-dom/global-registrator";
import { afterAll } from "bun:test";

import { CLOSING_MS, endRun } from "./run-end";

// Every test file runs with a document and a window of happy-dom's, so a test of the bundle's code
// that reaches for the page finds one without setting it up itself. The browser lane drives a real
// Chromium through playwright and reads none of this; the screens it stands are taken down here, once, after the
// last file.
GlobalRegistrator.register();

afterAll(endRun, CLOSING_MS);
