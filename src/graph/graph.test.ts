import { expect, test } from "vitest";
import type { Graph, GraphEdge, GraphNode } from "../lib/ipc";
import { treemap } from "../micrographics";
import { contours } from "./contours";
import { hierarchy, radial, terrain } from "./layout";
import { around, collapse, expand, fromGraph } from "./model";

const node = (id: number, container: number | null = null, kind: GraphNode["kind"] = "file"): GraphNode => ({ id, name: `n${id}`, kind, category: "code", ext: "ts", size: 1, modifiedAt: 0, container, degree: 1 });
const edge = (id: number, source: number, target: number, type = "references", confidence = 0.9): GraphEdge => ({ id, source, target, type, confidence, origin: "inferred" });
const graph = (nodes: GraphNode[], edges: GraphEdge[]): Graph => ({ nodes, edges, total: nodes.length });

const nodes = [node(100, null, "repository"), node(101, null, "project"), ...Array.from({ length: 30 }, (_, i) => node(i + 1, i % 2 ? 100 : 101))];
const edges = [...nodes.filter((n) => n.container).map((n, i) => edge(i, n.id, n.container!, "belongs_to")), edge(90, 1, 2), edge(91, 2, 3, "similar_to", 0.3), edge(92, 4, 5)];

test("every layout places every node at a finite point", () => {
  for (const p of [terrain(nodes, edges, new Map()), hierarchy(nodes), radial(nodes, edges, 1)]) {
    expect(p.size).toBe(nodes.length);
    for (const q of p.values()) expect(Number.isFinite(q.x) && Number.isFinite(q.y)).toBe(true);
  }
});

test("radial puts stronger connections closer", () => {
  const p = radial([node(1), node(2), node(3)], [edge(1, 1, 2, "references", 0.9), edge(2, 1, 3, "similar_to", 0.2)], 1);
  const r = (id: number) => Math.hypot(p.get(id)!.x, p.get(id)!.y);
  expect(r(2)).toBeLessThan(r(3));
});

test("terrain keeps labels from piling up", () => {
  const p = [...terrain(nodes, edges, new Map()).values()];
  const close = p.filter((a, i) => p.some((b, j) => j > i && Math.hypot(a.x - b.x, a.y - b.y) < 30));
  expect(close.length).toBeLessThan(4);
});

test("contours surround the points", () => {
  const c = contours([{ x: 0, y: 0, weight: 3 }]);
  expect(c.length).toBeGreaterThan(5);
  const top = c.at(-1)!.segments;
  expect(Math.max(...top.map(Math.abs))).toBeLessThan(62);
  expect(contours([])).toEqual([]);
});

test("expanding and collapsing are inverse", () => {
  const start = fromGraph(graph([node(1), node(2)], [edge(1, 1, 2)]));
  const a = expand(start, 2, graph([node(2), node(3)], [edge(2, 2, 3)]));
  const b = expand(a, 3, graph([node(3), node(4)], [edge(3, 3, 4)]));
  expect([...b.nodes.keys()]).toEqual([1, 2, 3, 4]);
  const back = collapse(b, 2);
  expect([...back.nodes.keys()]).toEqual([1, 2]);
  expect(back.edges.size).toBe(1);
  expect(back.expanded.size).toBe(0);
});

test("focus does not spread through a container", () => {
  const m = fromGraph(graph([node(1, 9), node(2, 9), node(3, 9), node(9, null, "repository")], [edge(1, 1, 9, "belongs_to"), edge(2, 2, 9, "belongs_to"), edge(3, 1, 3)]));
  expect(around(m, 1, 2)).toEqual(new Set([1, 9, 3]));
});

test("treemap areas are proportional and fill the space", () => {
  const t = treemap([{ id: 1, value: 6 }, { id: 2, value: 3 }, { id: 3, value: 1 }], 100, 50);
  const area = (id: number) => t.get(id)![2] * t.get(id)![3];
  expect(area(1)).toBeCloseTo(3000);
  expect(area(3)).toBeCloseTo(500);
  expect(treemap([], 10, 10).size).toBe(0);
});
