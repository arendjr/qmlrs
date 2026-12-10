// ES module imported by jsimport.qml.
// Only exported names are visible through the import alias.

import { palette } from "./curve.js";

export { wave as phase } from "./curve.js";

let visitCount = 0;

export function accent(index) {
  return palette[Math.abs(index) % palette.length];
}

export function describe(count) {
  if (count === 0) {
    return "No interactions yet";
  }
  if (count === 1) {
    return "1 interaction";
  }
  return count + " interactions";
}

export function nextVisit() {
  visitCount += 1;
  return visitCount;
}

export function visits() {
  return visitCount;
}
