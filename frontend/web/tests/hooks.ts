// What Vite gives the pages and Node lacks, for the tests (`node --import`): the shared strings
// table as `virtual:janus-strings`, read the way `strings-plugin.ts` reads it.

import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { STRINGS } from "../strings-plugin.ts";
import { parseStrings } from "../src/lib/strings.ts";

const ID = "virtual:janus-strings";
const MODULE = "janus:strings";

registerHooks({
  resolve: (specifier, context, next) => (specifier === ID ? { url: MODULE, shortCircuit: true } : next(specifier, context)),
  load: (url, context, next) =>
    url === MODULE ? { format: "module", source: `export default ${JSON.stringify(parseStrings(readFileSync(STRINGS, "utf8")))};`, shortCircuit: true } : next(url, context),
});
