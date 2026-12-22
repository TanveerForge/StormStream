import { getSources } from "./sources.js";

export function searchDocs(argOrContext, maybeContext) {
  return getSources(argOrContext, maybeContext);
}
