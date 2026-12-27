// The part of the graph on screen, and how it grows and shrinks.
import type { Graph, GraphEdge, GraphNode } from "../lib/ipc";

export const MAX_NODES = 400;

export interface Model {
  nodes: Map<number, GraphNode>;
  edges: Map<number, GraphEdge>;
  /** For nodes added by expanding, the object they were expanded from. */
  addedBy: Map<number, number>;
  expanded: Set<number>;
}

export const fromGraph = (g: Graph): Model => ({
  nodes: new Map(g.nodes.map((n) => [n.id, n])),
  edges: new Map(g.edges.map((e) => [e.id, e])),
  addedBy: new Map(),
  expanded: new Set(),
});

export function expand(m: Model, from: number, g: Graph): Model {
  const next: Model = { nodes: new Map(m.nodes), edges: new Map(m.edges), addedBy: new Map(m.addedBy), expanded: new Set(m.expanded).add(from) };
  for (const n of g.nodes) {
    if (!next.nodes.has(n.id)) {
      if (next.nodes.size >= MAX_NODES) continue;
      next.addedBy.set(n.id, from);
    }
    next.nodes.set(n.id, n);
  }
  for (const e of g.edges) if (next.nodes.has(e.source) && next.nodes.has(e.target)) next.edges.set(e.id, e);
  return next;
}

/** Removes what expanding `from` brought in, including what was expanded from there. */
export function collapse(m: Model, from: number): Model {
  const gone = new Set<number>();
  const stack = [from];
  while (stack.length) {
    const p = stack.pop()!;
    for (const [id, by] of m.addedBy) if (by === p && !gone.has(id) && id !== from) stack.push((gone.add(id), id));
  }
  const keep = <V>(map: Map<number, V>) => new Map([...map].filter(([id]) => !gone.has(id)));
  const expanded = new Set([...m.expanded].filter((id) => id !== from && !gone.has(id)));
  return {
    nodes: keep(m.nodes),
    edges: new Map([...m.edges].filter(([, e]) => !gone.has(e.source) && !gone.has(e.target))),
    addedBy: keep(m.addedBy),
    expanded,
  };
}

/** Objects within `hops` connections. Containers are shown but not walked through. */
export function around(m: Model, id: number, hops: number): Set<number> {
  const seen = new Set([id]);
  let ring = [id];
  for (let i = 0; i < hops; i++) {
    const next: number[] = [];
    for (const e of m.edges.values())
      for (const [a, b] of [[e.source, e.target], [e.target, e.source]] as const)
        if (ring.includes(a) && !seen.has(b) && (a === id || m.nodes.get(a)?.kind === "file")) {
          seen.add(b);
          next.push(b);
        }
    ring = next;
  }
  return seen;
}
