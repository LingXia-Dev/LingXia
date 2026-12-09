import type {
  AnySurface,
  AppSurface,
  DeclaredSurface,
  Lx,
  LxErrorReason,
  PageSurface,
  TabSurface,
} from "../src/index.js";

declare const lx: Lx;
declare const wide: boolean;

// Top-level lx.surface has been removed in favor of domain-specific placement APIs.
// @ts-expect-error lx.surface no longer exists
void lx.surface;

// A surface refusal's sub-reason is one `LxErrorReason`, compared on `e.reason`.
const placementReason: LxErrorReason = "placementUnsupported";
// @ts-expect-error the snake_case surface codes are gone
const oldCode: LxErrorReason = "unsupported_placement";
void placementReason;
void oldCode;

// Probe 1: an illegal placement names the legal ones.
// @ts-expect-error a page cannot dock as an aside; `placement` offers 'float' | 'window'
void lx.nav.open({ page: "inspector" }, { placement: "aside" });

// Probe 2: a conditionally built call type-checks with no cast.
async function conditionalOpenTypeChecks(): Promise<string> {
  const surface = lx.nav.open({ page: "inspector" }, {
    placement: wide ? "window" : "float",
    size: { width: 480 },
  });
  return surface.placement;
}

// Probe 3: a union of handles narrows on `kind`, with no runtime sniffing.
function narrowsByKind(surface: AnySurface): string {
  if (surface.kind === "page") {
    surface.send({ hello: true });
    return surface.placement;
  }
  if (surface.kind === "tab") {
    return surface.scope;
  }
  return surface.kind;
}

// Probe 4: a url open returns a TabSurface handle at once; go settles with nothing.
async function urlResultCloses(): Promise<void> {
  const tab: TabSurface = lx.nav.open({ url: "https://example.com" }, { placement: "aside" });
  await tab.opened;
  const went: void = await lx.nav.go({ url: "https://example.com" });
  void went;
  if (tab.scope === "tab") {
    await tab.close();
    await tab.activate();
  }
}

// An ordered preference keeps per-placement options.
async function preferenceKeepsPerPlacementOptions(): Promise<"window" | "float"> {
  const surface = lx.nav.open({ page: "editor" }, {
    placement: ["window", "float"],
    chrome: "full",
    position: "bottom",
    size: { width: "100%" },
  });
  return surface.placement;
}

// A float takes a percentage size.
async function floatTakesPercentageSize(): Promise<void> {
  await lx.nav.open({ page: "feedback" }, {
    placement: "float",
    size: { width: "100%", height: "80%" },
  }).opened;
}

// The Control app places lxapps and declared surfaces through lx.control.workspace.
async function workspaceAndTerminal(): Promise<boolean> {
  const terminal: DeclaredSurface = lx.control.terminal.open({
    key: "project-a",
    placement: "aside",
    edge: "bottom",
  });
  await terminal.opened;
  // A declaration may show an lxapp, which resolves to its AppSurface.
  const opened = await lx.control.workspace.openDeclared("terminal", {
    key: "project-b",
    placement: "main",
  });
  // @ts-expect-error narrow on kind first
  const unnarrowed: DeclaredSurface = opened;
  void unnarrowed;
  if (opened.kind !== "declared") return false;
  const declared: DeclaredSurface = opened;
  const app: AppSurface = lx.control.workspace.open(
    { app: "com.example.agent", page: "chat", params: { thread: 7 }, channel: "draft" },
    { placement: "aside", edge: "right" },
  );
  await app.opened;
  const lookedUpApp = lx.control.workspace.get({ app: "com.example.agent" });
  const lookedUpTerminal = lx.control.workspace.get({ declared: "terminal", key: "project-a" });
  // @ts-expect-error a keyed page or URL is lx.nav.surface(key)
  lx.control.workspace.get({ key: "inspector" });
  const list = lx.control.workspace.list();
  await lx.control.workspace.collapse("panel");
  await lx.control.workspace.restore();
  await lx.control.workspace.move("com.example.agent", { to: "main" });
  // @ts-expect-error the destination is an option
  await lx.control.workspace.move("com.example.agent", "main");
  await terminal.focus();
  await declared.focus();
  return Boolean(app.alive && lookedUpApp?.alive && lookedUpTerminal?.alive && list.length >= 0);
}

// Caller-keyed lookup lives on lx.nav.surface(key).
async function identityReplacesCaching(): Promise<boolean> {
  const page: PageSurface = lx.nav.open({ page: "inspector" }, { placement: "float", key: "inspector" });
  await page.opened;
  const live = lx.nav.surface("inspector");
  return live?.alive ?? false;
}

// One close notice, a promise; visibility is a Live value.
async function closedAndVisible(page: PageSurface, tab: TabSurface): Promise<string> {
  const off = page.visible.watch((shown: boolean) => void shown);
  off();
  if (tab.scope === "group") {
    // @ts-expect-error the browser owns a tab group; its handle does not hear it close
    void tab.closed;
    return "group";
  }
  // @ts-expect-error onClose is now `closed`
  page.onClose(() => {});
  // @ts-expect-error onShow is now visible.watch
  page.onShow(() => {});
  const { reason } = await page.closed;
  await tab.closed;
  return reason;
}

// A guest goes to a declared surface and holds no handle to it.
async function guestGoesToDeclared(): Promise<void> {
  const went: void = await lx.nav.go({ declared: "terminal" });
  void went;
  // @ts-expect-error a declared surface's handle is the Control app's, by openDeclared
  lx.nav.open({ declared: "terminal" });
  // @ts-expect-error a declared surface takes no params
  void lx.nav.go({ declared: "terminal", params: {} });
}

// lx.openFile picks a viewer, not a placement, and hands back no handle.
async function openFileByViewer(): Promise<void> {
  await lx.openFile("lx://userdata/report.pdf");
  await lx.openFile("lx://userdata/archive.zip", { viewer: "system", type: "application/zip" });
  // @ts-expect-error a file opens in a viewer; it has no placement
  await lx.openFile("lx://userdata/report.pdf", { placement: "aside" });
  const shown: void = await lx.openFile("lx://userdata/report.pdf", { viewer: "app" });
  return shown;
}

// A surface option only means something with a placement, and 'window' is a page's alone.
function placementIsExplicit(): void {
  // @ts-expect-error key needs a placement
  lx.nav.open({ page: "inspector" }, { key: "inspector" });
  // @ts-expect-error a placed page is not on the main stack
  lx.nav.open({ page: "inspector" }, { placement: "float", replace: true });
  // @ts-expect-error go({ page }) does not take placement; use lx.nav.open
  void lx.nav.go({ page: "inspector" }, { placement: "float" });
  // @ts-expect-error a url opens as main or aside
  void lx.nav.open({ url: "https://example.com" }, { placement: "window" });
  // @ts-expect-error go takes no options for a url: a placement is lx.nav.open's
  void lx.nav.go({ url: "https://example.com" }, { placement: "aside" });
  // @ts-expect-error a guest opens another lxapp only as a sheet; main and aside are the Control app's
  void lx.nav.open({ app: "other" }, { placement: "aside" });
  // @ts-expect-error a sheet is lx.nav.open's: go has no handle to give back
  void lx.nav.go({ app: "other" }, { placement: "sheet" });
  // @ts-expect-error an app opens as main or aside
  void lx.control.workspace.open({ app: "other" }, { placement: "window" });
  // @ts-expect-error the aside slots are panel and native
  void lx.control.workspace.collapse("aside");
  // @ts-expect-error the shell is lx.control
  void lx.shell;
}

export type SurfaceRefactorGate = [
  typeof conditionalOpenTypeChecks,
  typeof narrowsByKind,
  typeof urlResultCloses,
  typeof preferenceKeepsPerPlacementOptions,
  typeof floatTakesPercentageSize,
  typeof workspaceAndTerminal,
  typeof identityReplacesCaching,
  typeof closedAndVisible,
  typeof guestGoesToDeclared,
  typeof openFileByViewer,
  typeof placementIsExplicit,
];
