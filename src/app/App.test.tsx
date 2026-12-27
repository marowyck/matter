import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

type Args = Record<string, unknown>;
const calls: [string, Args][] = [];
let answers: Record<string, (a: Args) => unknown>;

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (name: string, args: Args = {}) => {
    calls.push([name, args]);
    const f = answers[name];
    return f ? Promise.resolve().then(() => f(args)) : Promise.reject(`no answer for ${name}`);
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const file = (id: number, name: string, category = "document") => ({
  id, rootId: 1, kind: "file", path: `C:\\docs\\${name}`, parent: "C:\\docs", name, ext: name.split(".").pop(), mime: "text/plain", category,
  size: 100 * id, createdAt: 1, modifiedAt: 1, indexedAt: 1, hash: "ab", extractionStatus: "extracted", description: null,
});
const notes = file(1, "notes.md");
const plan = file(2, "plan.md");
const node = (f: ReturnType<typeof file>) => ({ id: f.id, name: f.name, kind: "file", category: f.category, ext: f.ext, size: f.size, modifiedAt: 1, container: null, degree: 1 });
const edge = { id: 9, source: 1, target: 2, type: "references", confidence: 0.9, origin: "inferred" };

beforeEach(() => {
  calls.length = 0;
  localStorage.clear();
  vi.stubGlobal("ResizeObserver", class { observe() {} disconnect() {} });
  vi.stubGlobal("matchMedia", () => ({ matches: true }));
  HTMLCanvasElement.prototype.getContext = (() => null) as never;
  vi.stubGlobal("Path2D", class { moveTo() {} lineTo() {} });
  const spaces: Args[] = [];
  answers = {
    status: () => ({ state: "idle", current: null, scanned: 0, queued: 0, unconnected: 0, failed: 0, processed: 0 }),
    environment: () => ({ sample: false, notice: null, version: "0.1.0" }),
    overview: () => ({ files: 2, bytes: 300, connections: 1, places: 1, duplicateBytes: 0, categories: [{ key: "document", files: 2, bytes: 300 }], types: [["references", 1]], containers: [] }),
    list_objects: ({ query }) => {
      const t = ((query as Args).text as string | undefined) ?? "";
      const items = [notes, plan].filter((f) => f.name.includes(t)).map((f) => ({ ...f, snippet: null, connections: 1 }));
      return { items, total: items.length, words: t ? [t] : [] };
    },
    object_detail: ({ id }) => ({
      object: id === 1 ? notes : plan, metadata: [], preview: "text", truncated: false, keywords: [], tags: [], spaces: [], collections: [], totalConnections: 1, contents: 0, events: [],
      connections: [{ id: 9, outgoing: id === 1, type: "references", confidence: 0.9, method: "link", origin: "inferred", accepted: false, createdAt: 1, other: id === 1 ? plan : notes, evidence: [{ strategy: "link", detail: "Links to plan.md", weight: 0.9 }] }],
    }),
    list_roots: () => [{ id: 1, path: "C:\\docs", addedAt: 1, lastScanAt: 1, available: true, files: 2, bytes: 300 }],
    list_spaces: () => spaces,
    related_spaces: () => [],
    touch_space: () => null,
    save_space: ({ space }) => (spaces.push({ ...(space as Args), id: 5, createdAt: 1, lastAccessedAt: null, objects: 0, bytes: 0, mix: [] }), 5),
    list_collections: () => [],
    collection_suggestions: () => [],
    list_tags: () => [],
    timeline_buckets: () => [],
    timeline_entries: () => [],
    graph_overview: () => ({ nodes: [node(notes), node(plan)], edges: [edge], total: 2 }),
    graph_neighbours: () => ({ nodes: [node(notes), node(plan)], edges: [edge], total: 2 }),
    decide_connection: () => null,
  };
});
afterEach(cleanup);

async function open() {
  const { App } = await import("./App");
  render(<App />);
  return userEvent.setup();
}
const section = (name: string) => within(screen.getByRole("navigation", { name: "Sections" })).getByRole("button", { name });

test("moves between sections with the mouse and the keyboard", async () => {
  const u = await open();
  await u.click(section("Timeline"));
  expect(section("Timeline").getAttribute("aria-current")).toBe("page");
  await u.keyboard("{Control>}2{/Control}");
  expect(section("Explore").getAttribute("aria-current")).toBe("page");
});

test("offers to add a folder when there is nothing indexed", async () => {
  answers.overview = () => ({ files: 0, bytes: 0, connections: 0, places: 0, duplicateBytes: 0, categories: [], types: [], containers: [] });
  await open();
  await screen.findByText("Choose a folder to explore");
});

test("searches, highlights and shows why files are connected", async () => {
  const u = await open();
  await u.click(section("Search"));
  await u.type(screen.getByRole("textbox", { name: "Search" }), "notes");
  await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(1));
  expect(screen.getByRole("option").querySelector("mark")?.textContent).toBe("notes");
  await u.click(screen.getByRole("option"));
  await screen.findByText("Links to plan.md");
  await u.click(screen.getByRole("button", { name: "Why plan.md is connected" }));
  await u.click(screen.getByRole("button", { name: "Confirm" }));
  expect(calls).toContainEqual(["decide_connection", { id: 9, decision: "accepted" }]);
});

test("opens the palette and jumps to a file", async () => {
  const u = await open();
  await u.keyboard("{Control>}k{/Control}");
  await u.type(screen.getByRole("combobox", { name: "Search everything" }), "plan");
  await screen.findByRole("option", { name: /plan\.md/ });
  await u.keyboard("{Enter}");
  await screen.findByRole("article", { name: "plan.md" });
  expect(screen.queryByRole("combobox", { name: "Search everything" })).toBeNull();
});

test("describes the graph and filters it", async () => {
  const u = await open();
  await u.click(section("Explore"));
  await screen.findByRole("application", { name: /Graph of 2 objects/ });
  await u.click(screen.getByRole("button", { name: /^document/ }));
  await screen.findByRole("application", { name: /Graph of 0 objects/ });
});

test("creates a space in the side panel", async () => {
  const u = await open();
  await u.click(section("Spaces"));
  await u.click(await screen.findByRole("button", { name: "New space" }));
  const form = screen.getByRole("form", { name: "New space" });
  expect(within(form).getByRole<HTMLButtonElement>("button", { name: "Create" }).disabled).toBe(true);
  await u.type(within(form).getByLabelText("Name"), "Atlas");
  await u.click(within(form).getByRole("button", { name: "Create" }));
  await screen.findByRole("combobox", { name: "Space" });
  expect(calls.find((c) => c[0] === "save_space")?.[1]).toMatchObject({ id: null, space: { name: "Atlas" } });
});

test("a failing view shows the reason", async () => {
  answers.list_collections = () => Promise.reject("database is locked");
  const u = await open();
  await u.click(section("Collections"));
  expect((await screen.findByRole("alert")).textContent).toContain("database is locked");
});
