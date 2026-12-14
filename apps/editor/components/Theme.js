// Shared palette for qmlrs Studio components.
//
// Colours follow Qt Design Studio's dark UI: neutral grey surfaces, a
// #57B9FC accent and dark text on the accent (as used by selected rows in the
// Qt Design Studio welcome screen).  Components accept a `palette` object so
// switching themes only requires replacing the object in one place.  Keep both
// palettes flat and string-only: QML bindings then read values such as
// `palette.panel` directly.

export const dark = {
  background: "#242424",
  panel: "#1c1c1c",
  panelAlt: "#1f1f1f",
  panelRaised: "#2d2d2d",
  editor: "#1e1e1e",
  gutter: "#1b1b1b",
  border: "#343434",
  borderStrong: "#4a4a4a",
  hover: "#303030",
  selection: "#57b9fc",
  selectionText: "#10181d",
  selectionMuted: "#2c4653",
  editorSelection: "#8057b9fc",
  text: "#eef4f9",
  muted: "#a0a8ae",
  faint: "#737c82",
  accent: "#57b9fc",
  accentHover: "#7ac9fd",
  accentText: "#10181d",
  green: "#2cde85",
  yellow: "#efad4c",
  purple: "#b182fe",
  red: "#e34269",
  shadow: "#141414",
  menu: "#333333",
  menuPopup: "#2a2a2a",
  syntaxKeyword: "#45c6d6",
  syntaxString: "#d69545",
  syntaxComment: "#85898d",
  syntaxNumber: "#d69a5c",
  syntaxType: "#ff8080",
  syntaxProperty: "#d6cf9a",
};

export const light = {
  background: "#f0f0f0",
  panel: "#ffffff",
  panelAlt: "#f4f4f4",
  panelRaised: "#ececec",
  editor: "#ffffff",
  gutter: "#f2f2f2",
  border: "#d4d4d4",
  borderStrong: "#b8b8b8",
  hover: "#e7e7e7",
  selection: "#57b9fc",
  selectionText: "#10181d",
  selectionMuted: "#38505c",
  editorSelection: "#8057b9fc",
  text: "#1f2326",
  muted: "#5f676c",
  faint: "#8a9297",
  accent: "#1f8fd9",
  accentHover: "#45a9e8",
  accentText: "#ffffff",
  green: "#1f9d69",
  yellow: "#b5821a",
  purple: "#7f56c5",
  red: "#c9455a",
  shadow: "#c4c4c4",
  menu: "#ececec",
  menuPopup: "#ffffff",
  syntaxKeyword: "#007f8c",
  syntaxString: "#a45b1a",
  syntaxComment: "#8a9297",
  syntaxNumber: "#a45b1a",
  syntaxType: "#c03030",
  syntaxProperty: "#7a5c00",
};

export function palette(darkMode) {
  return darkMode ? dark : light;
}
