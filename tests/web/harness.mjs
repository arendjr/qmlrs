// Headless browser harness for qmlrs web bundles.
//
// Usage: node tests/web/harness.mjs <bundle-dir> <mode>
//
// Provides a tiny DOM implementation, loads the generated runtime and project,
// then asserts bindings, layout, custom signals and animations.

import { pathToFileURL } from "node:url";
import { resolve } from "node:path";

const bundleDir = resolve(process.argv[2] || "dist");
const mode = process.argv[3] || "smoke";

let fakeNow = 0;
const rafCallbacks = [];

class ClassList {
  constructor(element) {
    this.element = element;
    this.set = new Set();
  }
  add(...names) {
    for (const name of names) this.set.add(name);
    this.element.className = [...this.set].join(" ");
  }
  contains(name) {
    return this.set.has(name);
  }
}

class Element {
  constructor(tag) {
    this.tagName = tag.toUpperCase();
    this.style = {};
    this.dataset = {};
    this.children = [];
    this.parentNode = null;
    this.listeners = new Map();
    this.attributes = new Map();
    this.className = "";
    this.classList = new ClassList(this);
    this.textContent = "";
    this.value = "";
    this.readOnly = false;
    this.placeholder = "";
    this.type = "";
    this.naturalWidth = 0;
    this.naturalHeight = 0;
    this.contentWindow = null;
    this.contentDocument = null;
  }
  get src() {
    return this.attributes.get("src") ?? "";
  }
  set src(value) {
    this.attributes.set("src", String(value));
  }
  get srcdoc() {
    return this.attributes.get("srcdoc") ?? "";
  }
  set srcdoc(value) {
    this.attributes.set("srcdoc", String(value));
  }
  appendChild(child) {
    child.parentNode = this;
    this.children.push(child);
    return child;
  }
  removeChild(child) {
    const index = this.children.indexOf(child);
    if (index >= 0) this.children.splice(index, 1);
    child.parentNode = null;
    return child;
  }
  addEventListener(type, listener) {
    const list = this.listeners.get(type) || [];
    list.push(listener);
    this.listeners.set(type, list);
  }
  removeEventListener(type, listener) {
    const list = this.listeners.get(type) || [];
    this.listeners.set(
      type,
      list.filter((candidate) => candidate !== listener),
    );
  }
  dispatch(type, event = {}) {
    const eventObject = {
      type,
      pointerId: 1,
      clientX: 0,
      clientY: 0,
      button: 0,
      buttons: 1,
      deltaY: 0,
      key: "",
      ctrlKey: false,
      shiftKey: false,
      altKey: false,
      metaKey: false,
      repeat: false,
      preventDefault() {},
      stopPropagation() {},
      ...event,
    };
    for (const listener of this.listeners.get(type) || []) listener(eventObject);
  }
  setAttribute(name, value) {
    this.attributes.set(name, String(value));
  }
  getAttribute(name) {
    return this.attributes.get(name) ?? null;
  }
  removeAttribute(name) {
    this.attributes.delete(name);
  }
  setPointerCapture() {}
  getBoundingClientRect() {
    const parse = (value) => parseFloat(value) || 0;
    return {
      left: parse(this.style.left),
      top: parse(this.style.top),
      width: parse(this.style.width),
      height: parse(this.style.height),
    };
  }
  getContext() {
    return {
      font: "16px sans-serif",
      measureText: (value) => ({ width: String(value).length * 8 }),
    };
  }
}

const documentRoot = new Element("div");
documentRoot.id = "qmlrs-root";
const documentHead = new Element("head");
const documentListeners = new Map();
const documentStub = {
  title: "",
  head: documentHead,
  querySelector(selector) {
    if (selector === 'link[rel~="icon"]') {
      return (
        documentHead.children.find(
          (child) =>
            child.tagName === "LINK" &&
            String(child.getAttribute("rel") || "")
              .split(/\s+/)
              .includes("icon"),
        ) || null
      );
    }
    return null;
  },
  getElementById(id) {
    return id === "qmlrs-root" ? documentRoot : null;
  },
  createElement(tag) {
    return new Element(tag);
  },
  addEventListener(type, listener) {
    const list = documentListeners.get(type) || [];
    list.push(listener);
    documentListeners.set(type, list);
  },
  removeEventListener(type, listener) {
    const list = documentListeners.get(type) || [];
    documentListeners.set(
      type,
      list.filter((candidate) => candidate !== listener),
    );
  },
  dispatch(type, event = {}) {
    const eventObject = {
      type,
      key: "",
      ctrlKey: false,
      shiftKey: false,
      altKey: false,
      metaKey: false,
      repeat: false,
      preventDefault() {},
      stopPropagation() {},
      ...event,
    };
    for (const listener of documentListeners.get(type) || []) listener(eventObject);
  },
};

globalThis.document = documentStub;
globalThis.performance = { now: () => fakeNow };
globalThis.requestAnimationFrame = (callback) => {
  rafCallbacks.push(callback);
  return rafCallbacks.length;
};
globalThis.cancelAnimationFrame = () => {};

// Bundle resources (including `app.wasm`) are read from the output directory.
globalThis.fetch = async (url) => {
  const fs = await import("node:fs/promises");
  const data = await fs.readFile(new URL(url));
  return {
    arrayBuffer: async () => data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength),
  };
};

const runtimeErrors = [];
const originalConsoleError = console.error.bind(console);
console.error = (...args) => {
  runtimeErrors.push(args.map(String).join(" "));
  originalConsoleError(...args);
};

function tick(milliseconds) {
  fakeNow = milliseconds;
  const callbacks = rafCallbacks.splice(0);
  for (const callback of callbacks) callback(fakeNow);
}

function walk(element, visit) {
  visit(element);
  for (const child of element.children) walk(child, visit);
}

function collect(predicate) {
  const found = [];
  walk(documentRoot, (element) => {
    if (predicate(element)) found.push(element);
  });
  return found;
}

function findText(value) {
  return collect((element) => element.textContent === value)[0] || null;
}

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

await import(pathToFileURL(resolve(bundleDir, "qmlrs-runtime.js")).href);
await import(pathToFileURL(resolve(bundleDir, "project.js")).href);

const Qml = globalThis.QmlRs;
Qml.flush();

if (mode === "anchors") {
  Qml.flush();
  const second = Qml.findById("second").__qmlNode;
  const third = Qml.findById("third").__qmlNode;
  console.log(
    JSON.stringify({ x: second.geom.x, y: second.geom.y, x3: third.geom.x, y3: third.geom.y }),
  );
  process.exit(0);
}

if (mode === "custom") {
  Qml.flush();
  if (runtimeErrors.length) {
    throw new Error(`runtime errors:\n${runtimeErrors.join("\n")}`);
  }
  assert(findText("count=2"), "custom component did not materialise its tree");
  const badge = Qml.findById("badge");
  assert(badge, "custom component instance id is missing");
  badge.__qmlNode.set("count", 9);
  Qml.flush();
  assert(findText("count=9"), "custom component did not rebuild after a property change");
  assert(!findText("count=2"), "stale custom component tree is still rendered");
  console.log("ok");
  process.exit(0);
}

if (mode === "smoke") {
  Qml.flush();
  if (runtimeErrors.length) {
    throw new Error(`runtime errors:\n${runtimeErrors.join("\n")}`);
  }
  console.log("ok");
  process.exit(0);
}

if (mode === "favicon") {
  Qml.flush();
  if (runtimeErrors.length) {
    throw new Error(`runtime errors:\n${runtimeErrors.join("\n")}`);
  }
  const link = documentStub.querySelector('link[rel~="icon"]');
  console.log(JSON.stringify({ href: link ? link.getAttribute("href") : null }));
  process.exit(0);
}

if (mode === "controls") {
  Qml.flush();
  if (runtimeErrors.length) {
    throw new Error(`runtime errors:\n${runtimeErrors.join("\n")}`);
  }
  assert(
    globalThis.Qt.PointingHandCursor === 13 &&
      globalThis.Qt.ArrowCursor === 0 &&
      globalThis.Qt.IBeamCursor === 4,
    "Qt cursor shape constants are missing",
  );
  assert(findText("Hello Controls"), "Label text missing");
  assert(findText("Run"), "Button text missing");
  assert(findText("Enable"), "CheckBox text missing");
  const page = Qml.findById("page").__qmlNode;
  const button = Qml.findById("button").__qmlNode;
  assert(
    button.geom.width >= 80 && button.geom.height >= 32,
    `button implicit size wrong: ${button.geom.width}x${button.geom.height}`,
  );
  const buttonMouse = button.children.find((child) => child.type === "MouseArea");
  assert(buttonMouse && buttonMouse.element, "Button MouseArea missing");
  buttonMouse.element.dispatch("pointerdown");
  buttonMouse.element.dispatch("pointerup");
  Qml.flush();
  assert(page.props.clicks === 1, `Button click did not fire: ${page.props.clicks}`);

  const check = Qml.findById("check").__qmlNode;
  const checkMouse = check.children.find((child) => child.type === "MouseArea");
  assert(checkMouse && checkMouse.element, "CheckBox MouseArea missing");
  checkMouse.element.dispatch("pointerdown");
  checkMouse.element.dispatch("pointerup");
  Qml.flush();
  assert(check.props.checked === true, "CheckBox did not toggle");
  assert(page.props.checked === true, "CheckBox toggled signal did not fire");

  const field = Qml.findById("field").__qmlNode;
  const input = collect((element) => element.tagName === "INPUT")[0];
  assert(input, "TextField input missing");
  input.value = "Ada";
  input.dispatch("input");
  Qml.flush();
  assert(field.props.text === "Ada", `TextField text did not sync: ${field.props.text}`);
  input.dispatch("keydown", { key: "Enter" });
  Qml.flush();
  assert(
    page.props.accepted === "Ada",
    `TextField accepted signal missing: ${page.props.accepted}`,
  );

  const radioA = Qml.findById("radioA").__qmlNode;
  const radioB = Qml.findById("radioB").__qmlNode;
  assert(radioA.props.checked === true, "first RadioButton should start checked");
  const radioBMouse = radioB.children.find((child) => child.type === "MouseArea");
  assert(radioBMouse && radioBMouse.element, "RadioButton MouseArea missing");
  radioBMouse.element.dispatch("pointerdown");
  radioBMouse.element.dispatch("pointerup");
  Qml.flush();
  assert(radioB.props.checked === true, "RadioButton did not become checked");
  assert(radioA.props.checked === false, "RadioButton did not uncheck its sibling");
  assert(page.props.choice === "two", `RadioButton toggled signal missing: ${page.props.choice}`);

  const flagSwitch = Qml.findById("flagSwitch").__qmlNode;
  const switchMouse = flagSwitch.children.find((child) => child.type === "MouseArea");
  assert(switchMouse && switchMouse.element, "Switch MouseArea missing");
  switchMouse.element.dispatch("pointerdown");
  switchMouse.element.dispatch("pointerup");
  Qml.flush();
  assert(flagSwitch.props.checked === true, "Switch did not toggle");
  assert(page.props.flag === true, "Switch toggled signal missing");

  const slider = Qml.findById("slider").__qmlNode;
  const sliderMouse = slider.children.find((child) => child.type === "MouseArea");
  assert(sliderMouse && sliderMouse.element, "Slider MouseArea missing");
  const rect = sliderMouse.element.getBoundingClientRect();
  const centerY = rect.top + rect.height / 2;
  sliderMouse.element.dispatch("pointerdown", {
    clientX: rect.left + rect.width / 2,
    clientY: centerY,
  });
  sliderMouse.element.dispatch("pointermove", {
    clientX: rect.left + rect.width / 4,
    clientY: centerY,
  });
  sliderMouse.element.dispatch("pointerup", {
    clientX: rect.left + rect.width / 4,
    clientY: centerY,
  });
  Qml.flush();
  assert(slider.props.value === 20, `Slider drag did not snap: ${slider.props.value}`);
  const progress = Qml.findById("progress").__qmlNode;
  assert(
    progress.props.value === slider.props.value,
    `ProgressBar did not follow slider: ${progress.props.value}`,
  );

  const tool = Qml.findById("tool").__qmlNode;
  const toolMouse = tool.children.find((child) => child.type === "MouseArea");
  assert(toolMouse && toolMouse.element, "ToolButton MouseArea missing");
  toolMouse.element.dispatch("pointerdown");
  toolMouse.element.dispatch("pointerup");
  const round = Qml.findById("round").__qmlNode;
  const roundMouse = round.children.find((child) => child.type === "MouseArea");
  assert(roundMouse && roundMouse.element, "RoundButton MouseArea missing");
  roundMouse.element.dispatch("pointerdown");
  roundMouse.element.dispatch("pointerup");
  Qml.flush();
  assert(page.props.toolClicks === 1, `ToolButton click missing: ${page.props.toolClicks}`);
  assert(page.props.roundClicks === 1, `RoundButton click missing: ${page.props.roundClicks}`);
  assert(round.props.checked === true, "RoundButton did not toggle");

  const area = Qml.findById("area").__qmlNode;
  const textEdit = area.children.find((child) => child.type === "TextEdit");
  assert(textEdit && textEdit.element, "TextArea TextEdit missing");
  const textarea = textEdit.element.children.find((child) => child.tagName === "TEXTAREA");
  assert(textarea, "TextArea textarea missing");
  textarea.value = "hello";
  textarea.dispatch("input");
  Qml.flush();
  assert(area.props.text === "hello", `TextArea text did not sync: ${area.props.text}`);

  const scroll = Qml.findById("scroll").__qmlNode;
  assert(
    Number(scroll.props.size) === 0.5 && Number(scroll.props.position) === 0.25,
    "ScrollBar state wrong",
  );

  const tabs = Qml.findById("tabs").__qmlNode;
  const tab1 = Qml.findById("tab1").__qmlNode;
  const tab2 = Qml.findById("tab2").__qmlNode;
  assert(tabs.props.count === 2, `TabBar count wrong: ${tabs.props.count}`);
  const tab2Mouse = tab2.children.find((child) => child.type === "MouseArea");
  assert(tab2Mouse && tab2Mouse.element, "TabButton MouseArea missing");
  tab2Mouse.element.dispatch("pointerdown");
  tab2Mouse.element.dispatch("pointerup");
  Qml.flush();
  assert(tabs.props.currentIndex === 1, `TabBar did not select tab: ${tabs.props.currentIndex}`);
  assert(
    tab1.props.checked === false && tab2.props.checked === true,
    "TabButton check state wrong",
  );

  const menuItem = Qml.findById("menuItem").__qmlNode;
  menuItem.emit("triggered");
  Qml.flush();
  assert(
    page.props.menuAction === "ran",
    `MenuItem triggered signal missing: ${page.props.menuAction}`,
  );

  const dialog = Qml.findById("dialog").__qmlNode;
  assert(dialog.props.visible !== true, "Dialog started visible");
  dialog.proxy.open();
  Qml.flush();
  assert(dialog.props.visible === true, "Dialog did not open");
  dialog.proxy.accept();
  Qml.flush();
  assert(dialog.props.visible === false, "Dialog did not close on accept");
  assert(page.props.dialogAccepted === "accepted", "Dialog accepted signal missing");
  console.log("ok");
  process.exit(0);
}

if (mode === "editor-panels") {
  Qml.flush();
  const windowNode = Qml.findById("window");
  assert(windowNode, "editor window id is missing");
  windowNode.interactionExpanded = true;
  windowNode.motionExpanded = true;
  Qml.flush();
  tick(fakeNow + 300);
  Qml.flush();

  const flick = Qml.findById("libraryFlick");
  assert(flick, "library flickable id is missing");
  const flickNode = flick.__qmlNode;
  assert(
    Number(flickNode.props.contentHeight) > flickNode.geom.height,
    `library content did not overflow: ${flickNode.props.contentHeight} <= ${flickNode.geom.height}`,
  );

  // The scrollbar fades in while the flickable's host is hovered.
  const indicator = Qml.findById("libraryScrollIndicator");
  assert(indicator, "library scroll indicator is missing");
  assert(Number(indicator.opacity) < 0.1, `scroll indicator started at ${indicator.opacity}`);
  const hoverArea = Qml.findById("libraryHover");
  assert(hoverArea, "library hover area is missing");
  const host = hoverArea.__qmlNode.parent.element;
  assert(host, "library hover area has no host element");
  host.dispatch("pointerenter");
  Qml.flush();
  tick(fakeNow + 250);
  Qml.flush();
  assert(Number(indicator.opacity) > 0.9, `scroll indicator did not fade in: ${indicator.opacity}`);
  host.dispatch("pointerleave");
  Qml.flush();
  tick(fakeNow + 500);
  Qml.flush();
  assert(
    Number(indicator.opacity) < 0.1,
    `scroll indicator did not fade out: ${indicator.opacity}`,
  );

  flickNode.element.dispatch("wheel", { deltaY: 120 });
  Qml.flush();
  assert(
    Number(flickNode.props.contentY) > 0,
    `library wheel did not scroll: ${flickNode.props.contentY}`,
  );

  const menuLabels = {
    new: "New",
    open: "Open…",
    save: "Save",
    saveAs: "Save As…",
    quit: "Quit",
    design: "Design Mode",
    code: "Code Mode",
    fps: "Show FPS Counter",
    theme: "Light Theme",
    resetLayout: "Reset Panel Layout",
    about: "About qmlrs Studio",
  };
  function findMenuEntry(node, action) {
    const label = menuLabels[action] || action;
    if (node.props && node.props.text === label && "checkable" in node.props) return node;
    for (const child of [...(node.children || []), ...(node.generated || [])]) {
      const found = findMenuEntry(child, action);
      if (found) return found;
    }
    return null;
  }

  // Menu bar commands drive the same actions as the toolbar.
  windowNode.openMenu = "file";
  Qml.flush();
  const fileMenu = Qml.findById("fileMenu");
  assert(fileMenu && fileMenu.visible === true, "File menu did not open");
  const newEntry = findMenuEntry(fileMenu.__qmlNode, "new");
  assert(newEntry, "New menu entry is missing");
  newEntry.emit("triggered");
  Qml.flush();
  assert(windowNode.filePath === "Untitled.qml", `menu action did not run: ${windowNode.filePath}`);
  assert(windowNode.openMenu === "", "menu did not close after a command");

  // Keyboard shortcuts mirror the menu commands.
  documentStub.dispatch("keydown", { key: "n", ctrlKey: true });
  Qml.flush();
  assert(windowNode.filePath === "Untitled.qml", "Ctrl+N did not start a new file");
  documentStub.dispatch("keydown", { key: "2", ctrlKey: true });
  Qml.flush();
  assert(windowNode.viewMode === "code", `Ctrl+2 did not switch to code: ${windowNode.viewMode}`);
  documentStub.dispatch("keydown", { key: "1", ctrlKey: true });
  Qml.flush();
  assert(
    windowNode.viewMode === "design",
    `Ctrl+1 did not switch back to design: ${windowNode.viewMode}`,
  );
  const fpsBefore = windowNode.showFps;
  documentStub.dispatch("keydown", { key: "F", ctrlKey: true, shiftKey: true });
  Qml.flush();
  assert(
    windowNode.showFps === !fpsBefore,
    `Ctrl+Shift+F did not toggle the FPS counter: ${windowNode.showFps}`,
  );
  documentStub.dispatch("keydown", { key: "F", ctrlKey: true, shiftKey: true });
  Qml.flush();

  windowNode.openMenu = "view";
  Qml.flush();
  const viewMenu = Qml.findById("viewMenu").__qmlNode;
  const designEntry = findMenuEntry(viewMenu, "design");
  assert(designEntry && designEntry.props.checked === true, "Design check mark missing");
  const codeEntry = findMenuEntry(viewMenu, "code");
  assert(codeEntry && codeEntry.props.checked === false, "Code check mark was set");
  codeEntry.emit("triggered");
  Qml.flush();
  assert(windowNode.viewMode === "code", `View menu did not switch mode: ${windowNode.viewMode}`);
  windowNode.viewMode = "design";
  Qml.flush();

  windowNode.openMenu = "help";
  Qml.flush();
  const helpMenu = Qml.findById("helpMenu");
  const aboutEntry = findMenuEntry(helpMenu.__qmlNode, "about");
  assert(aboutEntry, "About menu entry is missing");
  aboutEntry.emit("triggered");
  Qml.flush();
  assert(windowNode.aboutOpen === true, "About dialog did not open");
  windowNode.aboutOpen = false;
  Qml.flush();

  const divider = Qml.findById("leftDivider");
  assert(divider, "left divider id is missing");
  const dividerNode = divider.__qmlNode;
  const before = Number(windowNode.leftPanelWidth);
  dividerNode.element.dispatch("pointerdown", { clientX: 100, clientY: 300 });
  Qml.flush();
  assert(windowNode.resizing === true, "pressing a divider did not start resizing");
  dividerNode.element.dispatch("pointermove", { clientX: 140, clientY: 300 });
  Qml.flush();
  const after = Number(windowNode.leftPanelWidth);
  assert(after > before + 20, `divider did not resize the left column: ${before} -> ${after}`);
  dividerNode.element.dispatch("pointerup", { clientX: 140, clientY: 300 });
  Qml.flush();
  assert(windowNode.resizing === false, "releasing a divider did not stop resizing");

  // Quit is available from the File menu and via Ctrl+Q.
  windowNode.openMenu = "file";
  Qml.flush();
  const quitFileMenu = Qml.findById("fileMenu");
  const quitEntry = findMenuEntry(quitFileMenu.__qmlNode, "quit");
  assert(quitEntry, "Quit menu entry is missing");
  quitEntry.emit("triggered");
  Qml.flush();
  assert(Qml.quitRequested === true, "Quit menu entry did not request quit");
  Qml.quitRequested = false;
  documentStub.dispatch("keydown", { key: "q", ctrlKey: true });
  Qml.flush();
  assert(Qml.quitRequested === true, "Ctrl+Q did not request quit");
  if (runtimeErrors.length) {
    throw new Error(`runtime errors:\n${runtimeErrors.join("\n")}`);
  }
  console.log(JSON.stringify({ contentY: Number(flickNode.props.contentY), width: after }));
  process.exit(0);
}

if (mode === "editor-highlight") {
  Qml.flush();
  const input = Qml.findById("input");
  assert(input, "editor text input is missing");
  input.text = "import QtQuick 2.15\n// note\nRectangle { width: 40 }\n";
  Qml.flush();
  const highlighted = collect(
    (element) =>
      typeof element.innerHTML === "string" && element.innerHTML.includes('<span style="color:'),
  );
  assert(highlighted.length > 0, "application syntax overlay did not render rich text");
  const overlay = highlighted[0].parentNode;
  assert(
    overlay && overlay.style.pointerEvents === "none",
    "custom component overlay must not intercept text input events",
  );

  // The code editor scrolls through the QtQuick Flickable and keeps syntax
  // highlighting alive for lines scrolled into view.
  const windowNode = Qml.findById("window");
  assert(windowNode, "editor window id is missing");
  windowNode.viewMode = "code";
  Qml.flush();
  const flick = Qml.findById("flick");
  assert(flick, "code editor flickable is missing");
  const flickNode = flick.__qmlNode;
  const lines = ["import QtQuick 2.15"];
  for (let index = 0; index < 160; index += 1) {
    lines.push(`    property int value${index}: ${index}`);
  }
  lines.push("    // tailMarker");
  input.text = lines.join("\n");
  Qml.flush();
  assert(
    Number(flickNode.props.contentHeight) > flickNode.geom.height,
    `code editor did not overflow: ${flickNode.props.contentHeight} <= ${flickNode.geom.height}`,
  );
  flickNode.element.dispatch("wheel", { deltaY: 100000 });
  Qml.flush();
  assert(
    Number(flickNode.props.contentY) > 0,
    `code editor wheel did not scroll: ${flickNode.props.contentY}`,
  );
  const tail = collect(
    (element) =>
      typeof element.innerHTML === "string" &&
      element.innerHTML.includes('<span style="color:') &&
      element.innerHTML.includes("tailMarker"),
  );
  assert(tail.length > 0, "scrolled syntax overlay did not highlight the end of the document");
  if (runtimeErrors.length) {
    throw new Error(`runtime errors:\n${runtimeErrors.join("\n")}`);
  }
  console.log("ok");
  process.exit(0);
}

if (mode === "flickable") {
  Qml.flush();
  const flick = Qml.findById("flick");
  assert(flick, "flickable id is missing");
  const node = flick.__qmlNode;
  assert(
    Number(node.props.contentHeight) > node.geom.height,
    `flickable content did not overflow: ${node.props.contentHeight} <= ${node.geom.height}`,
  );
  const first = Qml.findById("first").__qmlNode;
  const before = first.geom.y;
  node.element.dispatch("wheel", { deltaY: 60 });
  Qml.flush();
  assert(
    Math.abs(Number(node.props.contentY) - 60) < 0.01,
    `wheel did not scroll the flickable: ${node.props.contentY}`,
  );
  assert(
    Math.abs(first.geom.y - (before - 60)) < 0.01,
    `flickable children did not move: ${first.geom.y} vs ${before}`,
  );
  node.element.dispatch("wheel", { deltaY: 100000 });
  Qml.flush();
  const max = Number(node.props.contentHeight) - node.geom.height;
  assert(
    Math.abs(Number(node.props.contentY) - max) < 0.01,
    `flickable wheel did not clamp: ${node.props.contentY} != ${max}`,
  );
  if (runtimeErrors.length) {
    throw new Error(`runtime errors:\n${runtimeErrors.join("\n")}`);
  }
  console.log(JSON.stringify({ contentY: Number(node.props.contentY), max }));
  process.exit(0);
}

if (mode === "counter") {
  const windowNode = Qml.findById("window");
  assert(windowNode, "window id was not registered");
  assert(windowNode.count === 0, `initial count was ${windowNode.count}`);
  assert(findText("Ready when you are"), "initial binding did not render");
  assert(findText("0"), "count text did not render");

  const mouseAreas = collect((element) => element.dataset.qmlrsType === "MouseArea");
  assert(mouseAreas.length === 3, `expected 3 MouseAreas, found ${mouseAreas.length}`);
  mouseAreas[2].dispatch("pointerdown");
  mouseAreas[2].dispatch("pointerup");
  Qml.flush();
  assert(windowNode.count === 1, `click handler produced count ${windowNode.count}`);
  assert(findText("1"), "count Text did not follow the property change");
  assert(findText("Keep going!"), "mood Text did not follow the dependent binding");

  windowNode.count = 0;
  Qml.flush();
  assert(findText("Ready when you are"), "mood did not recover after reset");

  // The three buttons are laid out by the Row with a 12px spacing.
  const buttons = collect(
    (element) => element.dataset.qmlrsType === "Rectangle" && element.style.width === "132px",
  );
  assert(buttons.length === 3, `expected 3 buttons, found ${buttons.length}`);
  assert(
    parseFloat(buttons[1].style.left) > parseFloat(buttons[0].style.left) &&
      parseFloat(buttons[2].style.left) > parseFloat(buttons[1].style.left),
    `row layout was ${buttons.map((button) => button.style.left).join(", ")}`,
  );

  console.log(JSON.stringify({ count: windowNode.count, buttons: buttons.length }));
  process.exit(0);
}

if (mode === "todo") {
  const windowNode = Qml.findById("window");
  assert(windowNode, "window id was not registered");
  assert(windowNode.width === 720, `window width was ${windowNode.width}`);
  assert(findText("✓   Read the QML object tree"), "initial Rust row missing");
  assert(findText("Rust model · 3 items"), "ListModel count binding missing");

  // The delegates must actually be laid out: zero-sized rows exist in the DOM
  // but are invisible, which is what the original web layout bug produced.
  const list = Qml.findById("list");
  assert(list, "list id was not registered");
  assert(list.width > 100, `ListView width collapsed to ${list.width}`);
  assert(
    Math.abs(list.width - (windowNode.width - 64)) < 0.5,
    `ListView ignored anchors.margins: width ${list.width} in a ${windowNode.width}px window`,
  );
  assert(list.height > 100, `ListView height collapsed to ${list.height}`);
  const firstRow = findText("✓   Read the QML object tree").parentNode;
  assert(
    parseFloat(firstRow.style.width) > 100,
    `delegate width collapsed to ${firstRow.style.width}`,
  );
  const secondRow = findText("✓   Wire a Rust ListModel into ListView").parentNode;
  const thirdRow = findText("○   Click a row to toggle it").parentNode;
  assert(
    parseFloat(secondRow.style.top) > parseFloat(firstRow.style.top) &&
      parseFloat(thirdRow.style.top) > parseFloat(secondRow.style.top),
    "model delegates were not stacked vertically",
  );
  const footer = findText("Rust model · 3 items");
  assert(parseFloat(footer.style.width) > 0, "footer text collapsed to zero width");

  const thirdTitle = findText("○   Click a row to toggle it");
  assert(thirdTitle, "third Rust row missing");
  const rowArea = thirdTitle.parentNode.children.find(
    (element) => element.dataset.qmlrsType === "MouseArea",
  );
  assert(rowArea, "todo row MouseArea missing");
  rowArea.dispatch("pointerdown");
  rowArea.dispatch("pointerup");
  Qml.flush();
  // Toggling rebuilds the delegates, so look the row up again.
  const toggled = findText("✓   Click a row to toggle it");
  assert(toggled, `Rust toggle did not update the delegate`);
  assert(
    toggled.parentNode.children.some((element) => element.textContent === "done"),
    "Rust toggle did not update the delegate status text",
  );
  const input = collect((element) => element.tagName === "INPUT")[0];
  assert(input, "todo input missing");
  input.value = "Ship the web backend";
  input.dispatch("input");
  input.dispatch("keydown", { key: "Enter" });
  Qml.flush();
  assert(findText("○   Ship the web backend"), "Rust add did not add a row");
  assert(findText("Rust model · 4 items"), "Rust model count did not update");
  console.log(JSON.stringify({ rows: 4 }));
  process.exit(0);
}

if (mode === "nested") {
  const root = Qml.findById("root");
  assert(root, "root id was not registered");
  const expect = (actual, expected, label) => {
    assert(actual === expected, `${label}: expected ${expected}, got ${actual}`);
  };

  expect(root.bar, 10, "initial bar");
  expect(root.qux, 20, "initial qux");
  expect(root.barEvals, 1, "initial barEvals");
  expect(root.quxEvals, 1, "initial quxEvals");
  expect(root.heldBar, -1, "initial heldBar");
  expect(root.heldBarEvals, 1, "initial heldBarEvals");

  let barEvals = root.barEvals;
  let quxEvals = root.quxEvals;
  root.bumpParentChildQux(5);
  Qml.flush();
  expect(root.qux, 25, "parent mutating child qux");
  expect(root.quxEvals, quxEvals + 1, "qux binding re-evaluated once");
  expect(root.bar, 10, "bar unchanged after qux change");
  expect(root.barEvals, barEvals, "bar binding not re-evaluated for qux change");

  barEvals = root.barEvals;
  quxEvals = root.quxEvals;
  root.bumpChildBar(3);
  Qml.flush();
  expect(root.bar, 13, "child method bumpBar");
  expect(root.barEvals, barEvals + 1, "bar binding re-evaluated once");
  expect(root.qux, 25, "qux unchanged after bar change");
  expect(root.quxEvals, quxEvals, "qux binding not re-evaluated for bar change");

  barEvals = root.barEvals;
  quxEvals = root.quxEvals;
  root.setChildBar(15);
  Qml.flush();
  expect(root.bar, 15, "assignment to nested child property");
  expect(root.barEvals, barEvals + 1, "assignment invalidated once without stale bits");
  expect(root.quxEvals, quxEvals, "assignment did not invalidate qux");

  barEvals = root.barEvals;
  quxEvals = root.quxEvals;
  root.replaceBackendChild(100, 200);
  Qml.flush();
  expect(root.bar, 100, "replacement bar");
  expect(root.qux, 200, "replacement qux");
  expect(root.barEvals, barEvals + 1, "traversing bar binding re-evaluated once");
  expect(root.quxEvals, quxEvals + 1, "traversing qux binding re-evaluated once");

  barEvals = root.barEvals;
  quxEvals = root.quxEvals;
  let heldBarEvals = root.heldBarEvals;
  root.captureChild();
  Qml.flush();
  expect(root.heldBar, 100, "captured child bar");
  expect(root.heldBarEvals, heldBarEvals + 1, "held binding re-evaluated once");
  expect(root.barEvals, barEvals, "capturing did not invalidate parent bindings");

  root.replaceBackendChild(7, 8);
  Qml.flush();
  expect(root.bar, 7, "new child bar");
  expect(root.qux, 8, "new child qux");
  expect(root.barEvals, barEvals + 1, "bar binding re-evaluated for replacement");
  expect(root.quxEvals, quxEvals + 1, "qux binding re-evaluated for replacement");
  expect(root.heldBar, 100, "held child survived replacement");
  expect(root.heldBarEvals, heldBarEvals + 1, "held binding unaffected by replacement");

  barEvals = root.barEvals;
  quxEvals = root.quxEvals;
  heldBarEvals = root.heldBarEvals;
  root.bumpHeldChildBar(5);
  Qml.flush();
  expect(root.heldBar, 105, "released child still reports its own changes");
  expect(root.heldBarEvals, heldBarEvals + 1, "held binding updated for held child");
  expect(root.bar, 7, "parent child bar unchanged by held child");
  expect(root.barEvals, barEvals, "parent binding unaffected by held child");
  expect(root.quxEvals, quxEvals, "parent qux binding unaffected by held child");

  heldBarEvals = root.heldBarEvals;
  root.releaseChild();
  Qml.flush();
  expect(root.heldBar, -1, "released held child");
  expect(root.heldBarEvals, heldBarEvals + 1, "release re-evaluated held binding once");

  barEvals = root.barEvals;
  quxEvals = root.quxEvals;
  root.bumpParentChildQux(5);
  Qml.flush();
  expect(root.qux, 13, "new child qux after held release");
  expect(root.quxEvals, quxEvals + 1, "new child qux binding re-evaluated once");
  expect(root.barEvals, barEvals, "new child bar binding unaffected");

  if (runtimeErrors.length) {
    throw new Error(`runtime errors:\n${runtimeErrors.join("\n")}`);
  }
  console.log(
    JSON.stringify({
      bar: root.bar,
      qux: root.qux,
      barEvals: root.barEvals,
      quxEvals: root.quxEvals,
      heldBarEvals: root.heldBarEvals,
    }),
  );
  process.exit(0);
}

if (mode === "esm" || mode === "qt") {
  const root = Qml.findById("root");
  assert(root, "root id was not registered");
  assert(root.value === 43, `${mode} value was ${root.value}`);
  console.log(JSON.stringify({ value: root.value }));
  process.exit(0);
}

if (mode === "jsbundle") {
  const root = Qml.findById("root");
  assert(root, "root id was not registered");
  assert(root.direct === 12, `default import value was ${root.direct}`);
  assert(root.twice === 48, `nested import value was ${root.twice}`);
  assert(root.nsValue === 11, `namespace import value was ${root.nsValue}`);
  assert(root.extra === 32, `extra bundled module value was ${root.extra}`);
  assert(root.namespaceDefault === 104, `namespace default re-export was ${root.namespaceDefault}`);
  assert(root.shorthand === 3, `shorthand object literal was ${root.shorthand}`);
  assert(root.counterInitial === 0, `counter initial value was ${root.counterInitial}`);
  assert(root.readCounter() === 0, `initial imported counter was ${root.readCounter()}`);
  assert(root.readLive() === 0, `initial live re-export was ${root.readLive()}`);
  assert(root.readImported() === 0, `initial imported binding was ${root.readImported()}`);
  assert(
    root.readExportedImported() === 0,
    `initial exported import was ${root.readExportedImported()}`,
  );
  const bumped = root.bump();
  Qml.flush();
  assert(bumped === 1, `bump returned ${bumped}`);
  assert(root.readCounter() === 1, `counter after bump was ${root.readCounter()}`);
  assert(root.readLive() === 1, `live re-export after bump was ${root.readLive()}`);
  assert(root.readImported() === 1, `imported binding after bump was ${root.readImported()}`);
  assert(
    root.readExportedImported() === 1,
    `exported import after bump was ${root.readExportedImported()}`,
  );
  console.log(JSON.stringify({ value: root.twice, counter: root.readImported() }));
  process.exit(0);
}

if (mode === "states") {
  const windowNode = Qml.findById("window");
  const whenStage = Qml.findById("whenStage");
  const whenPill = Qml.findById("whenPill");
  const extendStage = Qml.findById("extendStage");
  const extendBox = Qml.findById("extendBox");
  assert(windowNode, "window id was not registered");
  assert(whenStage && whenPill, "State.when card was not registered");
  assert(extendStage && extendBox, "State.extend card was not registered");
  assert(whenStage.state === "", `initial when state was ${whenStage.state}`);
  assert(whenPill.width === 80, `initial pill width was ${whenPill.width}`);
  assert(windowNode.scriptRuns === 0, `scripts ran at startup: ${windowNode.scriptRuns}`);

  windowNode.toggleWhen();
  Qml.flush();
  assert(whenStage.state === "whenActive", `when selected ${whenStage.state}`);
  tick(320);
  Qml.flush();
  assert(whenPill.width === 180, `when pill width was ${whenPill.width}`);
  assert(whenPill.y === 150, `when pill y was ${whenPill.y}`);

  windowNode.toggleWhen();
  Qml.flush();
  tick(640);
  Qml.flush();
  assert(whenStage.state === "", `when reverted to ${whenStage.state}`);
  assert(whenPill.width === 80 && whenPill.y === 18, "when state did not restore");

  windowNode.setExtendState("derived");
  Qml.flush();
  tick(960);
  Qml.flush();
  assert(extendStage.state === "derived", `extend state was ${extendStage.state}`);
  assert(extendBox.width === 160, `derived state did not inherit width: ${extendBox.width}`);
  assert(extendBox.height === 120, `derived state height was ${extendBox.height}`);

  windowNode.runScript("baseScript");
  Qml.flush();
  assert(windowNode.scriptRuns === 1, `base script runs was ${windowNode.scriptRuns}`);
  assert(
    windowNode.scriptLog === "Base state entered",
    `base script log was ${windowNode.scriptLog}`,
  );

  windowNode.runScript("extendedScript");
  Qml.flush();
  assert(windowNode.scriptRuns === 12, `extended script runs was ${windowNode.scriptRuns}`);
  assert(
    windowNode.scriptLog === "Extended script chain",
    `extended script log was ${windowNode.scriptLog}`,
  );

  windowNode.resetScripts();
  Qml.flush();
  assert(windowNode.scriptRuns === 0, `reset scripts left ${windowNode.scriptRuns} runs`);
  console.log(JSON.stringify({ pill: whenPill.width, box: extendBox.height, runs: 12 }));
  process.exit(0);
}

if (mode === "ownership") {
  const windowNode = Qml.findById("window");
  const liveBox = Qml.findById("liveBox");
  const animationBox = Qml.findById("animationBox");
  assert(windowNode && liveBox && animationBox, "ownership ids were not registered");
  assert(liveBox.width === 40, `initial live width was ${liveBox.width}`);

  windowNode.toggleWide();
  Qml.flush();
  tick(300);
  Qml.flush();
  assert(liveBox.width === 80, `state width was ${liveBox.width}`);
  windowNode.increaseBaseWidth();
  Qml.flush();
  assert(liveBox.width === 100, `PropertyChanges did not stay live while active: ${liveBox.width}`);

  windowNode.toggleWide();
  Qml.flush();
  tick(600);
  Qml.flush();
  assert(liveBox.width === 50, `base width after leaving state was ${liveBox.width}`);
  windowNode.increaseBaseWidth();
  Qml.flush();
  assert(liveBox.width === 60, `restored binding width was ${liveBox.width}`);

  assert(animationBox.x === 20, `initial animation x was ${animationBox.x}`);
  windowNode.startSlide();
  Qml.flush();
  tick(900);
  Qml.flush();
  const midX = animationBox.x;
  assert(Math.abs(midX - 150) < 3, `expected animation x≈150, got ${midX}`);
  windowNode.increaseBaseX();
  Qml.flush();
  assert(animationBox.x === midX, `binding was not suspended: ${animationBox.x}`);
  tick(1300);
  Qml.flush();
  assert(animationBox.x === 30, `restored animation x was ${animationBox.x}`);
  windowNode.increaseBaseX();
  Qml.flush();
  assert(animationBox.x === 40, `live baseX binding x was ${animationBox.x}`);

  windowNode.startSlide();
  Qml.flush();
  tick(1400);
  Qml.flush();
  windowNode.stopSlide();
  Qml.flush();
  assert(
    animationBox.x === 40,
    `stopping the animation did not restore the binding: ${animationBox.x}`,
  );
  console.log(JSON.stringify({ live: liveBox.width, animation: animationBox.x }));
  process.exit(0);
}

if (mode === "stateops") {
  const root = Qml.findById("root");
  const box = Qml.findById("box");
  assert(root, "root id was not registered");
  assert(box, "box id was not registered");
  assert(root.state === "", `initial state was ${root.state}`);
  assert(box.width === 10, `initial width was ${box.width}`);
  assert(root.runs === 0, `StateChangeScript ran during initialization: ${root.runs}`);

  root.flag = true;
  Qml.flush();
  assert(root.state === "first", `when selected ${root.state}`);
  assert(box.width === 100, `first matching state width was ${box.width}`);

  root.flag = false;
  Qml.flush();
  assert(root.state === "", `when did not revert to the default state: ${root.state}`);
  assert(box.width === 10, `default width was ${box.width}`);

  root.state = "child";
  Qml.flush();
  assert(box.width === 100, `extend did not inherit width: ${box.width}`);
  assert(box.height === 50, `extended state height was ${box.height}`);
  root.state = "";
  Qml.flush();
  assert(box.width === 10 && box.height === 10, "extended state did not restore");

  root.state = "one";
  Qml.flush();
  assert(root.runs === 1, `StateChangeScript runs was ${root.runs}`);
  root.state = "two";
  Qml.flush();
  assert(root.runs === 12, `extended StateChangeScript runs was ${root.runs}`);
  assert(root.log === "two", `source StateChangeScript log was ${root.log}`);
  console.log(JSON.stringify({ state: root.state, runs: root.runs, log: root.log }));
  process.exit(0);
}

if (mode === "models") {
  const root = Qml.findById("root");
  const box = Qml.findById("box");
  assert(root, "root id was not registered");
  assert(root.total === 2, `ListModel count was ${root.total}`);
  assert(root.first === "One", `ListModel get(0) was ${root.first}`);
  assert(findText("One?"), "Repeater delegate One was not rendered");
  assert(findText("Two!"), "Repeater delegate Two was not rendered");
  assert(findText("a") && findText("b") && findText("c"), "ListView delegates missing");
  const delegateA = findText("a");
  const delegateB = findText("b");
  assert(
    parseFloat(delegateB.style.top) > parseFloat(delegateA.style.top),
    "ListView delegates were not stacked",
  );

  root.add("Three");
  Qml.flush();
  assert(root.total === 3, `ListModel append count was ${root.total}`);
  assert(findText("Three?"), "appended Repeater delegate was not rendered");

  assert(box.width === 50, `initial box width was ${box.width}`);
  box.width = 150;
  Qml.flush();
  assert(box.width < 150, "Behavior did not delay an imperative assignment");
  tick(300);
  Qml.flush();
  assert(box.width === 150, `Behavior settled at ${box.width}`);

  box.state = "wide";
  Qml.flush();
  assert(box.width === 150, `transition did not start from ${box.width}`);
  tick(450);
  Qml.flush();
  assert(box.width === 200, `transition settled at ${box.width}`);
  box.state = "";
  Qml.flush();
  assert(box.width === 150, `state restore width was ${box.width}`);
  console.log(JSON.stringify({ total: root.total, behavior: 150, state: 200 }));
  process.exit(0);
}

if (mode === "webview") {
  Qml.flush();
  if (runtimeErrors.length) {
    throw new Error(`runtime errors:\n${runtimeErrors.join("\n")}`);
  }
  const root = Qml.findById("root");
  const webProxy = Qml.findById("web");
  const web = webProxy.__qmlNode;
  assert(root, "root id was not registered");
  assert(web, "web id was not registered");
  assert(root.initialized === true, "Component.onCompleted did not run");
  const iframe = web.element;
  assert(iframe && iframe.tagName === "IFRAME", "WebView did not create an iframe");
  assert(iframe.dataset.qmlrsType === "WebView", "iframe type marker is missing");
  assert(
    iframe.style.width === "320px" && iframe.style.height === "200px",
    `unexpected WebView geometry ${iframe.style.width}x${iframe.style.height}`,
  );
  assert(
    iframe.getAttribute("src") === "https://example.test/page",
    `unexpected iframe src ${iframe.getAttribute("src")}`,
  );
  assert(root.lastStatus === 0, `initial load status was ${root.lastStatus}`);
  assert(root.lastUrl === "https://example.test/page", `initial load url was ${root.lastUrl}`);
  assert(web.props.loading === true, "WebView did not report loading");

  let stopped = false;
  iframe.contentDocument = { title: "Example Title" };
  iframe.contentWindow = {
    location: { href: "https://example.test/page", reload() {} },
    history: {},
    eval: (source) => (String(source).includes("21") ? 42 : source),
    stop: () => {
      stopped = true;
    },
  };
  iframe.dispatch("load");
  Qml.flush();
  assert(web.props.loading === false, "WebView remained loading after load");
  assert(web.props.loadProgress === 100, `WebView progress was ${web.props.loadProgress}`);
  assert(web.props.title === "Example Title", `WebView title was ${web.props.title}`);
  assert(root.lastStatus === 2, `success load status was ${root.lastStatus}`);
  assert(root.lastTitle === "Example Title", `titleChanged arg was ${root.lastTitle}`);

  root.runJs();
  Qml.flush();
  assert(root.jsResult === 42, `runJavaScript callback result was ${root.jsResult}`);

  webProxy.loadHtml("<h1>Hello</h1>", "https://example.test/base/");
  Qml.flush();
  assert(
    iframe.srcdoc.includes("<h1>Hello</h1>") &&
      iframe.srcdoc.includes('<base href="https://example.test/base/">'),
    `loadHtml content was ${iframe.srcdoc}`,
  );
  assert(root.lastStatus === 0, `loadHtml start status was ${root.lastStatus}`);
  iframe.dispatch("load");
  Qml.flush();
  assert(web.props.loading === false && root.lastStatus === 2, "loadHtml did not complete");
  assert(root.lastUrl === "https://example.test/base/", `loadHtml success URL was ${root.lastUrl}`);

  webProxy.stop();
  Qml.flush();
  assert(stopped, "WebView.stop did not call iframe window.stop");
  assert(root.lastStatus === 1, `stop load status was ${root.lastStatus}`);

  web.set("url", "https://example.test/next");
  Qml.flush();
  assert(web.props.canGoBack === true, "URL change did not record history");
  assert(
    iframe.getAttribute("src") === "https://example.test/next",
    `navigated iframe src ${iframe.getAttribute("src")}`,
  );
  assert(
    iframe.getAttribute("srcdoc") === null,
    `navigation left srcdoc in place: ${iframe.srcdoc}`,
  );
  iframe.contentWindow.location.href = "https://example.test/next";
  iframe.dispatch("load");
  Qml.flush();
  webProxy.goBack();
  Qml.flush();
  assert(
    iframe.getAttribute("src") === "https://example.test/page",
    `goBack restored ${iframe.getAttribute("src")}`,
  );
  assert(web.props.url === "https://example.test/page", `goBack url was ${web.props.url}`);
  assert(web.props.canGoForward === true, "goBack did not enable canGoForward");
  webProxy.goForward();
  Qml.flush();
  assert(
    iframe.getAttribute("src") === "https://example.test/next",
    `goForward restored ${iframe.getAttribute("src")}`,
  );
  if (runtimeErrors.length) {
    throw new Error(`runtime errors:\n${runtimeErrors.join("\n")}`);
  }
  console.log(JSON.stringify({ title: web.props.title, src: iframe.getAttribute("src") }));
  process.exit(0);
}

throw new Error(`unknown harness mode '${mode}'`);
