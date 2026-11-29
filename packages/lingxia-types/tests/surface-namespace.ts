import type {
  AnySurface,
  AppSurface,
  DeclaredSurface,
  DocumentSurface,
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
void lx.nav.go({ page: "inspector" }, { placement: "aside" });

// Probe 2: a conditionally built call type-checks with no cast.
async function conditionalOpenTypeChecks(): Promise<string> {
  const surface = lx.nav.go({ page: "inspector" }, {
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
  if (surface.kind === "document") {
    return surface.placement;
  }
  return surface.kind;
}

// Probe 4: a url open returns a TabSurface handle.
async function urlResultCloses(): Promise<void> {
  const tab: TabSurface = await lx.nav.go({ url: "https://example.com" }, { placement: "aside" });
  if (tab.scope === "tab") {
    await tab.close();
    await tab.activate();
  }
}

// An ordered preference keeps per-placement options.
async function preferenceKeepsPerPlacementOptions(): Promise<"window" | "float"> {
  const surface = lx.nav.go({ page: "editor" }, {
    placement: ["window", "float"],
    chrome: "full",
    position: "bottom",
    size: { width: "100%" },
  });
  return surface.placement;
}

// A float takes a percentage size.
async function floatTakesPercentageSize(): Promise<void> {
  await lx.nav.go({ page: "feedback" }, {
    placement: "float",
    size: { width: "100%", height: "80%" },
  }).opened;
}

// Control App opens declared surfaces via lx.host.workspace.openDeclared and terminal via lx.host.terminal.open.
async function workspaceAndTerminal(): Promise<boolean> {
  const terminal: DeclaredSurface = await lx.host.terminal.open({
    key: "project-a",
    placement: "aside",
    edge: "bottom",
  });
  const declared: DeclaredSurface = await lx.host.workspace.openDeclared("terminal", {
    key: "project-b",
    placement: "main",
  });
  const app: AppSurface = await lx.nav.go(
    { app: "com.example.agent", page: "chat", params: { thread: 7 }, channel: "draft" },
    { placement: "aside", edge: "right" },
  );
  const lookedUpApp = lx.host.workspace.get({ app: "com.example.agent" });
  const lookedUpTerminal = lx.host.workspace.get({ declared: "terminal", key: "project-a" });
  const list = lx.host.workspace.list();
  await lx.host.workspace.collapse("aside");
  await lx.host.workspace.restore("aside");
  await lx.host.workspace.move("com.example.agent", "main");
  await terminal.focus();
  await declared.focus();
  return Boolean(app.alive && lookedUpApp?.alive && lookedUpTerminal?.alive && list.length >= 0);
}

// Caller-keyed lookup lives on lx.nav.surface(key).
async function identityReplacesCaching(): Promise<boolean> {
  const page: PageSurface = lx.nav.go({ page: "inspector" }, { placement: "float", key: "inspector" });
  await page.opened;
  const live = lx.nav.surface("inspector");
  return live?.alive ?? false;
}

// lx.openFile supports placement: 'auto' | 'aside' | 'window' | 'system'.
async function openFileWithPlacement(): Promise<DocumentSurface | null> {
  const doc = await lx.openFile("lx://userdata/report.pdf", { placement: "aside" });
  await lx.openFile("lx://userdata/archive.zip", { placement: "system" });
  return doc;
}

export type SurfaceRefactorGate = [
  typeof conditionalOpenTypeChecks,
  typeof narrowsByKind,
  typeof urlResultCloses,
  typeof preferenceKeepsPerPlacementOptions,
  typeof floatTakesPercentageSize,
  typeof workspaceAndTerminal,
  typeof identityReplacesCaching,
  typeof openFileWithPlacement,
];
