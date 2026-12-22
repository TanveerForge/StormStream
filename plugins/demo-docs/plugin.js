import { getSources } from "./sources.js";
import { searchDocs } from "./search.js";

export const plugin = {
  home(context) {
    return getSources(null, context);
  },
  search: searchDocs,
  sources: getSources,
  test() {
    return "demo-docs-ok";
  },
};
