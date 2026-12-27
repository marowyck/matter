// Positions for the graph. Every layout is a pure function from nodes and edges
// to points, so switching between them is only an animation.
import { forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY, type SimulationNodeDatum } from "d3-force";
import type { GraphEdge, GraphNode } from "../lib/ipc";

export interface Point {
  x: number;
  y: number;
}
export type Positions = Map<number, Point>;
export type LayoutName = "terrain" | "hierarchy" | "radial";

interface Body extends SimulationNodeDatum {
  id: number;
  box: boolean;
}

/** Related files settle near each other; projects drift apart. */
export function terrain(nodes: GraphNode[], edges: GraphEdge[], previous: Positions): Positions {
  const bodies: Body[] = nodes.map((n, i) => {
    // New nodes start beside something already placed, so they grow out of it.
    const p = previous.get(n.id) ?? (n.container !== null ? previous.get(n.container) : undefined);
    const angle = i * 2.399963;
    const r = p ? 24 : 14 * Math.sqrt(i + 1);
    return { id: n.id, box: n.kind !== "file", x: (p?.x ?? 0) + (previous.has(n.id) ? 0 : Math.cos(angle) * r), y: (p?.y ?? 0) + (previous.has(n.id) ? 0 : Math.sin(angle) * r) };
  });
  const have = new Set(nodes.map((n) => n.id));
  const links = edges.filter((e) => have.has(e.source) && have.has(e.target)).map((e) => ({ source: e.source, target: e.target, e }));
  const sim = forceSimulation(bodies)
    .force("charge", forceManyBody<Body>().strength((b) => (b.box ? -520 : -170)).distanceMax(560))
    .force(
      "link",
      forceLink<Body, (typeof links)[number]>(links)
        .id((b) => b.id)
        .distance((l) => (l.e.type === "belongs_to" ? 74 : 92))
        .strength((l) => (l.e.type === "belongs_to" ? 0.32 : 0.05 + l.e.confidence * 0.1)),
    )
    .force("collide", forceCollide<Body>((b) => (b.box ? 46 : 36)).strength(0.9))
    .force("x", forceX<Body>(0).strength(0.028))
    // Screens are wide, so the terrain is too.
    .force("y", forceY<Body>(0).strength(0.055))
    .stop();
  const ticks = nodes.length > 250 ? 140 : 240;
  sim.alphaDecay(1 - Math.pow(0.001, 1 / ticks));
  for (let i = 0; i < ticks; i++) sim.tick();
  return new Map(bodies.map((b) => [b.id, { x: b.x ?? 0, y: b.y ?? 0 }]));
}

/** One block per container, files listed beneath it, blocks packed in rows. */
export function hierarchy(nodes: GraphNode[]): Positions {
  const out: Positions = new Map();
  const boxes = new Map<number, GraphNode[]>();
  const present = new Set(nodes.map((n) => n.id));
  for (const n of nodes) {
    if (n.kind !== "file") {
      if (!boxes.has(n.id)) boxes.set(n.id, []);
      continue;
    }
    const k = n.container !== null && present.has(n.container) ? n.container : -1;
    boxes.set(k, [...(boxes.get(k) ?? []), n]);
  }
  const blocks = [...boxes].sort((a, b) => b[1].length - a[1].length);
  const [CW, CH, GAP] = [168, 54, 56];
  const area = blocks.reduce((s, b) => s + (b[1].length + 3) * CW * CH, 0);
  const width = Math.max(CW * 4, Math.sqrt(area * 1.9));
  let [x, y, row] = [0, 0, 0];
  for (const [id, files] of blocks) {
    const cols = Math.max(1, Math.min(4, Math.ceil(Math.sqrt(files.length / 2))));
    const rows = Math.ceil(files.length / cols);
    const w = cols * CW;
    if (x > 0 && x + w > width) {
      x = 0;
      y += row + GAP;
      row = 0;
    }
    if (id !== -1) out.set(id, { x: x + w / 2, y });
    files.sort((a, b) => a.category.localeCompare(b.category) || a.name.localeCompare(b.name));
    files.forEach((f, i) => out.set(f.id, { x: x + CW * ((i % cols) + 0.5), y: y + CH * (Math.floor(i / cols) + 1) }));
    x += w + GAP;
    row = Math.max(row, (rows + 1) * CH);
  }
  return out;
}

/** The centre, its connections on rings where closer means stronger, the rest outside. */
export function radial(nodes: GraphNode[], edges: GraphEdge[], centre: number): Positions {
  const out: Positions = new Map([[centre, { x: 0, y: 0 }]]);
  const near = new Map<number, Map<number, number>>();
  const join = (a: number, b: number, w: number) => {
    if (!near.has(a)) near.set(a, new Map());
    near.get(a)!.set(b, Math.max(w, near.get(a)!.get(b) ?? 0));
  };
  for (const e of edges) {
    join(e.source, e.target, e.confidence);
    join(e.target, e.source, e.confidence);
  }
  const kind = new Map<number, string>();
  for (const e of edges) if (e.source === centre || e.target === centre) kind.set(e.source === centre ? e.target : e.source, e.type);
  const first = [...(near.get(centre) ?? [])].sort((a, b) => (kind.get(a[0]) ?? "").localeCompare(kind.get(b[0]) ?? "") || b[1] - a[1]);
  const R = Math.max(150, first.length * 15);
  const angle = new Map<number, number>();
  first.forEach(([id, w], i) => {
    const a = (i / first.length) * Math.PI * 2 - Math.PI / 2;
    angle.set(id, a);
    const r = R * (1 + (1 - w) * 0.9);
    out.set(id, { x: Math.cos(a) * r, y: Math.sin(a) * r });
  });
  let ring = [...angle.keys()];
  let radius = R * 2.5;
  while (ring.length) {
    const next = new Map<number, number>();
    for (const p of ring)
      for (const c of near.get(p)?.keys() ?? []) if (!out.has(c) && !next.has(c)) next.set(c, angle.get(p)!);
    // Keep the order around the centre but spread evenly enough to read.
    const list = [...next].sort((a, b) => a[1] - b[1]);
    radius = Math.max(radius, (list.length * 40) / (Math.PI * 2));
    list.forEach(([id, wish], i) => {
      const even = (i / list.length) * Math.PI * 2 - Math.PI / 2;
      const a = list.length > 12 ? even : wish + ((i % 3) - 1) * 0.12;
      angle.set(id, a);
      out.set(id, { x: Math.cos(a) * radius, y: Math.sin(a) * radius });
    });
    ring = list.map((l) => l[0]);
    radius += 130;
  }
  const rest = nodes.filter((n) => !out.has(n.id));
  rest.forEach((n, i) => {
    const a = (i / rest.length) * Math.PI * 2;
    const r = Math.max(radius, (rest.length * 40) / (Math.PI * 2));
    out.set(n.id, { x: Math.cos(a) * r, y: Math.sin(a) * r });
  });
  return out;
}
