// qmlrs web runtime: shared by every compiled QML project.
// Installing this module defines the global `QmlRs` object and the QML
// constants (`Qt`, `Easing`, `Text`, ...).  User code is compiled to data by
// `qmlproject`; the runtime turns that data into a live DOM tree.

const QmlRs = (() => {
  "use strict";

  // -------------------------------------------------------------------------
  // Prelude
  // -------------------------------------------------------------------------

  const Qt = {
    AlignLeft: 0x1,
    AlignRight: 0x2,
    AlignHCenter: 0x4,
    AlignJustify: 0x8,
    AlignTop: 0x20,
    AlignBottom: 0x40,
    AlignVCenter: 0x80,
    AlignCenter: 0x84,
    LeftButton: 0x1,
    RightButton: 0x2,
    MiddleButton: 0x4,
    NoButton: 0,
    ArrowCursor: 0,
    UpArrowCursor: 1,
    CrossCursor: 2,
    WaitCursor: 3,
    IBeamCursor: 4,
    SizeVerCursor: 5,
    SizeHorCursor: 6,
    SizeBDiagCursor: 7,
    SizeFDiagCursor: 8,
    SizeAllCursor: 9,
    BlankCursor: 10,
    SplitVCursor: 11,
    SplitHCursor: 12,
    PointingHandCursor: 13,
    ForbiddenCursor: 14,
    WhatsThisCursor: 15,
    BusyCursor: 16,
    OpenHandCursor: 17,
    ClosedHandCursor: 18,
    DragCopyCursor: 19,
    DragMoveCursor: 20,
    DragLinkCursor: 21,
    Horizontal: 1,
    Vertical: 2,
    NoModifier: 0,
    ShiftModifier: 0x02000000,
    ControlModifier: 0x04000000,
    AltModifier: 0x08000000,
    MetaModifier: 0x10000000,
    Key_Escape: 0x01000000,
    Key_Return: 0x01000004,
    Key_Enter: 0x01000005,
    Key_Backspace: 0x01000003,
    Key_Tab: 0x01000001,
    Key_Left: 0x01000012,
    Key_Right: 0x01000014,
    Key_Up: 0x01000013,
    Key_Down: 0x01000015,
    WidgetShortcut: 0,
    WidgetWithChildrenShortcut: 1,
    WindowShortcut: 2,
    ApplicationShortcut: 3,
    rgba(r, g, b, a) {
      const byte = (v) => Math.max(0, Math.min(255, Math.round(v * 255)));
      const alpha = a === undefined ? 1 : Math.max(0, Math.min(1, a));
      return `rgba(${byte(r)},${byte(g)},${byte(b)},${alpha})`;
    },
    hsla(h, s, l, a) {
      const alpha = a === undefined ? 1 : Math.max(0, Math.min(1, a));
      h = (((h % 360) + 360) % 360) / 360;
      const hue = (t) => {
        if (t < 0) t += 1;
        if (t > 1) t -= 1;
        if (t < 1 / 6) return 6 * t;
        if (t < 1 / 2) return 1;
        if (t < 2 / 3) return (2 / 3 - t) * 6;
        return 0;
      };
      const channel = (t) => {
        if (s === 0) return l;
        const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
        const p = 2 * l - q;
        return p + (q - p) * hue(t);
      };
      return Qt.rgba(channel(h + 1 / 3), channel(h), channel(h - 1 / 3), alpha);
    },
    color(value) {
      return value;
    },
    point(x, y) {
      return { x, y };
    },
    size(width, height) {
      return { width, height };
    },
    rect(x, y, width, height) {
      return { x, y, width, height };
    },
    binding(fn) {
      return fn;
    },
    quit() {
      QmlRs.quitRequested = true;
    },
  };
  globalThis.Qt = Qt;
  globalThis.Text = {
    AlignLeft: 1,
    AlignRight: 2,
    AlignHCenter: 4,
    AlignJustify: 8,
    AlignTop: 0x20,
    AlignBottom: 0x40,
    AlignVCenter: 0x80,
    AlignCenter: 0x84,
    ElideNone: 0,
    ElideLeft: 1,
    ElideMiddle: 2,
    ElideRight: 3,
    NoWrap: 0,
    WordWrap: 1,
    WrapAnywhere: 2,
    WrapAtWordBoundaryOrAnywhere: 3,
    PlainText: 0,
    RichText: 1,
    AutoText: 2,
  };
  globalThis.Image = {
    Null: 0,
    Ready: 1,
    Loading: 2,
    Error: 3,
    Pad: 0,
    PreserveAspectFit: 1,
    PreserveAspectCrop: 2,
    Tile: 3,
    TileVertically: 4,
    TileHorizontally: 5,
  };
  globalThis.ListView = { Vertical: 0, Horizontal: 1 };
  globalThis.MouseArea = { LeftButton: 1, RightButton: 2, MiddleButton: 4 };
  globalThis.FileDialog = { OpenFile: 0, OpenFiles: 1, SaveFile: 2 };
  globalThis.SystemPalette = { Active: 0, Inactive: 1, Disabled: 2 };
  globalThis.TextInput = {
    Normal: 0,
    NoEcho: 1,
    Password: 2,
    PasswordEchoOnEdit: 3,
    AlignLeft: 1,
    AlignRight: 2,
    AlignHCenter: 4,
    AlignJustify: 8,
    AlignTop: 0x20,
    AlignBottom: 0x40,
    AlignVCenter: 0x80,
    AlignCenter: 0x84,
  };
  const WEBVIEW_STARTED = 0;
  const WEBVIEW_STOPPED = 1;
  const WEBVIEW_SUCCEEDED = 2;
  const WEBVIEW_FAILED = 3;
  globalThis.WebView = {
    LoadStartedStatus: WEBVIEW_STARTED,
    LoadStoppedStatus: WEBVIEW_STOPPED,
    LoadSucceededStatus: WEBVIEW_SUCCEEDED,
    LoadFailedStatus: WEBVIEW_FAILED,
  };
  // Browser builds have no writable file system.  The embedded FileDialog
  // still uses the same QML code; it simply starts in an empty virtual root.
  globalThis.__qmlFileSystem = {
    homeDirectory() {
      return "/";
    },
    currentDirectory() {
      return "/";
    },
    list() {
      return [];
    },
    join(base, name) {
      const prefix = String(base || "/").replace(/\/+$/, "");
      return prefix.length ? prefix + "/" + name : "/" + name;
    },
    parent(path) {
      const parts = String(path || "/")
        .split("/")
        .filter(Boolean);
      parts.pop();
      return "/" + parts.join("/");
    },
    fileName(path) {
      const parts = String(path || "")
        .split("/")
        .filter(Boolean);
      return parts.length ? parts[parts.length - 1] : "";
    },
    isDirectory() {
      return false;
    },
    exists() {
      return false;
    },
  };
  globalThis.Animation = { Infinite: -1, Once: 1 };
  globalThis.Easing = {
    Linear: 0,
    InQuad: 1,
    OutQuad: 2,
    InOutQuad: 3,
    InCubic: 4,
    OutCubic: 5,
    InOutCubic: 6,
    InQuart: 7,
    OutQuart: 8,
    InOutQuart: 9,
    OutBack: 10,
    InBack: 11,
    InOutBack: 12,
    InSine: 13,
    OutSine: 14,
    InOutSine: 15,
  };
  globalThis.Gradient = { Vertical: 0, Horizontal: 1 };
  globalThis.ScrollBar = { AsNeeded: 0, AlwaysOff: 1, AlwaysOn: 2 };
  globalThis.Dialog = {
    CloseOnPressOutside: 1,
    CloseOnPressOutsideParent: 2,
    CloseOnReleaseOutside: 4,
    CloseOnReleaseOutsideParent: 8,
    CloseOnEscape: 16,
    NoAutoClose: 0,
  };

  // -------------------------------------------------------------------------
  // Constants and utilities
  // -------------------------------------------------------------------------

  const VISUAL_TYPES = new Set([
    "Item",
    "FocusScope",
    "Rectangle",
    "Text",
    "Image",
    "MouseArea",
    "Row",
    "Column",
    "Grid",
    "ListView",
    "TreeView",
    "Flickable",
    "TextInput",
    "TextEdit",
    "Window",
    "ApplicationWindow",
    "ShaderEffect",
    "WebView",
    "Control",
  ]);
  const POSITIONERS = new Set(["Row", "Column", "Grid"]);
  const ANIMATIONS = new Set([
    "NumberAnimation",
    "PropertyAnimation",
    "ColorAnimation",
    "SequentialAnimation",
    "ParallelAnimation",
  ]);

  let components = {};
  let defaults = {};
  let wasmExports = null;
  let wasmContext = null;
  let wasmCall = null;
  let wasmModels = null;
  let rootNode = null;
  let documentRoot = null;
  let lastFavicon = "";
  let defaultFavicon = "";
  let nextUid = 1;

  let tracking = null;
  const dependencyMap = new Map();
  const dirtyBindings = new Set();
  const allBindings = new Set();
  let flushing = false;
  let flushScheduled = false;
  let renderRequested = false;
  let frameLoopStarted = false;
  let keyListenerAttached = false;
  const tweens = new Set();
  const frameAnimations = new Set();
  const animationBindingCaptures = new Map();
  const customDirty = new Set();

  const exprCache = new Map();
  const statementCache = new Map();
  let measureCanvas = null;
  let measureContext = null;

  function keyFor(node, name) {
    return node.uid + "\u0000" + name;
  }

  function track(node, name) {
    if (tracking) tracking.add(keyFor(node, name));
  }

  function addDependency(key, binding) {
    let set = dependencyMap.get(key);
    if (!set) {
      set = new Set();
      dependencyMap.set(key, set);
    }
    set.add(binding);
  }

  function removeDependency(key, binding) {
    const set = dependencyMap.get(key);
    if (!set) return;
    set.delete(binding);
    if (!set.size) dependencyMap.delete(key);
  }

  function notifyKey(key) {
    const set = dependencyMap.get(key);
    if (set) for (const binding of set) dirtyBindings.add(binding);
    requestFlush();
  }

  function wasmKeyFor(object, property) {
    return "wasm\u0000" + object + "\u0000" + property;
  }

  function trackWasm(object, property) {
    if (tracking) tracking.add(wasmKeyFor(object, property));
  }

  function notify(node, name) {
    notifyKey(keyFor(node, name));
  }

  function requestFlush() {
    if (!flushing && !flushScheduled) {
      flushScheduled = true;
      queueMicrotask(() => {
        flushScheduled = false;
        flush();
      });
    }
  }

  function requestRender() {
    renderRequested = true;
    requestFlush();
  }

  function compileExpr(source) {
    let fn = exprCache.get(source);
    if (!fn) {
      fn = new Function("__scope", `with (__scope) { return (\n${source}\n); }`);
      exprCache.set(source, fn);
    }
    return fn;
  }

  function compileStatements(source) {
    let fn = statementCache.get(source);
    if (!fn) {
      fn = new Function("__scope", `with (__scope) {\n${source}\n}`);
      statementCache.set(source, fn);
    }
    return fn;
  }

  function defineValue(scope, name, value) {
    Object.defineProperty(scope, name, {
      value,
      writable: true,
      configurable: true,
      enumerable: true,
    });
  }

  function defineGetter(scope, name, getter) {
    Object.defineProperty(scope, name, {
      get: getter,
      configurable: true,
      enumerable: true,
    });
  }

  function defineAccessor(scope, name, getter, setter) {
    Object.defineProperty(scope, name, {
      get: getter,
      set: setter,
      configurable: true,
      enumerable: true,
    });
  }

  function text(value) {
    return value === undefined || value === null ? "" : String(value);
  }

  function asNode(value) {
    return value && typeof value === "object" && value.__qmlNode ? value.__qmlNode : null;
  }

  function anchorEdge(value) {
    return value && typeof value === "object" ? value.__anchorEdge : undefined;
  }

  function referenceX(target, edge, fallback) {
    if (edge === "right") return target.geom.x + target.geom.width;
    if (edge === "horizontalCenter") return target.geom.x + target.geom.width / 2;
    if (edge) return target.geom.x;
    return fallback === "right"
      ? target.geom.x + target.geom.width
      : fallback === "horizontalCenter"
        ? target.geom.x + target.geom.width / 2
        : target.geom.x;
  }

  function referenceY(target, edge, fallback) {
    if (edge === "bottom") return target.geom.y + target.geom.height;
    if (edge === "verticalCenter") return target.geom.y + target.geom.height / 2;
    if (edge) return target.geom.y;
    return fallback === "bottom"
      ? target.geom.y + target.geom.height
      : fallback === "verticalCenter"
        ? target.geom.y + target.geom.height / 2
        : target.geom.y;
  }

  function reportError(error, context) {
    console.error(`qmlrs: ${context || "error"}:`, error);
  }

  // -------------------------------------------------------------------------
  // Colors
  // -------------------------------------------------------------------------

  const NAMED_COLORS = {
    transparent: [0, 0, 0, 0],
    black: [0, 0, 0, 255],
    white: [255, 255, 255, 255],
    red: [255, 0, 0, 255],
    green: [0, 128, 0, 255],
    blue: [0, 0, 255, 255],
    yellow: [255, 255, 0, 255],
    gray: [128, 128, 128, 255],
    grey: [128, 128, 128, 255],
    orange: [255, 165, 0, 255],
    purple: [128, 0, 128, 255],
    pink: [255, 192, 203, 255],
  };

  function parseColor(value) {
    if (value === undefined || value === null) return null;
    if (Array.isArray(value)) return value;
    const source = String(value).trim().toLowerCase();
    if (NAMED_COLORS[source]) return NAMED_COLORS[source];
    if (source.startsWith("#")) {
      const hex = source.slice(1);
      if (hex.length === 3 || hex.length === 4) {
        const channels = hex.split("").map((digit) => parseInt(digit + digit, 16));
        return [channels[0], channels[1], channels[2], channels.length === 4 ? channels[3] : 255];
      }
      if (hex.length === 6) {
        return [
          parseInt(hex.slice(0, 2), 16),
          parseInt(hex.slice(2, 4), 16),
          parseInt(hex.slice(4, 6), 16),
          255,
        ];
      }
      if (hex.length === 8) {
        // QML uses #AARRGGBB.
        return [
          parseInt(hex.slice(2, 4), 16),
          parseInt(hex.slice(4, 6), 16),
          parseInt(hex.slice(6, 8), 16),
          parseInt(hex.slice(0, 2), 16),
        ];
      }
    }
    const match = source.match(/^rgba?\(([^)]+)\)$/);
    if (match) {
      const parts = match[1].split(",").map((part) => parseFloat(part.trim()));
      if (parts.length >= 3) {
        return [parts[0], parts[1], parts[2], parts.length > 3 ? Math.round(parts[3] * 255) : 255];
      }
    }
    return null;
  }

  function colorToCss(value) {
    const color = parseColor(value);
    if (!color) return value;
    const [r, g, b, a] = color;
    return a === 255 ? `rgb(${r},${g},${b})` : `rgba(${r},${g},${b},${(a / 255).toFixed(3)})`;
  }

  // -------------------------------------------------------------------------
  // Easing
  // -------------------------------------------------------------------------

  const EASING = [
    (t) => t,
    (t) => t * t,
    (t) => t * (2 - t),
    (t) => (t < 0.5 ? 2 * t * t : -1 + (4 - 2 * t) * t),
    (t) => t * t * t,
    (t) => 1 - Math.pow(1 - t, 3),
    (t) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2),
    (t) => t * t * t * t,
    (t) => 1 - Math.pow(1 - t, 4),
    (t) => (t < 0.5 ? 8 * t * t * t * t : 1 - Math.pow(-2 * t + 2, 4) / 2),
    (t) => {
      const c1 = 1.70158;
      const c3 = c1 + 1;
      return 1 + c3 * Math.pow(t - 1, 3) + c1 * Math.pow(t - 1, 2);
    },
    (t) => {
      const c1 = 1.70158;
      const c3 = c1 + 1;
      return c3 * t * t * t - c1 * t * t;
    },
    (t) => {
      const c2 = 1.70158 * 1.525;
      return t < 0.5
        ? (Math.pow(2 * t, 2) * ((c2 + 1) * 2 * t - c2)) / 2
        : (Math.pow(2 * t - 2, 2) * ((c2 + 1) * (t * 2 - 2) + c2) + 2) / 2;
    },
    (t) => 1 - Math.cos((t * Math.PI) / 2),
    (t) => Math.sin((t * Math.PI) / 2),
    (t) => -(Math.cos(Math.PI * t) - 1) / 2,
  ];

  function ease(easing, t) {
    return (EASING[easing] || EASING[0])(Math.max(0, Math.min(1, t)));
  }

  // -------------------------------------------------------------------------
  // Node
  // -------------------------------------------------------------------------

  class ComponentInstance {
    constructor(component, parentInstance, extra) {
      this.component = component;
      this.parentInstance = parentInstance || null;
      this.extra = extra || null;
      this.ids = new Map();
    }
  }

  class QmlNode {
    constructor(def, instance, parent) {
      this.uid = nextUid++;
      this.def = def;
      this.type = def.t;
      this.instance = instance;
      this.parent = parent || null;
      this.props = Object.create(null);
      this.bindings = new Map();
      this.functions = new Map();
      this.handlers = new Map();
      this.signals = new Map();
      this.children = [];
      this.resources = [];
      this.generated = [];
      this.templates = Object.create(null);
      this.behaviors = new Map();
      this.element = null;
      this.geom = { x: 0, y: 0, width: 0, height: 0 };
      this.measuredWidth = 0;
      this.measuredHeight = 0;
      this.naturalWidth = 0;
      this.naturalHeight = 0;
      this.prepared = false;
      this.initialized = false;
      this._groups = new Map();
      this._timer = null;
      this._listeners = null;
      this._pointerDown = false;
      this.cssClass = def.css || null;
      this.animState = null;
      this.explicitProps = new Set((def.a || []).map(([name]) => name));

      const base = defaults[this.type] || {};
      for (const key of Object.keys(base)) this.props[key] = base[key];
      for (const declaration of def.p || []) {
        this.props[declaration[0]] = defaultForKind(declaration[1]);
      }

      this.proxy = new Proxy(Object.create(null), {
        get: (_, key) => {
          if (key === "__qmlNode") return this;
          if (key === Symbol.toPrimitive) return () => text(this.props.text);
          if (key === "toString") return () => text(this.props.text);
          if (typeof key !== "string") return undefined;
          return this.get(key);
        },
        set: (_, key, value) => {
          if (typeof key === "string") this.set(key, value);
          return true;
        },
        has: (_, key) => typeof key === "string" && this.has(key),
        ownKeys: () => Object.keys(this.props),
        getOwnPropertyDescriptor: () => ({
          configurable: true,
          enumerable: true,
        }),
      });
    }

    has(name) {
      if (name === "parent" || name === "children") return true;
      if (name in this.props) return true;
      if (this.functions.has(name) || this.signals.has(name)) return true;
      const prefix = name + ".";
      for (const key of Object.keys(this.props)) {
        if (key.startsWith(prefix)) return true;
      }
      return false;
    }

    hasGroup(name) {
      const prefix = name + ".";
      for (const key of Object.keys(this.props)) {
        if (key.startsWith(prefix)) return true;
      }
      return false;
    }

    get(name) {
      if (name === "__qmlNode") return this;
      if (name === "parent") return this.parent ? this.parent.proxy : null;
      if (name === "children") {
        return [...this.children, ...this.generated].map((child) => child.proxy);
      }
      if (name === "id") return this.def && this.def.id ? this.def.id : undefined;
      if (name === "type") return this.type;
      if (
        name === "left" ||
        name === "right" ||
        name === "top" ||
        name === "bottom" ||
        name === "horizontalCenter" ||
        name === "verticalCenter"
      ) {
        // Preserve which edge was referenced so `anchors.left: a.right`
        // resolves against `a`'s right edge rather than its origin.
        return { __qmlNode: this, __anchorEdge: name };
      }
      if (name === "implicitWidth") {
        track(this, "implicitWidth");
        return this.measuredWidth || Number(this.props.implicitWidth) || 0;
      }
      if (name === "implicitHeight") {
        track(this, "implicitHeight");
        return this.measuredHeight || Number(this.props.implicitHeight) || 0;
      }
      if (name === "width") {
        track(this, "width");
        if (!this.bindings.has("width") && !(this.props.width > 0)) {
          return this.geom.width || this.measuredWidth || 0;
        }
        return this.props.width;
      }
      if (name === "height") {
        track(this, "height");
        if (!this.bindings.has("height") && !(this.props.height > 0)) {
          return this.geom.height || this.measuredHeight || 0;
        }
        return this.props.height;
      }
      if (name === "palette" && this.props.palette !== undefined && this.props.palette !== null) {
        track(this, name);
        return this.props.palette;
      }
      if (name in this.props && !(name === "palette" && this.props.palette === undefined)) {
        track(this, name);
        return this.props[name];
      }
      if (this.functions.has(name)) return (...args) => this.callFunction(name, args);
      if (this.signals.has(name)) return (...args) => this.emit(name, ...args);
      if (this.type === "Timer" && ["start", "stop", "restart"].includes(name)) {
        return () => this.timerMethod(name);
      }
      if (this.type === "WebView") {
        if (name === "loadHtml") {
          return (html, baseUrl) => loadWebViewHtml(this, text(html), text(baseUrl || ""));
        }
        if (name === "reload") return () => reloadWebView(this);
        if (name === "stop") return () => stopWebView(this);
        if (name === "goBack") return () => webViewGo(this, -1);
        if (name === "goForward") return () => webViewGo(this, 1);
        if (name === "runJavaScript") {
          return (script, callback) => runWebViewJavaScript(this, script, callback);
        }
      }
      if (this.type === "ListModel") {
        if (name === "get") return (index) => this.rows && this.rows[index];
        if (name === "setProperty") {
          return (index, role, value) => {
            if (this.rows && this.rows[index]) {
              this.rows[index][role] = value;
              notify(this, "model");
              refreshModels();
            }
          };
        }
        if (name === "append") {
          return (row) => {
            this.rows.push(row || {});
            this.store("count", this.rows.length, { silent: true });
            refreshModels();
          };
        }
        if (name === "remove") {
          return (index, count) => {
            this.rows.splice(index, count === undefined ? 1 : count);
            this.store("count", this.rows.length, { silent: true });
            refreshModels();
          };
        }
        if (name === "clear") {
          return () => {
            this.rows = [];
            this.store("count", 0, { silent: true });
            refreshModels();
          };
        }
      }
      if (this.type === "TextInput" || this.type === "TextEdit") {
        if (name === "selectAll") return () => selectTextInput(this);
        if (name === "copy") return () => copyTextInputSelection(this);
        if (name === "cut") return () => cutTextInputSelection(this);
        if (name === "paste") return () => pasteTextInput(this);
      }
      if (
        name === "anchors" ||
        name === "font" ||
        name === "border" ||
        name === "sourceSize" ||
        name === "palette" ||
        this.hasGroup(name)
      ) {
        return this.group(name);
      }
      return undefined;
    }

    group(name) {
      let group = this._groups.get(name);
      if (!group) {
        const parent = this;
        group = new Proxy(Object.create(null), {
          get: (_, key) => (typeof key === "string" ? parent.get(name + "." + key) : undefined),
          set: (_, key, value) => {
            if (typeof key === "string") parent.set(name + "." + key, value);
            return true;
          },
          has: (_, key) => typeof key === "string" && parent.has(name + "." + key),
          ownKeys: () => {
            const prefix = name + ".";
            const keys = new Set();
            for (const key of Object.keys(parent.props)) {
              if (key.startsWith(prefix)) keys.add(key.slice(prefix.length).split(".")[0]);
            }
            return [...keys];
          },
          getOwnPropertyDescriptor: () => ({
            configurable: true,
            enumerable: true,
          }),
        });
        this._groups.set(name, group);
      }
      return group;
    }

    store(name, value, options) {
      if (Object.is(this.props[name], value)) return;
      if (options && options.fromBinding && this.initialized && this.behaviors.has(name)) {
        startBehavior(this, name, value, this.behaviors.get(name));
        return;
      }
      const previous = this.props[name];
      this.props[name] = value;
      notify(this, name);
      if (!options || !options.silent) this.propertyChanged(name, previous, value);
      requestRender();
    }

    set(name, value, options) {
      if (!options || !options.fromAnimation) {
        if (typeof name === "string" && name.startsWith("anchors.")) {
          this.explicitProps.add(name);
        }
        const binding = this.bindings.get(name);
        if (binding) this.removeBinding(binding);
      }
      if ((!options || !options.fromAnimation) && this.initialized) {
        const behavior = this.behaviors.get(name);
        if (behavior) {
          startBehavior(this, name, value, behavior);
          return;
        }
      }
      this.store(name, value, options);
    }

    addBinding(name, source, options) {
      const existing = this.bindings.get(name);
      if (existing) this.removeBinding(existing);
      const binding = {
        node: this,
        name,
        source,
        fn: compileExpr(source),
        deps: new Set(),
        value: undefined,
        initial: Boolean(options && options.initial),
        scopeNode: (options && options.scopeNode) || null,
        scopeInstance: (options && options.scopeInstance) || null,
        stateOwner: (options && options.stateOwner) || null,
      };
      this.bindings.set(name, binding);
      allBindings.add(binding);
      dirtyBindings.add(binding);
      return binding;
    }

    removeBinding(binding) {
      for (const dep of binding.deps) removeDependency(dep, binding);
      binding.deps.clear();
      allBindings.delete(binding);
      this.bindings.delete(binding.name);
    }

    propertyChanged(name, previous, value) {
      if (name === "running") {
        if (ANIMATIONS.has(this.type)) {
          if (value) startAnimation(this);
          else stopAnimation(this);
        } else if (this.type === "FrameAnimation") {
          if (value) frameAnimations.add(this);
          else frameAnimations.delete(this);
        } else if (this.type === "Timer") {
          if (value) this.startTimer();
          else this.stopTimer();
        }
      } else if (name === "state" && VISUAL_TYPES.has(this.type) && this.initialized) {
        applyState(this, value);
      } else if (name === "model" && this.type === "Repeater" && this.initialized) {
        buildRepeater(this);
      } else if (
        name === "model" &&
        (this.type === "ListView" || this.type === "TreeView") &&
        this.initialized
      ) {
        buildList(this);
      } else if (
        name === "text" &&
        (this.type === "TextInput" || this.type === "TextEdit") &&
        this.element
      ) {
        const input = this._input || this.element;
        if (input.value !== text(value)) input.value = text(value);
      } else if (this.customName && this.initialized) {
        customDirty.add(this);
      }
      if (this.initialized) {
        this.emit(`${name}Changed`, value);
      }
    }

    emit(signal, ...args) {
      const handlers = this.handlers.get(signal);
      if (!handlers) return;
      for (const handler of handlers) executeHandler(this, handler, args);
    }

    callFunction(name, args) {
      const fn = this.functions.get(name);
      if (!fn) return undefined;
      const scope = this.scope();
      for (let index = 0; index < fn.params.length; index += 1) {
        defineValue(scope, fn.params[index], args[index]);
      }
      // Keep the active dependency tracker: QML helpers called from bindings
      // must record the properties they read just like native bindings do.
      return fn.compiled.call(this.proxy, scope);
    }

    scope(extra, instanceOverride) {
      const scope = Object.create(null);
      const defined = new Set();
      const baseInstance = instanceOverride || this.instance;
      const define = (name, getter, setter) => {
        if (defined.has(name)) return;
        defined.add(name);
        if (setter) defineAccessor(scope, name, getter, setter);
        else defineGetter(scope, name, getter);
      };

      for (let instance = baseInstance; instance; instance = instance.parentInstance) {
        for (const [id, node] of instance.ids) {
          define(
            id,
            () => node.proxy,
            (value) => node.set(id, value),
          );
        }
      }

      for (let node = this; node; node = node.parent) {
        const keys = Object.keys(node.props);
        const direct = new Set(keys.filter((key) => !key.includes(".")));
        for (const key of keys) {
          if (!key.includes(".")) {
            define(
              key,
              () => node.get(key),
              (value) => node.set(key, value),
            );
          }
        }
        const groups = new Set();
        for (const key of keys) {
          const base = key.split(".")[0];
          if (!key.includes(".") || direct.has(base) || groups.has(base)) continue;
          groups.add(base);
          define(
            base,
            () => node.group(base),
            (value) => node.set(base, value),
          );
        }
        for (const name of node.functions.keys()) define(name, () => node.get(name));
        for (const name of node.signals.keys()) define(name, () => node.get(name));
      }

      define("parent", () => (this.parent ? this.parent.proxy : null));
      define("this", () => this.proxy);

      for (let instance = baseInstance; instance; instance = instance.parentInstance) {
        for (const binding of instance.component.imports || []) {
          if (binding.alias) {
            define(binding.alias, () => binding.module);
          } else {
            for (const key of Object.keys(binding.module)) {
              define(key, () => binding.module[key]);
            }
          }
        }
      }
      if (wasmExports) define("wasm", () => wasmExports);
      if (wasmContext) {
        for (const name of Object.keys(wasmContext)) {
          define(name, () => wasmContext[name]);
        }
      }

      for (let instance = baseInstance; instance; instance = instance.parentInstance) {
        if (!instance.extra) continue;
        for (const key of Object.keys(instance.extra)) {
          Object.defineProperty(scope, key, {
            get: () => instance.extra[key],
            set: (value) => {
              instance.extra[key] = value;
            },
            configurable: true,
            enumerable: true,
          });
        }
      }

      if (extra) {
        for (const key of Object.keys(extra)) {
          Object.defineProperty(scope, key, {
            get: () => extra[key],
            set: (value) => {
              extra[key] = value;
            },
            configurable: true,
            enumerable: true,
          });
        }
      }
      return scope;
    }

    startTimer() {
      this.stopTimer();
      const interval = Math.max(0, Number(this.props.interval) || 0);
      const repeat = Boolean(this.props.repeat);
      const fire = () => {
        this.emit("triggered");
        if (!repeat) {
          this.props.running = false;
          this.stopTimer();
        }
      };
      if (this.props.triggeredOnStart) fire();
      this._timer = repeat ? setInterval(fire, interval) : setTimeout(fire, interval);
    }

    stopTimer() {
      if (this._timer !== null) {
        clearTimeout(this._timer);
        clearInterval(this._timer);
        this._timer = null;
      }
    }

    timerMethod(name) {
      if (name === "start") this.set("running", true);
      else if (name === "stop") this.set("running", false);
      else if (name === "restart") {
        this.stopTimer();
        this.startTimer();
      }
    }

    ensureElement() {
      if (this.element || !VISUAL_TYPES.has(this.type)) return this.element;
      const doc = globalThis.document;
      if (!doc) return null;
      if (this.type === "Image") {
        this.element = doc.createElement("img");
      } else if (this.type === "WebView") {
        this.element = doc.createElement("iframe");
        this.element.setAttribute("frameborder", "0");
        this.element.style.border = "0";
        this._webviewHistory = text(this.props.url) ? [text(this.props.url)] : [];
        this._webviewHistoryIndex = this._webviewHistory.length ? 0 : -1;
        this._webviewBound = false;
        this._webviewHtmlActive = false;
        this._webviewSrc = undefined;
        this._webviewLastHtml = "";
        this._webviewLastBase = "";
      } else if (this.type === "TextInput") {
        this.element = doc.createElement("input");
        this.element.type = "text";
      } else if (this.type === "TextEdit") {
        this.element = doc.createElement("div");
        const input = doc.createElement("textarea");
        input.spellcheck = false;
        input.style.position = "absolute";
        input.style.left = "0";
        input.style.top = "0";
        input.style.width = "100%";
        input.style.height = "100%";
        input.style.margin = "0";
        input.style.padding = "0";
        input.style.boxSizing = "border-box";
        input.style.background = "transparent";
        input.style.border = "none";
        input.style.outline = "none";
        input.style.resize = "none";
        input.style.whiteSpace = "pre";
        input.style.overflow = "auto";
        this.element.appendChild(input);
        this._input = input;
      } else {
        this.element = doc.createElement("div");
      }
      this.element.dataset.qmlrsType = this.type;
      this.element.classList.add("qmlrs-item");
      if (this.cssClass) this.element.classList.add(this.cssClass);
      attachElement(this);
      return this.element;
    }
  }

  function defaultForKind(kind) {
    if (kind === "int" || kind === "real") return 0;
    if (kind === "bool") return false;
    if (kind === "string" || kind === "url") return "";
    if (kind === "list") return [];
    return undefined;
  }

  // -------------------------------------------------------------------------
  // Structure and preparation
  // -------------------------------------------------------------------------

  function instantiateComponent(componentId, parent, parentInstance, extra, overrideDef) {
    const component = components[componentId];
    if (!component) throw new Error(`unknown QML component '${componentId}'`);
    const instance = new ComponentInstance(component, parentInstance, extra);
    const node = createStructure(component.root, instance, parent);
    prepareNode(node);
    if (overrideDef) {
      if (overrideDef.id) {
        // IDs written at a component's use site belong to the enclosing
        // component instance, not to the component implementation.
        (parentInstance || instance).ids.set(overrideDef.id, node);
      }
      applyOverrides(node, overrideDef, parentInstance || null);
      for (const childDef of overrideDef.c || []) {
        // IDs and bindings in children declared at a component's use site
        // belong to the enclosing component instance, not to the component
        // implementation.
        const child = createStructure(childDef, parentInstance || instance, node);
        node.children.push(child);
        prepareNode(child);
      }
    }
    return node;
  }

  function createStructure(def, instance, parent) {
    if (def.t.startsWith("@custom:")) {
      const type = def.t.slice("@custom:".length);
      VISUAL_TYPES.add(type);
      const node = new QmlNode({ ...def, t: type }, instance, parent);
      node.customName = type;
      if (def.id) instance.ids.set(def.id, node);
      for (const childDef of def.c || []) {
        node.children.push(createStructure(childDef, instance, node));
      }
      return node;
    }
    if (def.t.startsWith("@")) {
      // Components inherit the instance where they are declared.  This keeps
      // delegate scopes (`index`, `modelData`) visible inside custom
      // components used as delegate roots.
      return instantiateComponent(def.t.slice(1), parent, instance, null, def);
    }
    const node = new QmlNode(def, instance, parent);
    if (def.id) instance.ids.set(def.id, node);
    if (def.t === "Component" || def.t === "ListModel" || def.t === "ListElement") {
      return node;
    }
    for (const childDef of def.c || []) {
      node.children.push(createStructure(childDef, instance, node));
    }
    return node;
  }

  function applyOverrides(node, def, scopeInstance) {
    for (const [name, value] of def.a || []) applyAssignment(node, name, value, scopeInstance);
    for (const [name, fn] of Object.entries(def.f || {})) {
      node.functions.set(name, {
        params: fn.p || [],
        body: fn.b,
        compiled: compileStatements(fn.b),
      });
    }
    for (const [signal, source, params] of def.h || []) {
      addHandler(node, signal, source, params, scopeInstance);
    }
    for (const [name, params] of Object.entries(def.s || {})) {
      node.signals.set(name, params);
    }
    for (const [name, , defaultSource] of def.p || []) {
      if (defaultSource !== null && defaultSource !== undefined && !node.bindings.has(name)) {
        node.addBinding(name, defaultSource, { initial: true, scopeInstance });
      }
    }
  }

  function addHandler(node, signal, source, params, scopeInstance) {
    let handlers = node.handlers.get(signal);
    if (!handlers) {
      handlers = [];
      node.handlers.set(signal, handlers);
    }
    handlers.push({
      signal,
      source,
      params: params || [],
      compiled: compileStatements(source),
      scopeInstance: scopeInstance || null,
    });
  }

  function prepareNode(node) {
    if (node.prepared) return;
    node.prepared = true;
    if (node.type === "Component") {
      node.template = node.def.c && node.def.c.length ? node.def.c[0] : null;
      return;
    }
    if (node.type === "ListElement") return;

    for (const [name, fn] of Object.entries(node.def.f || {})) {
      node.functions.set(name, {
        params: fn.p || [],
        body: fn.b,
        compiled: compileStatements(fn.b),
      });
    }
    for (const [signal, source, params] of node.def.h || []) {
      addHandler(node, signal, source, params);
    }
    for (const [name, params] of Object.entries(node.def.s || {})) {
      node.signals.set(name, params);
    }

    for (const [name, value] of node.def.a || []) applyAssignment(node, name, value);
    const assigned = new Set((node.def.a || []).map(([name]) => name));
    for (const [name, , defaultSource] of node.def.p || []) {
      if (defaultSource !== null && defaultSource !== undefined && !assigned.has(name)) {
        node.addBinding(name, defaultSource, { initial: true });
      }
    }
    for (const child of node.children) prepareNode(child);
    if (node.type === "ListModel") initListModel(node);
  }

  function applyAssignment(node, name, value, scopeInstance) {
    if (
      node.type === "StateChangeScript" &&
      (name === "script" || name === "source") &&
      value.e !== undefined
    ) {
      // Scripts are code, not expressions to evaluate as bindings. Keep the
      // source text and run it when the owning state is entered.
      node.props[name] = value.e;
      return;
    }
    if (value.v !== undefined) {
      node.set(name, value.v);
    } else if (value.e !== undefined) {
      node.addBinding(name, value.e, { scopeInstance: scopeInstance || null });
    } else if (value.t !== undefined) {
      node.templates[name] = value.t;
    } else if (value.o !== undefined) {
      const resource = createStructure(value.o, node.instance, node);
      node.resources.push(resource);
      prepareNode(resource);
      node.props[name] = resource.proxy;
    } else if (value.r !== undefined) {
      const items = [];
      for (const item of value.r) {
        if (item.e !== undefined) {
          items.push(evaluateExpression(node, item.e));
        } else if (item.o !== undefined) {
          const resource = createStructure(item.o, node.instance, node);
          node.resources.push(resource);
          prepareNode(resource);
          items.push(resource.proxy);
        }
      }
      node.props[name] = items;
    }
  }

  function evaluateExpression(node, source) {
    const previous = tracking;
    tracking = null;
    try {
      return compileExpr(source).call(node.proxy, node.scope());
    } catch (error) {
      reportError(error, `while evaluating '${source}'`);
      return undefined;
    } finally {
      tracking = previous;
    }
  }

  // -------------------------------------------------------------------------
  // Bindings
  // -------------------------------------------------------------------------

  function evaluateBinding(binding) {
    // Drop old dependencies before running the binding so side effects during
    // evaluation (for example an evaluation counter incremented by a helper
    // function) cannot re-dirty this binding while it is running.
    for (const dep of binding.deps) removeDependency(dep, binding);
    binding.deps = new Set();
    const previous = tracking;
    tracking = new Set();
    let value;
    let failed = false;
    try {
      const scopeNode = binding.scopeNode || binding.node;
      value = binding.fn.call(
        scopeNode.proxy,
        scopeNode.scope(null, binding.scopeInstance || null),
      );
    } catch (error) {
      value = binding.value;
      binding.evaluationError = error;
      binding.errorSource = binding.source;
      failed = true;
    }
    const deps = tracking;
    tracking = previous;
    if (!failed) binding.evaluationError = null;
    binding.deps = deps;
    for (const dep of deps) addDependency(dep, binding);
    if (!Object.is(binding.value, value)) {
      binding.value = value;
      binding.node.store(binding.name, value, {
        fromBinding: true,
      });
    }
  }

  function flushBindings() {
    let guard = 0;
    while (guard < 200) {
      guard += 1;
      if (dirtyBindings.size) {
        const batch = [...dirtyBindings];
        dirtyBindings.clear();
        for (const binding of batch) evaluateBinding(binding);
        continue;
      }
      if (updateWhenStates()) continue;
      break;
    }
    if (guard >= 200) console.error("qmlrs: binding loop detected");
    // Bindings may run before a component override (for example a palette
    // assignment) has been applied.  Retry failures once the graph settled and
    // report only the ones that still fail.
    const failed = [...allBindings].filter((binding) => binding.evaluationError);
    for (const binding of failed) evaluateBinding(binding);
    for (const binding of allBindings) {
      if (!binding.evaluationError) continue;
      const error = binding.evaluationError;
      binding.evaluationError = null;
      reportError(error, `while evaluating '${binding.errorSource}'`);
    }
  }

  function updateWhenStates() {
    let changed = false;
    const visit = (node) => {
      if (!node) return;
      if (node.initialized && Array.isArray(node.props.states)) {
        let desired = null;
        for (const item of node.props.states) {
          const state = asNode(item);
          if (state && state.type === "State" && state.props.when === true) {
            desired = text(state.props.name);
            break;
          }
        }
        const previous = node._whenState;
        if (previous === undefined || previous !== desired) {
          node._whenState = desired;
          if (desired !== null) {
            if (text(node.props.state) !== desired) {
              node.set("state", desired);
              changed = true;
            }
          } else if (previous != null && text(node.props.state) === previous) {
            node.set("state", "");
            changed = true;
          }
        }
      }
      for (const child of node.children) visit(child);
      for (const child of node.generated) visit(child);
      for (const resource of node.resources) visit(resource);
    };
    visit(rootNode);
    return changed;
  }

  // -------------------------------------------------------------------------
  // Initialization
  // -------------------------------------------------------------------------

  function initNode(node) {
    if (node.initialized) return;
    node.initialized = true;
    initNodeBody(node);
    if (node.type !== "Component") node.emit("completed");
  }

  function initNodeBody(node) {
    if (node.type === "ListModel") {
      initListModel(node);
      return;
    }
    if (node.type === "Connections") {
      initConnections(node);
      return;
    }
    if (node.type === "Behavior") {
      if (node.parent) node.parent.behaviors.set(node.props.property, node);
      return;
    }
    if (node.type === "Repeater") {
      buildRepeater(node);
      return;
    }
    if (node.type === "ListView" || node.type === "TreeView") {
      buildList(node);
      return;
    }
    if (node.type === "Timer") {
      if (node.props.running) node.startTimer();
      return;
    }
    if (node.type === "FrameAnimation") {
      if (node.props.running) frameAnimations.add(node);
      return;
    }
    if (ANIMATIONS.has(node.type)) {
      if (node.props.running) startAnimation(node);
    }
    if (node.type === "Component") return;
    if (node.customName) {
      for (const child of node.children) initNode(child);
      rebuildCustom(node);
      return;
    }
    if (node.props.state) applyState(node, node.props.state);
    for (const child of node.children) initNode(child);
    for (const resource of node.resources) initNode(resource);
  }

  function initListModel(node) {
    if (node.rows) return;
    node.rows = [];
    for (const childDef of node.def.c || []) {
      if (childDef.t !== "ListElement") continue;
      const instance = new ComponentInstance(
        { name: "ListElement", imports: node.instance.component.imports, root: childDef },
        node.instance,
        null,
      );
      const holder = new QmlNode({ t: "QtObject", a: childDef.a || [] }, instance, node);
      prepareNode(holder);
      const row = {};
      for (const [name, binding] of holder.bindings) {
        evaluateBinding(binding);
        row[name] = binding.value;
      }
      node.rows.push(row);
    }
    node.props.count = node.rows.length;
  }

  function initConnections(node) {
    const target = asNode(node.props.target);
    if (!target) return;
    for (const [signal, handlers] of node.handlers) {
      for (const handler of handlers) {
        const existing = target.handlers.get(signal) || [];
        existing.push(handler);
        target.handlers.set(signal, existing);
      }
    }
  }

  function modelRows(model) {
    if (model === undefined || model === null) return [];
    if (typeof model === "number") {
      return Array.from({ length: Math.max(0, Math.floor(model)) }, (_, index) => index);
    }
    if (Array.isArray(model)) return model;
    if (model.__qmlrsModel) return model.rows;
    const node = asNode(model);
    if (node) return node.rows || [];
    return [];
  }

  function modelExtra(row, index) {
    const extra = { index, modelData: row };
    if (row && typeof row === "object" && !Array.isArray(row)) {
      for (const key of Object.keys(row)) extra[key] = row[key];
    }
    return extra;
  }

  function instantiateTemplate(templateDef, parent, parentInstance, extra) {
    const instance = new ComponentInstance(
      {
        name: "delegate",
        imports: parentInstance ? parentInstance.component.imports : [],
        root: templateDef,
      },
      parentInstance,
      extra,
    );
    const node = createStructure(templateDef, instance, parent);
    prepareNode(node);
    return node;
  }

  function buildRepeater(repeater) {
    const parent = repeater.parent;
    for (const node of repeater.generated) {
      if (parent) parent.generated = parent.generated.filter((child) => child !== node);
      removeNode(node);
    }
    repeater.generated = [];
    const template = repeater.templates.delegate;
    if (!template) return;
    const rows = modelRows(repeater.props.model);
    for (let index = 0; index < rows.length; index += 1) {
      const node = instantiateTemplate(
        template,
        parent,
        repeater.instance,
        modelExtra(rows[index], index),
      );
      repeater.generated.push(node);
      if (parent) parent.generated.push(node);
    }
    repeater.props.count = rows.length;
    flushBindings();
    for (const node of repeater.generated) initNode(node);
    flushBindings();
  }

  function buildList(list) {
    for (const node of list.generated) removeNode(node);
    list.generated = [];
    const template = list.templates.delegate;
    if (!template) return;
    const rows = modelRows(list.props.model);
    for (let index = 0; index < rows.length; index += 1) {
      list.generated.push(
        instantiateTemplate(template, list, list.instance, modelExtra(rows[index], index)),
      );
    }
    list.props.count = rows.length;
    flushBindings();
    for (const node of list.generated) initNode(node);
    flushBindings();
  }

  function plainValue(value) {
    if (value === null || value === undefined) return null;
    const type = typeof value;
    if (type === "number" || type === "string" || type === "boolean") return value;
    if (Array.isArray(value)) return value.map(plainValue);
    if (type === "object") {
      if (value.__qmlNode) return null;
      const result = {};
      for (const [key, item] of Object.entries(value)) result[key] = plainValue(item);
      return result;
    }
    return null;
  }

  function rebuildCustom(node) {
    if (!wasmCall) {
      throw new Error(`custom component '${node.customName}' requires a WebAssembly bundle`);
    }
    const props = {};
    for (const [name, value] of Object.entries(node.props)) props[name] = plainValue(value);
    const definition = wasmCall({ op: "custom", name: node.customName, props });
    for (const child of node.generated) removeNode(child);
    node.generated = [];
    if (definition && definition.t) {
      const child = createStructure(definition, node.instance, node);
      prepareNode(child);
      node.generated.push(child);
      flushBindings();
      initNode(child);
      flushBindings();
    }
    requestRender();
  }

  function flushCustomNodes() {
    let guard = 0;
    while (customDirty.size && guard < 50) {
      guard += 1;
      const pending = [...customDirty];
      customDirty.clear();
      for (const node of pending) {
        if (!node.customName) continue;
        try {
          rebuildCustom(node);
        } catch (error) {
          reportError(error, `while building custom component '${node.customName}'`);
        }
      }
      flushBindings();
    }
    if (guard >= 50) console.error("qmlrs: custom component rebuild loop detected");
  }

  function removeNode(node) {
    if (node.element && node.element.parentNode) {
      node.element.parentNode.removeChild(node.element);
    }
    if (node._timer !== null) node.stopTimer();
    for (const child of node.children) removeNode(child);
    for (const generated of node.generated) removeNode(generated);
  }

  function refreshModels() {
    const visit = (node) => {
      if (node.type === "Repeater") buildRepeater(node);
      else if (node.type === "ListView" || node.type === "TreeView") buildList(node);
      for (const child of node.children) visit(child);
    };
    if (rootNode) visit(rootNode);
    requestRender();
  }

  // -------------------------------------------------------------------------
  // Layout
  // -------------------------------------------------------------------------

  function effectiveWidth(node) {
    if (node.props.width > 0 || node.bindings.has("width")) return Number(node.props.width) || 0;
    if (node.measuredWidth > 0) return node.measuredWidth;
    return Number(node.props.implicitWidth) || 0;
  }

  function effectiveHeight(node) {
    if (node.props.height > 0 || node.bindings.has("height")) {
      return Number(node.props.height) || 0;
    }
    if (node.measuredHeight > 0) return node.measuredHeight;
    return Number(node.props.implicitHeight) || 0;
  }

  function setMeasured(node, width, height) {
    if (node.measuredWidth !== width) {
      node.measuredWidth = width;
      notify(node, "implicitWidth");
    }
    if (node.measuredHeight !== height) {
      node.measuredHeight = height;
      notify(node, "implicitHeight");
    }
  }

  function measureText(node) {
    const value = text(node.props.text);
    const size = Number(node.props["font.pixelSize"]) || 16;
    const family = node.props["font.family"] || "sans-serif";
    const weight = node.props["font.bold"] ? "700" : "400";
    const italic = node.props["font.italic"] ? "italic " : "";
    const font = `${italic}${weight} ${size}px ${family}`;
    let width = 0;
    try {
      const doc = globalThis.document;
      if (doc) {
        if (!measureCanvas) {
          measureCanvas = doc.createElement("canvas");
          measureContext = measureCanvas.getContext && measureCanvas.getContext("2d");
        }
        if (measureContext) {
          measureContext.font = font;
          width = measureContext.measureText(value).width;
        }
      }
    } catch (_) {
      // Measurement is unavailable; fall back to an estimate.
    }
    if (!width) width = value.length * size * 0.55;
    const lineHeight = size * 1.25 * (Number(node.props.lineHeight) || 1);
    const lines = Math.max(1, value.split("\n").length);
    setMeasured(node, Math.ceil(width), Math.ceil(lineHeight * lines));
  }

  function computeSizes(node) {
    if (!VISUAL_TYPES.has(node.type)) {
      for (const child of node.children) computeSizes(child);
      return;
    }
    if (node.type === "Text" || node.type === "TextInput" || node.type === "TextEdit") {
      measureText(node);
    }
    if (POSITIONERS.has(node.type)) {
      for (const child of visibleChildren(node)) computeSizes(child);
      const spacing = Number(node.props.spacing) || 0;
      if (node.type === "Row") {
        let width = 0;
        let height = 0;
        visibleChildren(node).forEach((child, index) => {
          width += effectiveWidth(child) + (index ? spacing : 0);
          height = Math.max(height, effectiveHeight(child));
        });
        node.measuredWidth = width;
        node.measuredHeight = height;
      } else if (node.type === "Column") {
        let width = 0;
        let height = 0;
        visibleChildren(node).forEach((child, index) => {
          height += effectiveHeight(child) + (index ? spacing : 0);
          width = Math.max(width, effectiveWidth(child));
        });
        node.measuredWidth = width;
        node.measuredHeight = height;
      } else {
        const columns = Math.max(1, Number(node.props.columns) || 0);
        const columnSpacing = Number(node.props.columnSpacing) || spacing;
        const rowSpacing = Number(node.props.rowSpacing) || spacing;
        const widths = [];
        const heights = [];
        visibleChildren(node).forEach((child, index) => {
          const column = index % columns;
          const row = Math.floor(index / columns);
          widths[column] = Math.max(widths[column] || 0, effectiveWidth(child));
          heights[row] = Math.max(heights[row] || 0, effectiveHeight(child));
        });
        node.measuredWidth =
          widths.reduce((sum, value) => sum + value, 0) +
          Math.max(0, widths.length - 1) * columnSpacing;
        node.measuredHeight =
          heights.reduce((sum, value) => sum + value, 0) +
          Math.max(0, heights.length - 1) * rowSpacing;
      }
    }
    if (node.type === "ListView" || node.type === "TreeView") {
      let contentHeight = 0;
      let contentWidth = 0;
      const spacing = Number(node.props.spacing) || 0;
      node.generated.forEach((child, index) => {
        computeSizes(child);
        contentHeight += effectiveHeight(child) + (index ? spacing : 0);
        contentWidth = Math.max(contentWidth, effectiveWidth(child));
      });
      node.props.contentHeight = contentHeight;
      node.props.contentWidth = contentWidth;
    }
    if (node.type === "Flickable") {
      let contentWidth = 0;
      let contentHeight = 0;
      for (const child of visibleChildren(node)) {
        computeSizes(child);
        contentWidth = Math.max(contentWidth, (Number(child.props.x) || 0) + effectiveWidth(child));
        contentHeight = Math.max(
          contentHeight,
          (Number(child.props.y) || 0) + effectiveHeight(child),
        );
      }
      node.props.contentWidth = Math.max(Number(node.props.contentWidth) || 0, contentWidth);
      node.props.contentHeight = Math.max(Number(node.props.contentHeight) || 0, contentHeight);
    }
    for (const child of visibleChildren(node)) computeSizes(child);
  }

  function visibleChildren(node) {
    return [...node.children, ...node.generated].filter(
      (child) => child.props.visible !== false && VISUAL_TYPES.has(child.type),
    );
  }

  function layoutNode(node, parentX, parentY, parentWidth, parentHeight) {
    if (!VISUAL_TYPES.has(node.type)) {
      for (const child of node.children) {
        layoutNode(child, parentX, parentY, parentWidth, parentHeight);
      }
      return;
    }
    if (node.type === "Window" || node.type === "ApplicationWindow") {
      updateGeom(node, 0, 0, effectiveWidth(node), effectiveHeight(node));
      for (const child of node.children) {
        layoutNode(child, 0, 0, node.geom.width, node.geom.height);
      }
      return;
    }
    computeBox(node, parentX, parentY, parentWidth, parentHeight);
    layoutContents(node);
  }

  function updateGeom(node, x, y, width, height) {
    const geom = node.geom;
    if (geom.x === x && geom.y === y && geom.width === width && geom.height === height) {
      return;
    }
    geom.x = x;
    geom.y = y;
    geom.width = width;
    geom.height = height;
    // Bindings such as `width: parent.width` must observe anchor-derived and
    // implicit sizes.  Notifying the dependent bindings lets another layout
    // pass propagate the new geometry down the item tree.
    notify(node, "x");
    notify(node, "y");
    notify(node, "width");
    notify(node, "height");
  }

  function computeBox(node, parentX, parentY, parentWidth, parentHeight) {
    let width = effectiveWidth(node);
    let height = effectiveHeight(node);
    let x = Number(node.props.x) || 0;
    let y = Number(node.props.y) || 0;
    const margins = Number(node.props["anchors.margins"]) || 0;

    const fill = asNode(node.props["anchors.fill"]);
    const center = asNode(node.props["anchors.centerIn"]);
    if (fill && fill !== node) {
      const left = margin(node, "leftMargin", margins);
      const right = margin(node, "rightMargin", margins);
      const top = margin(node, "topMargin", margins);
      const bottom = margin(node, "bottomMargin", margins);
      x = fill.geom.x + left - parentX;
      y = fill.geom.y + top - parentY;
      width = Math.max(0, fill.geom.width - left - right);
      height = Math.max(0, fill.geom.height - top - bottom);
    } else if (center && center !== node) {
      x = center.geom.x + center.geom.width / 2 - width / 2 - parentX;
      y = center.geom.y + center.geom.height / 2 - height / 2 - parentY;
    } else {
      const leftValue = node.props["anchors.left"];
      const rightValue = node.props["anchors.right"];
      const topValue = node.props["anchors.top"];
      const bottomValue = node.props["anchors.bottom"];
      const hcenterValue = node.props["anchors.horizontalCenter"];
      const vcenterValue = node.props["anchors.verticalCenter"];
      const left = asNode(leftValue);
      const right = asNode(rightValue);
      const top = asNode(topValue);
      const bottom = asNode(bottomValue);
      const hcenter = asNode(hcenterValue);
      const vcenter = asNode(vcenterValue);
      const leftRef = left ? referenceX(left, anchorEdge(leftValue), "left") : 0;
      const rightRef = right ? referenceX(right, anchorEdge(rightValue), "right") : 0;
      if (left && left !== node) {
        x = leftRef + margin(node, "leftMargin", margins) - parentX;
      }
      if (right && right !== node) {
        x = rightRef - width - margin(node, "rightMargin", margins) - parentX;
      }
      if (left && right && !node.bindings.has("width")) {
        width = Math.max(
          0,
          rightRef -
            margin(node, "rightMargin", margins) -
            (leftRef + margin(node, "leftMargin", margins)),
        );
      }
      if (top && top !== node) {
        y =
          referenceY(top, anchorEdge(topValue), "top") +
          margin(node, "topMargin", margins) -
          parentY;
      }
      if (bottom && bottom !== node) {
        y =
          referenceY(bottom, anchorEdge(bottomValue), "bottom") -
          height -
          margin(node, "bottomMargin", margins) -
          parentY;
      }
      if (top && bottom && !node.bindings.has("height")) {
        height = Math.max(
          0,
          referenceY(bottom, anchorEdge(bottomValue), "bottom") -
            margin(node, "bottomMargin", margins) -
            (referenceY(top, anchorEdge(topValue), "top") + margin(node, "topMargin", margins)),
        );
      }
      if (hcenter && hcenter !== node) {
        x = referenceX(hcenter, anchorEdge(hcenterValue), "horizontalCenter") - width / 2 - parentX;
      }
      if (vcenter && vcenter !== node) {
        y = referenceY(vcenter, anchorEdge(vcenterValue), "verticalCenter") - height / 2 - parentY;
      }
    }
    updateGeom(node, parentX + x, parentY + y, width, height);
    return { width, height };
  }

  function layoutContents(node) {
    if (node.type === "ListView" || node.type === "TreeView") {
      const spacing = Number(node.props.spacing) || 0;
      const contentY = Number(node.props.contentY) || 0;
      let offset = 0;
      for (const child of node.generated) {
        computeBox(child, node.geom.x, node.geom.y, node.geom.width, node.geom.height);
        child.geom.x = node.geom.x + (Number(child.props.x) || 0);
        child.geom.y = node.geom.y + offset - contentY;
        layoutContents(child);
        offset += effectiveHeight(child) + spacing;
      }
      return;
    }
    if (node.type === "Flickable") {
      const maxX = Math.max(0, (Number(node.props.contentWidth) || 0) - node.geom.width);
      const maxY = Math.max(0, (Number(node.props.contentHeight) || 0) - node.geom.height);
      const offsetX = Math.max(0, Math.min(maxX, Number(node.props.contentX) || 0));
      const offsetY = Math.max(0, Math.min(maxY, Number(node.props.contentY) || 0));
      for (const child of visibleChildren(node)) {
        layoutNode(child, node.geom.x, node.geom.y, node.geom.width, node.geom.height);
        shiftGeom(child, -offsetX, -offsetY);
      }
      return;
    }
    if (POSITIONERS.has(node.type)) {
      layoutPositioner(node);
      return;
    }
    for (const child of visibleChildren(node)) {
      layoutNode(child, node.geom.x, node.geom.y, node.geom.width, node.geom.height);
    }
  }

  function shiftGeom(node, dx, dy) {
    node.geom.x += dx;
    node.geom.y += dy;
    for (const child of node.children) shiftGeom(child, dx, dy);
    for (const child of node.generated) shiftGeom(child, dx, dy);
  }

  function margin(node, name, fallback) {
    const key = "anchors." + name;
    if (!node.explicitProps.has(key)) return fallback;
    const value = node.props[key];
    return value === undefined ? fallback : Number(value) || 0;
  }

  function layoutPositioner(node) {
    const children = visibleChildren(node);
    const spacing = Number(node.props.spacing) || 0;
    let x = 0;
    let y = 0;
    let rowHeight = 0;
    const columns = Math.max(1, Number(node.props.columns) || 0);
    const columnSpacing = Number(node.props.columnSpacing) || spacing;
    const rowSpacing = Number(node.props.rowSpacing) || spacing;
    children.forEach((child, index) => {
      computeBox(child, node.geom.x, node.geom.y, node.geom.width, node.geom.height);
      if (node.type === "Row") {
        child.geom.x = node.geom.x + x;
        child.geom.y = node.geom.y;
        x += effectiveWidth(child) + spacing;
      } else if (node.type === "Column") {
        child.geom.x = node.geom.x;
        child.geom.y = node.geom.y + y;
        y += effectiveHeight(child) + spacing;
      } else {
        if (index % columns === 0 && index > 0) {
          x = 0;
          y += rowHeight + rowSpacing;
          rowHeight = 0;
        }
        child.geom.x = node.geom.x + x;
        child.geom.y = node.geom.y + y;
        x += effectiveWidth(child) + columnSpacing;
        rowHeight = Math.max(rowHeight, effectiveHeight(child));
      }
      layoutContents(child);
    });
  }

  function layoutWithBindings() {
    for (let pass = 0; pass < 8; pass += 1) {
      layoutAll();
      if (!dirtyBindings.size) return;
      flushBindings();
    }
    layoutAll();
  }

  function layoutAll() {
    if (!rootNode) return;
    computeSizes(rootNode);
    layoutNode(rootNode, 0, 0, effectiveWidth(rootNode), effectiveHeight(rootNode));
  }

  // -------------------------------------------------------------------------
  // Rendering
  // -------------------------------------------------------------------------

  function attachElement(node) {
    if (!node.element) return;
    let parent = node.parent;
    while (parent && !parent.element) parent = parent.parent;
    const target = parent && parent.element ? parent.element : documentRoot;
    if (target && node.element.parentNode !== target) target.appendChild(node.element);
  }

  function renderNode(node) {
    if (!VISUAL_TYPES.has(node.type)) {
      for (const child of node.children) renderNode(child);
      return;
    }
    if (node.type === "Window" || node.type === "ApplicationWindow") {
      renderWindow(node);
      for (const child of node.children) renderNode(child);
      return;
    }
    const element = node.ensureElement();
    if (!element) return;
    const style = element.style;
    const parent = node.parent;
    const offX = parent && parent.geom ? parent.geom.x : 0;
    const offY = parent && parent.geom ? parent.geom.y : 0;
    style.position = "absolute";
    style.left = `${node.geom.x - offX}px`;
    style.top = `${node.geom.y - offY}px`;
    style.width = `${node.geom.width}px`;
    style.height = `${node.geom.height}px`;
    style.boxSizing = "border-box";
    style.opacity = String(node.props.opacity === undefined ? 1 : node.props.opacity);
    style.zIndex = String(Number(node.props.z) || 0);
    style.display = node.props.visible === false ? "none" : "block";
    style.overflow = node.props.clip ? "hidden" : "visible";
    if (node.customName) style.pointerEvents = "none";
    style.transformOrigin = "0 0";
    style.transform = transformCss(node);

    if (node.type === "Rectangle") renderRectangle(node, style);
    else if (node.type === "Text") renderText(node, style);
    else if (node.type === "Image") renderImage(node, element, style);
    else if (node.type === "MouseArea") renderMouseArea(node, element, style);
    else if (node.type === "WebView") renderWebView(node, element, style);
    else if (node.type === "TextInput" || node.type === "TextEdit") {
      renderTextInput(node, element, style);
    } else if (node.type === "ListView" || node.type === "TreeView" || node.type === "Flickable")
      renderListView(node, element, style);
    else if (node.type === "ShaderEffect") {
      style.background = colorToCss(node.props.color || "#ffffff");
    }

    attachElement(node);
    for (const child of node.children) renderNode(child);
    for (const child of node.generated) renderNode(child);
  }

  function renderWindow(node) {
    if (!documentRoot) return;
    documentRoot.style.position = "relative";
    documentRoot.style.width = `${Math.max(1, node.geom.width)}px`;
    documentRoot.style.height = `${Math.max(1, node.geom.height)}px`;
    documentRoot.style.overflow = "hidden";
    documentRoot.style.background = colorToCss(node.props.color || "#ffffff");
    if (node.cssClass) documentRoot.classList.add(node.cssClass);
    syncFavicon(node);
  }

  function syncFavicon(node) {
    const icon = text(node.props.icon) || defaultFavicon;
    if (!icon || icon === lastFavicon) return;
    const doc = globalThis.document;
    if (!doc) return;
    let link = doc.querySelector ? doc.querySelector('link[rel~="icon"]') : null;
    if (!link) {
      if (!doc.head || typeof doc.createElement !== "function") return;
      link = doc.createElement("link");
      link.setAttribute("rel", "icon");
      doc.head.appendChild(link);
    }
    if (link.getAttribute("href") !== icon) link.setAttribute("href", icon);
    lastFavicon = icon;
  }

  function renderRectangle(node, style) {
    const gradient = asNode(node.props.gradient);
    if (gradient) {
      const stops = gradient.children
        .filter((child) => child.type === "GradientStop")
        .map((child) => [Number(child.props.position) || 0, child.props.color])
        .sort((left, right) => left[0] - right[0]);
      if (stops.length) {
        const direction = Number(gradient.props.orientation) === 1 ? "to right" : "to bottom";
        const stopCss = stops
          .map(([position, color]) => colorToCss(color) + " " + position * 100 + "%")
          .join(", ");
        style.background = "linear-gradient(" + direction + ", " + stopCss + ")";
        return;
      }
    }
    style.background = colorToCss(node.props.color || "#ffffff");
    style.borderRadius = `${Number(node.props.radius) || 0}px`;
    const borderWidth = Number(node.props["border.width"]) || 0;
    style.border =
      borderWidth > 0
        ? `${borderWidth}px solid ${colorToCss(node.props["border.color"] || "#000000")}`
        : "";
  }

  function renderText(node, style) {
    style.color = colorToCss(node.props.color || "#000000");
    style.fontSize = `${Number(node.props["font.pixelSize"]) || 16}px`;
    style.fontFamily = node.props["font.family"] || "sans-serif";
    style.fontWeight = node.props["font.bold"]
      ? "700"
      : String(Number(node.props["font.weight"]) || 400);
    style.fontStyle = node.props["font.italic"] ? "italic" : "normal";
    style.lineHeight = String(Number(node.props.lineHeight) || 1.25);
    style.whiteSpace = Number(node.props.wrapMode) ? "pre-wrap" : "pre";
    const alignment = Number(node.props.horizontalAlignment) || 0;
    style.textAlign = alignment & 0x2 ? "right" : alignment & 0x4 ? "center" : "left";
    const vertical = Number(node.props.verticalAlignment) || 0;
    style.display = "flex";
    style.flexDirection = "column";
    style.justifyContent = vertical & 0x40 ? "flex-end" : vertical & 0x80 ? "center" : "flex-start";
    style.overflow = "hidden";
    style.pointerEvents = "none";
    const value = text(node.props.text);
    if ((Number(node.props.textFormat) || 0) === 1) {
      if (node.element._qmlrsHtml !== value) {
        node.element.innerHTML = value;
        node.element._qmlrsHtml = value;
      }
    } else if (node.element.textContent !== value) {
      node.element.textContent = value;
    }
  }

  function renderImage(node, element, style) {
    const fillMode = Number(node.props.fillMode) || 0;
    style.objectFit =
      fillMode === 1 ? "contain" : fillMode === 2 ? "cover" : fillMode === 3 ? "none" : "fill";
    const source = text(node.props.source);
    if (source && element.getAttribute("src") !== source) {
      element.setAttribute("src", source);
      element.onload = () => {
        node.naturalWidth = element.naturalWidth || 0;
        node.naturalHeight = element.naturalHeight || 0;
        requestRender();
      };
    }
  }

  function webViewLoadRequest(node, status, errorString, urlOverride) {
    return {
      url: urlOverride !== undefined ? urlOverride : text(node.props.url),
      status,
      errorString: errorString || "",
    };
  }

  function webViewStartLoad(node, url, pushHistory) {
    if (pushHistory) {
      let history = node._webviewHistory;
      if (!history) history = node._webviewHistory = [];
      const index = typeof node._webviewHistoryIndex === "number" ? node._webviewHistoryIndex : -1;
      history.splice(index + 1);
      if (!history.length || history[history.length - 1] !== url) history.push(url);
      node._webviewHistoryIndex = history.length - 1;
    }
    node.store("loading", true, { silent: true });
    node.store("loadProgress", 0);
    node.store("canGoBack", Boolean(node._webviewHistoryIndex > 0));
    node.store(
      "canGoForward",
      Boolean(node._webviewHistoryIndex < (node._webviewHistory || []).length - 1),
    );
    node.emit("loadingChanged", webViewLoadRequest(node, WEBVIEW_STARTED, "", url));
    requestRender();
  }

  function webViewLoaded(node, element) {
    let title = text(node.props.title);
    let hasTitle = false;
    let href = "";
    try {
      const win = element.contentWindow;
      const doc = element.contentDocument || (win && win.document);
      if (doc && typeof doc.title === "string") {
        title = doc.title;
        hasTitle = true;
      }
      if (win && win.location && typeof win.location.href === "string") {
        href = win.location.href;
      }
    } catch (_) {
      // Cross-origin documents cannot be inspected; rely on our own history
      // bookkeeping and the load event itself.
    }
    if (href && href !== "about:blank" && href !== "about:srcdoc" && !node._webviewHtmlActive) {
      if (text(node.props.url) !== href) {
        node._webviewSrc = href;
        node.store("url", href);
      }
    }
    node.store("loading", false, { silent: true });
    node.store("loadProgress", 100);
    node.store("canGoBack", Boolean(node._webviewHistoryIndex > 0));
    node.store(
      "canGoForward",
      Boolean(node._webviewHistoryIndex < (node._webviewHistory || []).length - 1),
    );
    if (hasTitle) node.store("title", title);
    const loadedUrl = node._webviewHtmlActive
      ? node._webviewLastBase || text(node.props.url) || "about:blank"
      : href || text(node.props.url);
    node.emit("loadingChanged", webViewLoadRequest(node, WEBVIEW_SUCCEEDED, "", loadedUrl));
    requestRender();
  }

  function clearWebViewSrcdoc(element) {
    if (!element) return;
    // `srcdoc` overrides `src` while the attribute is present, so it must be
    // removed before navigating to a URL.
    if (typeof element.removeAttribute === "function") {
      element.removeAttribute("srcdoc");
    } else {
      element.srcdoc = "";
    }
  }

  function renderWebView(node, element, style) {
    style.background = colorToCss(node.props.backgroundColor || "#ffffff");
    style.border = "0";
    style.overflow = "hidden";
    style.pointerEvents = "auto";
    if (!node._webviewBound) {
      node._webviewBound = true;
      element.addEventListener("load", () => webViewLoaded(node, element));
      element.addEventListener("error", () => {
        node.store("loading", false, { silent: true });
        node.emit("loadingChanged", webViewLoadRequest(node, WEBVIEW_FAILED, "Failed to load"));
        requestRender();
      });
    }
    const url = text(node.props.url);
    if (node._webviewSrc !== url) {
      node._webviewSrc = url;
      node._webviewHtmlActive = false;
      clearWebViewSrcdoc(element);
      if (url) {
        if (element.getAttribute("src") !== url) element.setAttribute("src", url);
        webViewStartLoad(node, url, true);
      }
    }
  }

  function loadWebViewHtml(node, html, baseUrl) {
    const element = node.ensureElement();
    node._webviewHtmlActive = true;
    node._webviewSrc = text(node.props.url);
    node._webviewLastHtml = html;
    node._webviewLastBase = baseUrl;
    let documentHtml = html;
    if (baseUrl) {
      const escaped = baseUrl
        .replace(/&/g, "&amp;")
        .replace(/"/g, "&quot;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;");
      documentHtml = `<base href="${escaped}">${html}`;
    }
    if (element) {
      if (typeof element.removeAttribute === "function") element.removeAttribute("src");
      element.srcdoc = documentHtml;
    }
    webViewStartLoad(node, baseUrl || text(node.props.url) || "about:blank", false);
    requestRender();
  }

  function reloadWebView(node) {
    if (node._webviewHtmlActive) {
      loadWebViewHtml(node, node._webviewLastHtml || "", node._webviewLastBase || "");
      return;
    }
    const element = node.ensureElement();
    try {
      const win = element && element.contentWindow;
      if (win && win.location && typeof win.location.reload === "function") {
        win.location.reload();
        webViewStartLoad(node, text(node.props.url), false);
        return;
      }
    } catch (_) {
      // Fall back to re-navigating the iframe.
    }
    const src = element && element.getAttribute("src");
    if (src) {
      node._webviewSrc = src;
      node._webviewHtmlActive = false;
      clearWebViewSrcdoc(element);
      element.setAttribute("src", src);
      webViewStartLoad(node, src, false);
    }
  }

  function stopWebView(node) {
    const element = node.ensureElement();
    try {
      const win = element && element.contentWindow;
      if (win && typeof win.stop === "function") win.stop();
    } catch (_) {
      // Cross-origin windows cannot be controlled.
    }
    node.store("loading", false, { silent: true });
    node.emit("loadingChanged", webViewLoadRequest(node, WEBVIEW_STOPPED, ""));
    requestRender();
  }

  function webViewGo(node, delta) {
    const history = node._webviewHistory || [];
    const index = node._webviewHistoryIndex;
    if (typeof index === "number" && index + delta >= 0 && index + delta < history.length) {
      node._webviewHistoryIndex = index + delta;
      const url = history[node._webviewHistoryIndex];
      const element = node.ensureElement();
      node._webviewHtmlActive = false;
      node._webviewSrc = url;
      clearWebViewSrcdoc(element);
      if (element) element.setAttribute("src", url);
      node.store("url", url);
      webViewStartLoad(node, url, false);
      return;
    }
    try {
      const win = node.ensureElement()?.contentWindow;
      if (win && win.history) {
        if (delta < 0) win.history.back();
        else win.history.forward();
      }
    } catch (_) {
      // Cross-origin history is not accessible.
    }
  }

  function runWebViewJavaScript(node, script, callback) {
    let result;
    try {
      const element = node.ensureElement();
      const win = element && element.contentWindow;
      result = win ? win.eval(String(script)) : undefined;
    } catch (error) {
      result = undefined;
      console.warn("qmlrs: WebView.runJavaScript failed (cross-origin or unavailable):", error);
    }
    if (typeof callback === "function") {
      try {
        callback(result);
      } catch (error) {
        reportError(error, "in WebView.runJavaScript callback");
      }
    }
  }

  function isEffectivelyEnabled(node) {
    for (let current = node; current; current = current.parent) {
      if (current.props.enabled === false) return false;
    }
    return true;
  }

  function renderMouseArea(node, element, style) {
    style.background = "transparent";
    // Qt.NoButton makes a MouseArea hover-only.  The overlay must not block
    // clicks on the items below it, so it becomes transparent to pointer
    // events and hover is tracked on the parent (which contains the whole
    // area the overlay fills).
    const hoverOnly = Number(node.props.acceptedButtons) === 0;
    style.pointerEvents = hoverOnly ? "none" : "auto";
    style.cursor = cursorName(Number(node.props.cursorShape) || 0);
    if (node._listeners) return;
    node._listeners = true;
    if (hoverOnly) {
      const host = node.parent && node.parent.element;
      if (host) {
        const tracked = host._qmlrsHoverOnly || [];
        if (!host._qmlrsHoverOnly) {
          host._qmlrsHoverOnly = tracked;
          host.addEventListener("pointerenter", () => {
            for (const area of tracked) {
              area.set("containsMouse", true);
              if (area.props.hoverEnabled) area.emit("entered");
            }
          });
          host.addEventListener("pointerleave", () => {
            for (const area of tracked) {
              area.set("containsMouse", false);
              if (area.props.hoverEnabled) area.emit("exited");
            }
          });
        }
        tracked.push(node);
        return;
      }
    }
    element.addEventListener("pointermove", (event) => {
      const mouse = mouseEvent(node, element, event);
      node.store("mouseX", mouse.x);
      node.store("mouseY", mouse.y);
      if (node.props.hoverEnabled) node.emit("positionChanged", mouse);
    });
    element.addEventListener("pointerdown", (event) => {
      if (!isEffectivelyEnabled(node)) return;
      node._pointerDown = true;
      const mouse = mouseEvent(node, element, event);
      node.store("mouseX", mouse.x);
      node.store("mouseY", mouse.y);
      node.store("pressed", true);
      node.emit("pressed", mouse);
      if (element.setPointerCapture) element.setPointerCapture(event.pointerId);
      event.stopPropagation();
    });
    element.addEventListener("pointerup", (event) => {
      const wasDown = node._pointerDown && isEffectivelyEnabled(node);
      node._pointerDown = false;
      const mouse = mouseEvent(node, element, event);
      node.store("mouseX", mouse.x);
      node.store("mouseY", mouse.y);
      node.store("pressed", false);
      node.emit("released", mouse);
      if (wasDown) node.emit("clicked", mouse);
      event.stopPropagation();
    });
    element.addEventListener("pointerenter", () => {
      if (!node.props.hoverEnabled) return;
      node.set("containsMouse", true);
      node.emit("entered");
    });
    element.addEventListener("pointerleave", () => {
      if (!node.props.hoverEnabled) return;
      node.set("containsMouse", false);
      node.emit("exited");
    });
  }

  function mouseEvent(node, element, event) {
    const bounds = element.getBoundingClientRect
      ? element.getBoundingClientRect()
      : { left: 0, top: 0 };
    return {
      x: event.clientX - bounds.left,
      y: event.clientY - bounds.top,
      button: event.button,
      buttons: event.buttons,
      accepted: true,
    };
  }

  function cursorName(shape) {
    if (shape === 2) return "crosshair";
    if (shape === 3) return "wait";
    if (shape === 4) return "text";
    if (shape === 5 || shape === 11) return "ns-resize";
    if (shape === 6 || shape === 12) return "ew-resize";
    if (shape === 7) return "nwse-resize";
    if (shape === 8) return "nesw-resize";
    if (shape === 9) return "move";
    if (shape === 10) return "none";
    if (shape === 13) return "pointer";
    if (shape === 14) return "not-allowed";
    if (shape === 15) return "help";
    if (shape === 16) return "progress";
    if (shape === 17) return "grab";
    if (shape === 18) return "grabbing";
    if (shape === 19) return "copy";
    if (shape === 20) return "move";
    if (shape === 21) return "alias";
    return "default";
  }

  function textInputElement(node) {
    return node._input || node.element;
  }

  function replaceTextInputSelection(node, replacement) {
    const input = textInputElement(node);
    if (!input) return;
    const value = String(input.value || "");
    const start = input.selectionStart ?? value.length;
    const end = input.selectionEnd ?? start;
    const next = value.substring(0, start) + replacement + value.substring(end);
    input.value = next;
    node.set("text", next);
    const cursor = start + replacement.length;
    input.selectionStart = input.selectionEnd = cursor;
  }

  function selectTextInput(node) {
    const input = textInputElement(node);
    if (!input) return;
    input.focus();
    input.select();
  }

  function copyTextInputSelection(node) {
    const input = textInputElement(node);
    if (!input) return;
    const value = String(input.value || "");
    const start = input.selectionStart ?? 0;
    const end = input.selectionEnd ?? start;
    const selected = value.substring(start, end);
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(selected).catch(() => {});
    }
  }

  function cutTextInputSelection(node) {
    const input = textInputElement(node);
    if (!input || input.readOnly) return;
    copyTextInputSelection(node);
    replaceTextInputSelection(node, "");
  }

  function pasteTextInput(node) {
    const input = textInputElement(node);
    if (!input || input.readOnly) return;
    if (!navigator.clipboard || !navigator.clipboard.readText) return;
    navigator.clipboard
      .readText()
      .then((clipboard) => {
        if (!clipboard) return;
        const value = node.type === "TextInput" ? clipboard.replace(/\r\n?/g, " ") : clipboard;
        replaceTextInputSelection(node, value);
      })
      .catch(() => {});
  }

  function renderTextInput(node, element, style) {
    const input = node._input || element;
    const color = colorToCss(node.props.color || "#000000");
    const fontSize = `${Number(node.props["font.pixelSize"]) || 16}px`;
    const fontFamily = node.props["font.family"] || "sans-serif";
    const fontWeight = node.props["font.bold"] ? "700" : "400";
    const fontStyle = node.props["font.italic"] ? "italic" : "normal";
    const alignment = Number(node.props.horizontalAlignment) || 0;

    style.color = color;
    style.fontSize = fontSize;
    style.fontFamily = fontFamily;
    style.fontWeight = fontWeight;
    style.fontStyle = fontStyle;
    style.background = "transparent";
    style.border = "none";
    style.outline = "none";
    style.padding = "0";
    style.textAlign = alignment & 0x2 ? "right" : alignment & 0x4 ? "center" : "left";

    if (node._input) {
      input.style.fontSize = fontSize;
      input.style.fontFamily = fontFamily;
      input.style.fontWeight = fontWeight;
      input.style.fontStyle = fontStyle;
      input.style.textAlign = style.textAlign;
      input.style.lineHeight = "1.25";
    }

    input.readOnly = Boolean(node.props.readOnly);
    input.placeholder = text(node.props.placeholderText);
    const value = text(node.props.text);
    if (input.value !== value) input.value = value;

    if (node._listeners) return;
    node._listeners = true;
    input.addEventListener("input", () => node.set("text", input.value));
    input.addEventListener("keydown", (event) => {
      if (event.key === "Enter" && node.type === "TextInput") {
        node.emit("accepted");
        event.stopPropagation();
      } else if (event.key === "Tab" && node.type === "TextEdit") {
        event.preventDefault();
        const start = input.selectionStart || 0;
        const end = input.selectionEnd || start;
        const next = input.value.substring(0, start) + "    " + input.value.substring(end);
        node.set("text", next);
        input.value = next;
        input.selectionStart = input.selectionEnd = start + 4;
      }
    });
    input.addEventListener("focus", () => node.set("activeFocus", true));
    input.addEventListener("blur", () => node.set("activeFocus", false));
  }

  function renderListView(node, element, style) {
    const scrollable = node.type === "Flickable";
    style.overflow = scrollable && node.props.clip === false ? "visible" : "hidden";
    if (node._listeners) return;
    node._listeners = true;
    element.addEventListener(
      "wheel",
      (event) => {
        const contentHeight = Number(node.props.contentHeight) || 0;
        const max = Math.max(0, contentHeight - node.geom.height);
        node.set(
          "contentY",
          Math.max(0, Math.min(max, (Number(node.props.contentY) || 0) + event.deltaY)),
        );
        event.preventDefault();
      },
      { passive: false },
    );
    if (!scrollable) return;
    // Mouse/touch dragging scrolls the content, but only when the press targets
    // the Flickable itself so child MouseAreas keep receiving their clicks.
    let drag = null;
    element.addEventListener("pointerdown", (event) => {
      if (node.props.interactive === false || event.target !== element) return;
      drag = {
        x: event.clientX,
        y: event.clientY,
        contentX: Number(node.props.contentX) || 0,
        contentY: Number(node.props.contentY) || 0,
      };
      if (element.setPointerCapture) element.setPointerCapture(event.pointerId);
    });
    element.addEventListener("pointermove", (event) => {
      if (!drag) return;
      const maxX = Math.max(0, (Number(node.props.contentWidth) || 0) - node.geom.width);
      const maxY = Math.max(0, (Number(node.props.contentHeight) || 0) - node.geom.height);
      node.set("contentX", Math.max(0, Math.min(maxX, drag.contentX - (event.clientX - drag.x))));
      node.set("contentY", Math.max(0, Math.min(maxY, drag.contentY - (event.clientY - drag.y))));
    });
    const endDrag = () => {
      drag = null;
    };
    element.addEventListener("pointerup", endDrag);
    element.addEventListener("pointercancel", endDrag);
  }

  function transformCss(node) {
    const width = node.geom.width || effectiveWidth(node);
    const height = node.geom.height || effectiveHeight(node);
    let matrix = identity();
    const rotation = Number(node.props.rotation) || 0;
    const scale = Number(node.props.scale) || 1;
    if (rotation || scale !== 1) {
      matrix = multiply(matrix, translation(-width / 2, -height / 2));
      matrix = multiply(matrix, rotationMatrix(rotation));
      matrix = multiply(matrix, scaleMatrix(scale, scale));
      matrix = multiply(matrix, translation(width / 2, height / 2));
    }
    for (const resource of node.resources) {
      if (resource.type === "Rotation") {
        const originX = Number(resource.props["origin.x"]) || 0;
        const originY = Number(resource.props["origin.y"]) || 0;
        matrix = multiply(matrix, translation(-originX, -originY));
        matrix = multiply(matrix, rotationMatrix(Number(resource.props.angle) || 0));
        matrix = multiply(matrix, translation(originX, originY));
      } else if (resource.type === "Scale") {
        const originX = Number(resource.props["origin.x"]) || 0;
        const originY = Number(resource.props["origin.y"]) || 0;
        matrix = multiply(matrix, translation(-originX, -originY));
        matrix = multiply(
          matrix,
          scaleMatrix(Number(resource.props.xScale) || 1, Number(resource.props.yScale) || 1),
        );
        matrix = multiply(matrix, translation(originX, originY));
      } else if (resource.type === "Translate") {
        matrix = multiply(
          matrix,
          translation(Number(resource.props.x) || 0, Number(resource.props.y) || 0),
        );
      }
    }
    if (
      matrix[0] === 1 &&
      matrix[1] === 0 &&
      matrix[2] === 0 &&
      matrix[3] === 1 &&
      matrix[4] === 0 &&
      matrix[5] === 0
    ) {
      return "none";
    }
    return `matrix(${matrix.map((value) => Number(value.toFixed(5))).join(",")})`;
  }

  function identity() {
    return [1, 0, 0, 1, 0, 0];
  }
  function translation(x, y) {
    return [1, 0, 0, 1, x, y];
  }
  function rotationMatrix(degrees) {
    const radians = (degrees * Math.PI) / 180;
    const sin = Math.sin(radians);
    const cos = Math.cos(radians);
    return [cos, sin, -sin, cos, 0, 0];
  }
  function scaleMatrix(x, y) {
    return [x, 0, 0, y, 0, 0];
  }
  function multiply(first, second) {
    const [a0, b0, c0, d0, e0, f0] = first;
    const [a1, b1, c1, d1, e1, f1] = second;
    return [
      a1 * a0 + c1 * b0,
      b1 * a0 + d1 * b0,
      a1 * c0 + c1 * d0,
      b1 * c0 + d1 * d0,
      a1 * e0 + c1 * f0 + e1,
      b1 * e0 + d1 * f0 + f1,
    ];
  }

  // -------------------------------------------------------------------------
  // Handlers
  // -------------------------------------------------------------------------

  function executeHandler(node, handler, args) {
    const scope = node.scope(null, handler.scopeInstance || null);
    const names = handler.params?.length ? handler.params : signalParams(handler.signal);
    for (let index = 0; index < names.length; index += 1) {
      defineValue(scope, names[index], args[index]);
    }
    const previous = tracking;
    tracking = null;
    try {
      handler.compiled.call(node.proxy, scope);
    } catch (error) {
      reportError(error, `in signal handler on ${node.type}`);
    } finally {
      tracking = previous;
    }
  }

  function signalParams(signal) {
    if (["clicked", "pressed", "released", "positionChanged"].includes(signal)) return ["mouse"];
    if (signal === "loadingChanged") return ["loadRequest"];
    if (signal === "titleChanged") return ["title"];
    if (signal === "urlChanged") return ["url"];
    if (signal === "loadProgressChanged") return ["loadProgress"];
    if (signal === "httpUserAgentChanged") return ["userAgent"];
    if (signal === "cookieAdded" || signal === "cookieRemoved") return ["domain", "name"];
    return [];
  }

  // -------------------------------------------------------------------------
  // Animations
  // -------------------------------------------------------------------------

  function startAnimation(node) {
    if (!node.initialized || node.animState) return;
    const state = { active: true, node, tweens: [], owner: node.uid };
    node.animState = state;
    runAnimation(node, state, () => {
      state.active = false;
      node.animState = null;
      releaseAnimationBindings(state.owner);
      node.props.running = false;
      requestRender();
    });
  }

  function stopAnimation(node) {
    if (!node.animState) return;
    node.animState.active = false;
    for (const tween of node.animState.tweens) tweens.delete(tween);
    releaseAnimationBindings(node.animState.owner);
    node.animState = null;
  }

  function runAnimation(node, state, done) {
    if (!state.owner) state.owner = node.uid;
    if (
      ANIMATIONS.has(node.type) &&
      (node.type === "SequentialAnimation" || node.type === "ParallelAnimation")
    ) {
      runGroup(node, state, done);
    } else {
      runSimpleAnimation(node, state, done);
    }
  }

  function runGroup(group, state, done) {
    const children = group.children.filter((child) => ANIMATIONS.has(child.type));
    const loops = group.props.loops === undefined ? 1 : Number(group.props.loops);
    let iteration = 0;
    const runOnce = (finished) => {
      if (!state.active) return;
      if (!children.length) {
        finished();
        return;
      }
      if (group.type === "SequentialAnimation") {
        const next = (index) => {
          if (!state.active) return;
          if (index >= children.length) {
            finished();
            return;
          }
          runChild(group, state, children[index], () => next(index + 1));
        };
        next(0);
      } else {
        let pending = children.length;
        for (const child of children) {
          runChild(group, state, child, () => {
            pending -= 1;
            if (pending === 0) finished();
          });
        }
      }
    };
    const loop = () => {
      if (!state.active) return;
      runOnce(() => {
        if (!state.active) return;
        iteration += 1;
        if (loops === -1 || iteration < loops) loop();
        else done();
      });
    };
    loop();
  }

  function runChild(group, state, child, done) {
    const childState = { active: true, node: child, tweens: [], owner: state.owner };
    child.animState = childState;
    runAnimation(child, childState, () => {
      childState.active = false;
      child.animState = null;
      done();
    });
  }

  function runSimpleAnimation(node, state, done) {
    const targets = animationTargets(node);
    if (!targets.length) {
      done();
      return;
    }
    const duration = Math.max(0, Number(node.props.duration) || 0);
    const delay = Math.max(0, Number(node.props.delay) || 0);
    const loops = node.props.loops === undefined ? 1 : Number(node.props.loops);
    const easing = Number(node.props.easing) || 0;
    const color =
      node.type === "ColorAnimation" ||
      targets.some(({ target, property }) => parseColor(target.props[property]) !== null);
    let iteration = 0;

    const startIteration = () => {
      if (!state.active) return;
      for (const tween of state.tweens) tweens.delete(tween);
      state.tweens = [];
      for (const { target, property } of targets) {
        acquireAnimationBinding(state.owner, target, property);
      }
      let pending = targets.length;
      const start = performance.now() + delay;
      for (const { target, property } of targets) {
        const current = target.props[property];
        const from =
          node.props.from === undefined || node.props.from === null ? current : node.props.from;
        const to = node.props.to === undefined ? current : node.props.to;
        const tween = {
          target,
          property,
          from,
          to,
          start,
          duration,
          easing,
          color,
          done: false,
          onDone: () => {
            pending -= 1;
            if (pending === 0 && state.active) {
              iteration += 1;
              if (loops === -1 || iteration < loops) {
                startIteration();
              } else {
                done();
              }
            }
          },
        };
        tweens.add(tween);
        state.tweens.push(tween);
      }
      if (duration === 0) {
        for (const tween of state.tweens) {
          if (!tween.done) {
            tween.done = true;
            tween.onDone();
          }
        }
      }
    };
    startIteration();
  }

  function animationTargets(node) {
    const target = asNode(node.props.target);
    if (!target) return [];
    return text(node.props.property || node.props.properties || "")
      .split(",")
      .map((property) => property.trim())
      .filter(Boolean)
      .map((property) => ({ target, property }));
  }

  function startBehavior(target, property, value, behavior) {
    const animation = behavior.children.find((child) => ANIMATIONS.has(child.type));
    const from = target.props[property];
    const duration = Math.max(0, Number(animation ? animation.props.duration : 200) || 0);
    const easing = Number(animation ? animation.props.easing : 5) || 0;
    for (const tween of tweens) {
      if (tween.target === target && tween.property === property) {
        tweens.delete(tween);
        if (tween.state) tween.state.tweens = tween.state.tweens.filter((item) => item !== tween);
      }
    }
    const tween = {
      target,
      property,
      from,
      to: value,
      start: performance.now(),
      duration,
      easing,
      color: parseColor(from) !== null && parseColor(value) !== null,
      behavior: true,
      done: false,
      state: null,
    };
    tweens.add(tween);
    requestRender();
  }

  function acquireAnimationBinding(owner, target, property) {
    const key = `${target.uid}\u0000${property}`;
    let capture = animationBindingCaptures.get(key);
    if (!capture) {
      const binding = target.bindings.get(property);
      if (binding) target.removeBinding(binding);
      capture = {
        target,
        property,
        binding: binding
          ? {
              source: binding.source,
              scopeNode: binding.scopeNode,
              scopeInstance: binding.scopeInstance,
              stateOwner: binding.stateOwner,
            }
          : null,
        owners: new Set(),
      };
      animationBindingCaptures.set(key, capture);
    }
    capture.owners.add(owner);
  }

  function releaseAnimationBindings(owner) {
    for (const [key, capture] of [...animationBindingCaptures]) {
      if (!capture.owners.has(owner)) continue;
      capture.owners.delete(owner);
      if (capture.owners.size) continue;
      animationBindingCaptures.delete(key);
      const { target, property, binding } = capture;
      if (!binding || target.bindings.has(property)) continue;
      if (binding.stateOwner && !stateOwns(binding.stateOwner, target, property)) continue;
      target.addBinding(property, binding.source, {
        scopeNode: binding.scopeNode,
        scopeInstance: binding.scopeInstance,
        stateOwner: binding.stateOwner,
      });
    }
  }

  function updateTweens(now) {
    for (const tween of [...tweens]) {
      if (tween.done) continue;
      if (now < tween.start) continue;
      const t = tween.duration <= 0 ? 1 : Math.min(1, (now - tween.start) / tween.duration);
      const eased = ease(tween.easing, t);
      let value;
      if (tween.color) {
        const from = parseColor(tween.from) || [0, 0, 0, 255];
        const to = parseColor(tween.to) || [0, 0, 0, 255];
        value =
          `rgba(${Math.round(from[0] + (to[0] - from[0]) * eased)},` +
          `${Math.round(from[1] + (to[1] - from[1]) * eased)},` +
          `${Math.round(from[2] + (to[2] - from[2]) * eased)},` +
          `${((from[3] + (to[3] - from[3]) * eased) / 255).toFixed(3)})`;
      } else {
        value = Number(tween.from) + (Number(tween.to) - Number(tween.from)) * eased;
      }
      tween.target.store(tween.property, value, {
        fromAnimation: true,
        silent: true,
      });
      if (t >= 1) {
        tween.done = true;
        tweens.delete(tween);
        activateTweenBinding(tween);
        if (tween.onDone) tween.onDone();
        else requestRender();
      }
    }
  }

  function startFrameLoop() {
    if (frameLoopStarted || typeof globalThis.requestAnimationFrame !== "function") return;
    frameLoopStarted = true;
    let lastFpsUpdate = performance.now();
    let frames = 0;
    const tick = (now) => {
      globalThis.requestAnimationFrame(tick);
      updateTweens(now);
      frames += 1;
      if (now - lastFpsUpdate >= 500) {
        const fps = Math.round((frames * 1000) / (now - lastFpsUpdate));
        for (const animation of frameAnimations) {
          animation.store("fps", fps, { silent: true });
        }
        frames = 0;
        lastFpsUpdate = now;
      }
      if (renderRequested) render();
    };
    globalThis.requestAnimationFrame(tick);
  }

  // -------------------------------------------------------------------------
  // States (basic PropertyChanges support)
  // -------------------------------------------------------------------------

  function applyState(node, stateName) {
    const states = node.props.states;
    if (!Array.isArray(states)) return;
    releaseStateBindings(node);
    if (node._stateRestores) {
      for (const restore of node._stateRestores) {
        cancelTweens(restore.target, restore.name);
        if (restore.source) {
          restore.target.addBinding(restore.name, restore.source, {
            scopeNode: restore.scopeNode,
            scopeInstance: restore.scopeInstance,
          });
        } else {
          restore.target.set(restore.name, restore.value, { fromAnimation: true });
        }
      }
      node._stateRestores = null;
    }
    const previousName = node._activeStateName || "";
    node._activeStateName = stateName;
    if (!stateName) return;
    const state = findState(node, stateName);
    if (!state) return;

    const restores = new Map();
    const changes = new Map();
    const scripts = [];
    for (const current of stateChain(node, state)) {
      for (const change of current.children) {
        if (change.type === "StateChangeScript") {
          scripts.push(change);
          continue;
        }
        if (change.type !== "PropertyChanges") continue;
        const target = asNode(change.props.target) || node;
        const restoreEntryValues = change.props.restoreEntryValues !== false;
        for (const [name, value] of change.def.a || []) {
          if (name === "target" || value.e === undefined) continue;
          const key = `${target.uid}\u0000${name}`;
          const existing = changes.get(key);
          if (existing) {
            existing.source = value.e;
            existing.scopeNode = change;
            existing.scopeInstance = null;
            existing.restoreEntryValues = restoreEntryValues;
            continue;
          }
          const binding = target.bindings.get(name);
          if (restoreEntryValues) {
            restores.set(key, {
              target,
              name,
              source: binding ? binding.source : null,
              scopeNode: binding ? binding.scopeNode : null,
              scopeInstance: binding ? binding.scopeInstance : null,
              value: target.props[name],
            });
          }
          cancelTweens(target, name);
          changes.set(key, {
            target,
            name,
            previous: target.props[name],
            source: value.e,
            scopeNode: change,
            scopeInstance: null,
            restoreEntryValues,
          });
          if (binding) target.removeBinding(binding);
        }
      }
    }
    node._stateRestores = [...changes.entries()]
      .filter(([, change]) => change.restoreEntryValues)
      .map(([key]) => restores.get(key))
      .filter(Boolean);
    node._stateOwned = [...changes.values()].map(({ target, name }) => ({ target, name }));

    const transition = findTransition(node, previousName, stateName);
    const animations = transition?.children.filter((child) => ANIMATIONS.has(child.type)) || [];
    for (const change of changes.values()) {
      const animation =
        animations.find((candidate) => animationMatches(candidate, change.name)) ||
        animations.find(
          (candidate) => !text(candidate.props.property) && !text(candidate.props.properties),
        );
      const value = evaluateExpression(change.scopeNode, change.source);
      if (
        animation &&
        (parseColor(change.previous) !== null || typeof change.previous === "number") &&
        (parseColor(value) !== null || typeof value === "number")
      ) {
        startTween(change.target, change.name, change.previous, value, animation, {
          activateBinding: {
            source: change.source,
            scopeNode: change.scopeNode,
            scopeInstance: change.scopeInstance,
            stateOwner: node,
          },
        });
      } else {
        change.target.addBinding(change.name, change.source, {
          scopeNode: change.scopeNode,
          scopeInstance: change.scopeInstance,
          stateOwner: node,
        });
      }
    }
    for (const script of scripts) runStateChangeScript(script);
  }

  function cancelTweens(target, property) {
    for (const tween of [...tweens]) {
      if (tween.target !== target || tween.property !== property) continue;
      tweens.delete(tween);
      if (tween.state) {
        tween.state.tweens = tween.state.tweens.filter((item) => item !== tween);
      }
    }
  }

  function stateOwns(node, target, property) {
    return Boolean(
      node &&
      node._stateOwned &&
      node._stateOwned.some((entry) => entry.target === target && entry.name === property),
    );
  }

  function releaseStateBindings(node) {
    if (!node._stateOwned) return;
    for (const { target, name } of node._stateOwned) {
      cancelTweens(target, name);
      const binding = target.bindings.get(name);
      if (binding && binding.stateOwner === node) target.removeBinding(binding);
    }
    node._stateOwned = null;
  }

  function activateTweenBinding(tween) {
    const binding = tween.activateBinding;
    if (!binding) return;
    if (!stateOwns(binding.stateOwner, tween.target, tween.property)) return;
    tween.target.addBinding(tween.property, binding.source, {
      scopeNode: binding.scopeNode,
      scopeInstance: binding.scopeInstance,
      stateOwner: binding.stateOwner,
    });
  }

  function findState(node, name) {
    const states = node.props.states;
    if (!Array.isArray(states) || !name) return null;
    return (
      states
        .map(asNode)
        .find((state) => state && state.type === "State" && text(state.props.name) === name) || null
    );
  }

  function stateChain(node, state) {
    const chain = [];
    const seen = new Set();
    let current = state;
    while (current) {
      const name = text(current.props.name);
      if (name && seen.has(name)) break;
      if (name) seen.add(name);
      chain.push(current);
      const extend = text(current.props.extend);
      current = extend ? findState(node, extend) : null;
    }
    chain.reverse();
    return chain;
  }

  function runStateChangeScript(script) {
    const name = text(script.props.name);
    try {
      const raw = script.props.script;
      if (raw !== undefined) {
        const source = text(raw);
        if (source.trim()) compileStatements(source).call(script.proxy, script.scope());
        return;
      }
      const expression = script.props.source;
      if (expression === undefined) return;
      const code = evaluateExpression(script, text(expression));
      if (typeof code === "string" && code.trim()) {
        compileStatements(code).call(script.proxy, script.scope());
      }
    } catch (error) {
      reportError(error, `in StateChangeScript${name ? ` ${name}` : ""}`);
    }
  }

  function findTransition(node, from, to) {
    const transitions = node.props.transitions;
    if (!Array.isArray(transitions)) return null;
    return (
      transitions.map(asNode).find((transition) => {
        if (!transition) return false;
        const transitionFrom = text(transition.props.from) || "*";
        const transitionTo = text(transition.props.to) || "*";
        return (
          (transitionFrom === "*" || transitionFrom === from) &&
          (transitionTo === "*" || transitionTo === to)
        );
      }) || null
    );
  }

  function animationMatches(animation, property) {
    const names = `${text(animation.props.property)},${text(animation.props.properties)}`;
    return names
      .split(",")
      .map((name) => name.trim())
      .filter(Boolean)
      .includes(property);
  }

  function startTween(target, property, from, to, animation, options) {
    for (const tween of [...tweens]) {
      if (tween.target === target && tween.property === property) tweens.delete(tween);
    }
    const duration = Math.max(0, Number(animation.props.duration) || 0);
    const easing = Number(animation.props.easing) || 0;
    tweens.add({
      target,
      property,
      from,
      to,
      start: performance.now(),
      duration,
      easing,
      color: parseColor(from) !== null && parseColor(to) !== null,
      done: false,
      state: null,
      activateBinding: (options && options.activateBinding) || null,
    });
    requestRender();
  }

  // -------------------------------------------------------------------------
  // Public API
  // -------------------------------------------------------------------------

  // -------------------------------------------------------------------------
  // WebAssembly backend bridge
  // -------------------------------------------------------------------------

  class WasmModel {
    constructor(name, call) {
      this.__qmlrsModel = name;
      this._callBackend = call;
      this._rows = null;
    }

    get rows() {
      trackWasm(this.__qmlrsModel, "\u0000model");
      if (!this._rows) {
        this._rows = this._callBackend({ op: "model_rows", model: this.__qmlrsModel });
      }
      return this._rows;
    }

    get count() {
      return this.rows.length;
    }

    get(index) {
      return this.rows[index];
    }

    invalidate() {
      this._rows = null;
    }
  }

  function notifyWasmChanges(changes, fallback) {
    let sawFallback = false;
    let modelsChanged = false;
    for (const change of changes || []) {
      if (fallback && fallback.object === change.object && fallback.property === change.property) {
        sawFallback = true;
      }
      if (change.model) modelsChanged = true;
      notifyKey(wasmKeyFor(change.object, change.property));
    }
    if (fallback && !sawFallback) {
      notifyKey(wasmKeyFor(fallback.object, fallback.property));
    }
    if (modelsChanged && wasmModels) {
      for (const model of wasmModels.values()) {
        model.invalidate();
        notifyKey(wasmKeyFor(model.__qmlrsModel, "\u0000model"));
      }
    }
    flushBindings();
    if (modelsChanged) refreshModels();
    requestRender();
  }

  function installWasmBackend(exports) {
    if (!exports || typeof exports.qmlrs_call !== "function") return null;
    if (typeof exports.qmlrs_init === "function") exports.qmlrs_init();

    const encoder = new TextEncoder();
    const decoder = new TextDecoder();
    const call = (request) => {
      const bytes = encoder.encode(JSON.stringify(request));
      const pointer = exports.qmlrs_alloc(bytes.length);
      new Uint8Array(exports.memory.buffer, pointer, bytes.length).set(bytes);
      const packed = exports.qmlrs_call(pointer, bytes.length);
      exports.qmlrs_free(pointer, bytes.length);
      const resultPointer = Number(packed >> 32n);
      const resultLength = Number(packed & 0xffffffffn);
      const result = decoder.decode(
        new Uint8Array(exports.memory.buffer, resultPointer, resultLength),
      );
      exports.qmlrs_free(resultPointer, resultLength);
      const value = JSON.parse(result);
      if (value?.error) throw new Error(value.error);
      return value;
    };

    wasmCall = call;
    const descriptor = call({ op: "context" });
    const models = new Map();
    wasmModels = models;
    for (const name of descriptor.models || []) {
      models.set(name, new WasmModel(name, call));
    }

    const hasWeakRefs = typeof WeakRef === "function" && typeof FinalizationRegistry === "function";
    const objectCache = new Map();
    let nextObjectToken = 1;
    const finalizer = hasWeakRefs
      ? new FinalizationRegistry(({ name, token }) => {
          const entry = objectCache.get(name);
          if (entry && entry.token === token) objectCache.delete(name);
          try {
            call({ op: "release", object: name });
          } catch (_) {
            // The host may already be disposed.
          }
        })
      : null;
    const cacheObject = (name, proxy, retained) => {
      const token = nextObjectToken;
      nextObjectToken += 1;
      if (!retained) {
        objectCache.set(name, { token, proxy });
      } else if (hasWeakRefs) {
        objectCache.set(name, { token, ref: new WeakRef(proxy) });
        finalizer.register(proxy, { name, token });
      } else {
        objectCache.set(name, { token, proxy });
      }
    };
    const cachedObject = (name) => {
      const entry = objectCache.get(name);
      if (!entry) return null;
      if (entry.ref) return entry.ref.deref() || null;
      return entry.proxy;
    };

    const fromWasm = (value) => {
      if (value && typeof value === "object" && value.__model) {
        let model = models.get(value.__model);
        if (!model) {
          model = new WasmModel(value.__model, call);
          models.set(value.__model, model);
        }
        return model;
      }
      if (value && typeof value === "object" && typeof value.__qmlrsObject === "string") {
        return getWasmObject(value.__qmlrsObject);
      }
      return value;
    };

    const buildWasmObject = (objectDescriptor, retained) => {
      const name = objectDescriptor.name;
      const proxy = Object.create(null);
      for (const property of objectDescriptor.properties || []) {
        Object.defineProperty(proxy, property, {
          get: () => {
            trackWasm(name, property);
            return fromWasm(call({ op: "get", object: name, property }));
          },
          set: (value) => {
            const response = call({ op: "set", object: name, property, value });
            notifyWasmChanges(response.__qmlrsChanged, { object: name, property });
          },
          configurable: true,
          enumerable: true,
        });
      }
      for (const method of objectDescriptor.methods || []) {
        proxy[method] = (...args) => {
          const response = call({ op: "call", object: name, method, args });
          notifyWasmChanges(response.__qmlrsChanged);
          return fromWasm(response.__qmlrsResult);
        };
      }
      if (retained) call({ op: "retain", object: name });
      cacheObject(name, proxy, retained);
      return proxy;
    };

    const getWasmObject = (name) => {
      const cached = cachedObject(name);
      if (cached) return cached;
      const objectDescriptor = call({ op: "object", object: name });
      return buildWasmObject(objectDescriptor, true);
    };

    const context = Object.create(null);
    for (const object of descriptor.objects || []) {
      context[object.name] = buildWasmObject(object, false);
    }
    return context;
  }

  function flush() {
    if (flushing) return;
    flushing = true;
    try {
      flushBindings();
      flushCustomNodes();
      layoutWithBindings();
      renderAll();
      renderRequested = false;
    } finally {
      flushing = false;
    }
  }

  function renderAll() {
    if (!rootNode) return;
    renderNode(rootNode);
  }

  function render() {
    const previous = flushing;
    flushing = true;
    try {
      layoutWithBindings();
      renderAll();
    } finally {
      flushing = previous;
    }
    renderRequested = false;
  }

  function normalizeShortcutKey(value) {
    if (value === undefined || value === null) return "";
    const key = String(value);
    if (key === " ") return "Space";
    const named = {
      Esc: "Escape",
      Escape: "Escape",
      Return: "Enter",
      Enter: "Enter",
      Tab: "Tab",
      Backspace: "Backspace",
      Bksp: "Backspace",
      Delete: "Delete",
      Del: "Delete",
      ArrowLeft: "Left",
      ArrowRight: "Right",
      ArrowUp: "Up",
      ArrowDown: "Down",
      Left: "Left",
      Right: "Right",
      Up: "Up",
      Down: "Down",
      PageUp: "PageUp",
      PageDown: "PageDown",
      PgUp: "PageUp",
      PgDown: "PageDown",
      Home: "Home",
      End: "End",
      Insert: "Insert",
      Ins: "Insert",
      Space: "Space",
    };
    if (named[key]) return named[key];
    return key.toUpperCase();
  }

  function parseShortcutSequence(sequence) {
    if (typeof sequence !== "string") return null;
    const parts = sequence
      .split("+")
      .map((part) => part.trim())
      .filter((part) => part.length > 0);
    if (!parts.length) return null;
    const key = normalizeShortcutKey(parts.pop());
    if (!key) return null;
    let primary = false;
    let shift = false;
    let alt = false;
    for (const modifier of parts) {
      switch (modifier.toLowerCase()) {
        case "ctrl":
        case "control":
        case "cmd":
        case "command":
        case "meta":
        case "super":
        case "win":
          primary = true;
          break;
        case "shift":
          shift = true;
          break;
        case "alt":
        case "option":
        case "opt":
          alt = true;
          break;
        default:
          return null;
      }
    }
    return { key, primary, shift, alt };
  }

  function shortcutMatches(sequence, key, primary, shift, alt) {
    const parsed = parseShortcutSequence(sequence);
    return Boolean(
      parsed &&
      parsed.key === key &&
      parsed.primary === primary &&
      parsed.shift === shift &&
      parsed.alt === alt,
    );
  }

  function collectShortcuts(node, out) {
    if (!node) return;
    if (node.type === "Shortcut") out.push(node);
    for (const child of node.children || []) collectShortcuts(child, out);
    for (const child of node.generated || []) collectShortcuts(child, out);
    for (const resource of node.resources || []) collectShortcuts(resource, out);
  }

  function handleGlobalKeydown(event) {
    if (!rootNode) return;
    const key = normalizeShortcutKey(event.key);
    if (!key) return;
    const primary = Boolean(event.ctrlKey || event.metaKey);
    const shift = Boolean(event.shiftKey);
    const alt = Boolean(event.altKey);
    const repeat = Boolean(event.repeat);
    const nodes = [];
    collectShortcuts(rootNode, nodes);
    const matches = [];
    for (const node of nodes) {
      if (node.props.enabled === false) continue;
      if (repeat && node.props.autoRepeat === false) continue;
      const sequences = [];
      if (typeof node.props.sequence === "string" && node.props.sequence.trim()) {
        sequences.push(node.props.sequence);
      }
      if (Array.isArray(node.props.sequences)) {
        for (const sequence of node.props.sequences) {
          if (typeof sequence === "string") sequences.push(sequence);
        }
      }
      if (sequences.some((sequence) => shortcutMatches(sequence, key, primary, shift, alt))) {
        matches.push(node);
      }
    }
    if (!matches.length) return;
    if (event.preventDefault) event.preventDefault();
    if (event.stopPropagation) event.stopPropagation();
    const signal = matches.length === 1 ? "activated" : "activatedAmbiguously";
    for (const node of matches) node.emit(signal);
    requestFlush();
  }

  function applyWebSystemPalette() {
    let dark = false;
    try {
      if (typeof globalThis.matchMedia === "function") {
        dark = globalThis.matchMedia("(prefers-color-scheme: dark)").matches;
      }
    } catch (_) {
      dark = false;
    }
    if (!dark) return;
    const roles = {
      window: "rgb(32,35,38)",
      windowText: "rgb(252,252,252)",
      base: "rgb(20,22,24)",
      alternateBase: "rgb(29,31,34)",
      toolTipBase: "rgb(41,44,48)",
      toolTipText: "rgb(252,252,252)",
      placeholderText: "rgb(161,169,177)",
      text: "rgb(252,252,252)",
      button: "rgb(41,44,48)",
      buttonText: "rgb(252,252,252)",
      brightText: "rgb(255,255,255)",
      light: "rgb(148,150,152)",
      midlight: "rgb(94,97,100)",
      dark: "rgb(35,37,41)",
      mid: "rgb(66,69,73)",
      shadow: "rgb(29,31,34)",
      highlight: "rgb(108,83,166)",
      highlightedText: "rgb(255,255,255)",
      accent: "rgb(146,110,228)",
      link: "rgb(209,199,242)",
      linkVisited: "rgb(155,89,182)",
    };
    for (const [typeName, prefix] of [
      ["Control", "palette."],
      ["SystemPalette", ""],
    ]) {
      const target = defaults[typeName];
      if (!target) continue;
      for (const [role, value] of Object.entries(roles)) {
        const key = prefix + role;
        if (key in target) target[key] = value;
      }
    }
  }

  function run(options) {
    components = options.components || {};
    defaults = options.defaults || {};
    applyWebSystemPalette();
    wasmExports = options.wasm || null;
    wasmContext = wasmExports ? installWasmBackend(wasmExports) : null;
    documentRoot = globalThis.document ? globalThis.document.getElementById("qmlrs-root") : null;
    if (globalThis.document && globalThis.document.querySelector) {
      const link = globalThis.document.querySelector('link[rel~="icon"]');
      if (link) defaultFavicon = link.getAttribute("href") || "";
    }
    if (options.title && globalThis.document) globalThis.document.title = options.title;
    if (!keyListenerAttached && globalThis.document && globalThis.document.addEventListener) {
      globalThis.document.addEventListener("keydown", handleGlobalKeydown, true);
      keyListenerAttached = true;
    }
    rootNode = instantiateComponent(options.root, null, null, null, null);
    prepareNode(rootNode);
    flushBindings();
    initNode(rootNode);
    flushBindings();
    flush();
    startFrameLoop();
  }

  function findById(id) {
    const search = (node) => {
      if (!node) return null;
      const registered = node.instance && node.instance.ids.get(id);
      if (registered) return registered;
      if (node.def && node.def.id === id) return node;
      for (const child of node.children) {
        const found = search(child);
        if (found) return found;
      }
      for (const child of node.generated) {
        const found = search(child);
        if (found) return found;
      }
      return null;
    };
    const node = search(rootNode);
    return node ? node.proxy : null;
  }

  const api = {
    run,
    flush,
    render,
    findById,
    get root() {
      return rootNode ? rootNode.proxy : null;
    },
    quitRequested: false,
  };
  globalThis.QmlRs = api;
  return api;
})();

export default QmlRs;
