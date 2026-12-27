import { useCallback, useEffect, useImperativeHandle, useMemo, useRef, useState, type Ref } from "react";
import { connectionLabel } from "../lib/format";
import type { GraphEdge, GraphNode } from "../lib/ipc";
import { DASH, GLYPHS, glyphFor } from "../micrographics";
import { contours } from "./contours";
import { hierarchy, radial, terrain, type LayoutName, type Point, type Positions } from "./layout";

export interface GraphHandle {
  fit: () => void;
  zoom: (factor: number) => void;
}

interface Props {
  nodes: GraphNode[];
  edges: GraphEdge[];
  layout: LayoutName;
  centre?: number;
  selected?: number;
  /** Nodes to keep bright; others fade. */
  matches?: Set<number>;
  onSelect: (id?: number, link?: number) => void;
  onExpand: (id: number) => void;
  ref?: Ref<GraphHandle>;
}

interface Camera {
  x: number;
  y: number;
  k: number;
}

const TWEEN = 650;
const TOP = 112;
const BOTTOM = 112;
const ease = (t: number) => 1 - Math.pow(1 - t, 3);
const reduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Canvas renderer. All state that changes per frame lives in one ref, outside React. */
export function GraphView({ nodes, edges, layout, centre, selected, matches, onSelect, onExpand, ref }: Props) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [tip, setTip] = useState<{ x: number; y: number; text: string }>();
  const live = useRef({
    pos: new Map() as Positions,
    from: new Map() as Positions,
    to: new Map() as Positions,
    start: 0,
    cam: { x: 0, y: 0, k: 1 } as Camera,
    camFrom: undefined as Camera | undefined,
    camTo: undefined as Camera | undefined,
    camStart: 0,
    fitted: false,
    lines: [] as { level: number; path: Path2D }[],
    linesAt: 0,
    hover: undefined as number | undefined,
    hoverEdge: undefined as number | undefined,
    frame: 0,
    size: { w: 0, h: 0 },
  });
  const byId = useMemo(() => new Map(nodes.map((n) => [n.id, n])), [nodes]);
  const near = useMemo(() => {
    const m = new Map<number, Set<number>>();
    for (const e of edges)
      for (const [a, b] of [[e.source, e.target], [e.target, e.source]] as const) {
        if (!m.has(a)) m.set(a, new Set());
        m.get(a)!.add(b);
      }
    return m;
  }, [edges]);

  const props = useRef({ nodes, edges, selected, matches, layout, near });
  props.current = { nodes, edges, selected, matches, layout, near };

  const draw = useCallback(() => {
    const s = live.current;
    s.frame = 0;
    const el = canvas.current;
    const g = el?.getContext("2d");
    if (!el || !g) return;
    const { nodes, edges, selected, matches, layout, near } = props.current;
    const css = getComputedStyle(el);
    const color = (n: string) => css.getPropertyValue(n).trim() || "#888";
    const now = performance.now();
    let moving = false;

    const t = s.start ? Math.min(1, (now - s.start) / TWEEN) : 1;
    if (t < 1) moving = true;
    for (const [id, to] of s.to) {
      const from = s.from.get(id) ?? to;
      const k = ease(t);
      s.pos.set(id, { x: from.x + (to.x - from.x) * k, y: from.y + (to.y - from.y) * k });
    }
    if (s.camTo && s.camFrom) {
      const c = Math.min(1, (now - s.camStart) / TWEEN);
      const k = ease(c);
      for (const f of ["x", "y", "k"] as const) s.cam[f] = s.camFrom[f] + (s.camTo[f] - s.camFrom[f]) * k;
      if (c < 1) moving = true;
      else s.camTo = undefined;
    }

    const dpr = devicePixelRatio || 1;
    const { w, h } = s.size;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);
    const { x: cx, y: cy, k } = s.cam;
    const at = (p: Point): Point => ({ x: w / 2 + (p.x - cx) * k, y: h / 2 + (p.y - cy) * k });

    if (layout === "terrain" && s.lines.length) {
      const fade = Math.min(1, (now - s.linesAt) / 500);
      if (fade < 1) moving = true;
      g.save();
      g.translate(w / 2 - cx * k, h / 2 - cy * k);
      g.scale(k, k);
      g.strokeStyle = color("--accent");
      s.lines.forEach((l, i) => {
        g.globalAlpha = (0.07 + l.level * 0.3) * fade;
        g.lineWidth = (i % 4 === 3 ? 1.5 : 0.8) / k;
        g.stroke(l.path);
      });
      g.restore();
      g.globalAlpha = 1;
    }

    const active = s.hover ?? selected;
    const lit = active !== undefined ? near.get(active) : undefined;
    const bright = (id: number) => (matches ? matches.has(id) : !lit || id === active || lit.has(id));

    for (const e of edges) {
      const a = s.pos.get(e.source);
      const b = s.pos.get(e.target);
      if (!a || !b) continue;
      const on = e.source === active || e.target === active || e.id === s.hoverEdge;
      // Belonging is already shown by the terrain; drawing every line would only add noise.
      if (e.type === "belongs_to" && !on && layout === "terrain") continue;
      const p = at(a);
      const q = at(b);
      if (Math.max(p.x, q.x) < 0 || Math.min(p.x, q.x) > w || Math.max(p.y, q.y) < 0 || Math.min(p.y, q.y) > h) continue;
      const m = middle(p, q);
      g.beginPath();
      g.moveTo(p.x, p.y);
      g.quadraticCurveTo(m.x, m.y, q.x, q.y);
      g.strokeStyle = on ? color(`--t-${e.type.replace(/_/g, "-")}`) : color("--text-3");
      g.globalAlpha = on ? 1 : active !== undefined || matches ? 0.16 : 0.42;
      g.lineWidth = on ? 0.8 + e.confidence * 1.8 : 0.9;
      g.setLineDash(DASH[e.type]?.split(" ").map(Number) ?? []);
      g.stroke();
      g.setLineDash([]);
      if (on && e.type !== "similar_to" && e.type !== "related_to") arrow(g, m, q);
    }
    g.globalAlpha = 1;

    // Labels compete for space: the selection first, then its neighbours, then the best connected.
    const taken: [number, number, number, number][] = [];
    const rank = (n: GraphNode) => (n.id === active ? 1e6 : 0) + (n.id === selected ? 9e5 : 0) + (lit?.has(n.id) ? 1e5 : 0) + (n.kind !== "file" ? 1e4 : 0) + n.degree;
    const order = [...nodes].sort((a, b) => rank(b) - rank(a));
    const labels: (() => void)[] = [];
    for (const n of order) {
      const p0 = s.pos.get(n.id);
      if (!p0) continue;
      const p = at(p0);
      if (p.x < -80 || p.x > w + 80 || p.y < -40 || p.y > h + 40) continue;
      const box = n.kind !== "file";
      const sel = n.id === selected;
      const strong = bright(n.id);
      const scale = Math.max(0.5, Math.min(1.25, k));
      const r = (sel ? 16 : box ? 14 : 12) * scale;
      g.globalAlpha = strong ? 1 : 0.32;
      g.beginPath();
      g.arc(p.x, p.y, r, 0, Math.PI * 2);
      g.fillStyle = color("--bg");
      g.fill();
      g.strokeStyle = sel ? color("--accent") : n.id === s.hover ? color("--text") : box ? color("--accent-dim") : color("--line-2");
      g.lineWidth = sel ? 2.2 : 1.1;
      g.stroke();
      g.save();
      g.translate(p.x, p.y);
      const gs = (box ? 0.95 : 0.82) * scale;
      g.scale(gs, gs);
      const kind = glyphFor(n);
      g.strokeStyle = color(`--c-${kind}`);
      g.lineWidth = 1.3 / gs;
      g.lineJoin = "round";
      g.stroke(glyph(kind));
      g.restore();

      const size = box ? 14 : sel ? 13.5 : 12;
      g.font = `${box || sel ? 600 : 450} ${size}px ${css.fontFamily}`;
      const text = n.name.length > 30 ? `${n.name.slice(0, 18)}…${n.name.slice(-9)}` : n.name;
      const tw = g.measureText(text).width;
      const spot: [number, number, number, number] = [p.x - tw / 2 - 5, p.y + r + 2, tw + 10, size + 5];
      const first = n.id === active || sel;
      if (!first && (k < 0.42 && !box ? !lit?.has(n.id) : false)) continue;
      if (!first && taken.some((o) => spot[0] < o[0] + o[2] && spot[0] + spot[2] > o[0] && spot[1] < o[1] + o[3] && spot[1] + spot[3] > o[1])) continue;
      taken.push(spot);
      labels.push(() => {
        g.font = `${box || sel ? 600 : 450} ${size}px ${css.fontFamily}`;
        g.globalAlpha = strong ? 1 : 0.35;
        g.textAlign = "center";
        g.textBaseline = "top";
        g.lineJoin = "round";
        g.lineWidth = 4;
        g.strokeStyle = color("--bg");
        g.strokeText(text, p.x, p.y + r + 4);
        g.fillStyle = box ? color("--accent") : first || lit?.has(n.id) ? color("--text") : color("--text-2");
        g.fillText(text, p.x, p.y + r + 4);
      });
    }
    // Drawn last and least important first, so no node covers a name.
    for (const l of labels.reverse()) l();
    g.globalAlpha = 1;
    if (moving) schedule();
  }, []);

  const schedule = useCallback(() => {
    if (!live.current.frame) live.current.frame = requestAnimationFrame(draw);
  }, [draw]);

  const moveCamera = useCallback(
    (to: Camera) => {
      const s = live.current;
      if (reduced()) s.cam = to;
      else {
        s.camFrom = { ...s.cam };
        s.camTo = to;
        s.camStart = performance.now();
      }
      schedule();
    },
    [schedule],
  );

  const fit = useCallback(() => {
    const s = live.current;
    const pts = [...s.to.values()];
    if (!pts.length || !s.size.w) return;
    const xs = pts.map((p) => p.x);
    const ys = pts.map((p) => p.y);
    const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
    // The toolbar and the legend float over the canvas.
    const room = s.size.h - TOP - BOTTOM;
    const k = Math.max(0.08, Math.min(1.5, (s.size.w - 150) / Math.max(1, x1 - x0), Math.max(80, room) / Math.max(1, y1 - y0)));
    moveCamera({ x: (x0 + x1) / 2, y: (y0 + y1) / 2 - (TOP - BOTTOM) / 2 / k, k });
  }, [moveCamera]);

  const zoom = useCallback(
    (f: number) => {
      const c = live.current.camTo ?? live.current.cam;
      moveCamera({ ...c, k: Math.max(0.08, Math.min(4, c.k * f)) });
    },
    [moveCamera],
  );
  useImperativeHandle(ref, () => ({ fit, zoom }), [fit, zoom]);

  // The layout depends on which nodes and edges exist, not on object identity.
  const shape = useMemo(() => `${layout}|${layout === "radial" ? centre : ""}|${nodes.map((n) => n.id).join()}|${edges.map((e) => e.id).join()}`, [nodes, edges, layout, centre]);
  useEffect(() => {
    const s = live.current;
    const { nodes, edges } = props.current;
    const middleId = centre !== undefined && nodes.some((n) => n.id === centre) ? centre : nodes[0]?.id;
    const to = layout === "hierarchy" ? hierarchy(nodes) : layout === "radial" && middleId !== undefined ? radial(nodes, edges, middleId) : terrain(nodes, edges, s.pos);
    s.from = new Map(
      nodes.map((n) => {
        const parent = edges.find((e) => (e.source === n.id && s.pos.has(e.target)) || (e.target === n.id && s.pos.has(e.source)));
        const origin = parent && s.pos.get(parent.source === n.id ? parent.target : parent.source);
        return [n.id, s.pos.get(n.id) ?? origin ?? to.get(n.id)!];
      }),
    );
    s.pos = new Map(s.from);
    s.to = to;
    s.start = reduced() || !s.fitted ? 0 : performance.now();
    s.lines =
      layout === "terrain"
        ? contours(nodes.map((n) => ({ ...to.get(n.id)!, weight: 1 + Math.min(12, n.degree) * 0.6 }))).map((c) => {
            const path = new Path2D();
            for (let i = 0; i < c.segments.length; i += 4) {
              path.moveTo(c.segments[i]!, c.segments[i + 1]!);
              path.lineTo(c.segments[i + 2]!, c.segments[i + 3]!);
            }
            return { level: c.level, path };
          })
        : [];
    s.linesAt = reduced() ? 0 : performance.now();
    fit();
    if (!s.fitted && s.size.w && nodes.length) {
      // The first view appears in place instead of flying in.
      if (s.camTo) s.cam = s.camTo;
      s.camTo = undefined;
      s.fitted = true;
    }
    schedule();
  }, [shape, layout, centre, fit, schedule]);

  useEffect(schedule, [selected, matches, nodes, schedule]);

  useEffect(() => {
    const el = canvas.current!;
    const o = new ResizeObserver(([e]) => {
      const s = live.current;
      const first = !s.size.w;
      s.size = { w: e!.contentRect.width, h: e!.contentRect.height };
      const dpr = devicePixelRatio || 1;
      el.width = Math.round(s.size.w * dpr);
      el.height = Math.round(s.size.h * dpr);
      if (first) {
        fit();
        if (s.camTo) s.cam = s.camTo;
        s.camTo = undefined;
        s.fitted = s.to.size > 0;
      }
      draw();
    });
    o.observe(el);
    return () => {
      o.disconnect();
      cancelAnimationFrame(live.current.frame);
      live.current.frame = 0;
    };
  }, [draw, fit]);

  const world = (e: { clientX: number; clientY: number }): Point => {
    const s = live.current;
    const r = canvas.current!.getBoundingClientRect();
    return { x: s.cam.x + (e.clientX - r.left - s.size.w / 2) / s.cam.k, y: s.cam.y + (e.clientY - r.top - s.size.h / 2) / s.cam.k };
  };
  const nodeAt = (p: Point): number | undefined => {
    const s = live.current;
    let best = 18 / Math.min(1.2, s.cam.k);
    let hit: number | undefined;
    for (const [id, q] of s.pos) {
      if (!byId.has(id)) continue;
      const d = Math.hypot(q.x - p.x, q.y - p.y);
      if (d < best) [best, hit] = [d, id];
    }
    return hit;
  };
  const edgeAt = (p: Point): GraphEdge | undefined => {
    const s = live.current;
    const reach = 6 / s.cam.k;
    return edges.find((e) => {
      const a = s.pos.get(e.source);
      const b = s.pos.get(e.target);
      if (!a || !b || (e.type === "belongs_to" && layout === "terrain")) return false;
      const m = middle(a, b);
      for (let t = 0.1; t < 0.95; t += 0.05) {
        const u = 1 - t;
        if (Math.hypot(u * u * a.x + 2 * u * t * m.x + t * t * b.x - p.x, u * u * a.y + 2 * u * t * m.y + t * t * b.y - p.y) < reach) return true;
      }
      return false;
    });
  };

  // React attaches wheel listeners as passive, which cannot stop the page from scrolling.
  useEffect(() => {
    const el = canvas.current!;
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const s = live.current;
      s.camTo = undefined;
      const before = world(e);
      s.cam.k = Math.max(0.08, Math.min(4, s.cam.k * Math.exp(-e.deltaY * 0.0014)));
      const after = world(e);
      s.cam.x += before.x - after.x;
      s.cam.y += before.y - after.y;
      schedule();
    };
    el.addEventListener("wheel", wheel, { passive: false });
    return () => el.removeEventListener("wheel", wheel);
  }, [schedule]);

  const drag = useRef<{ x: number; y: number; moved: boolean } | null>(null);
  const current = selected !== undefined ? byId.get(selected) : undefined;

  const step = (dx: number, dy: number) => {
    const s = live.current;
    const from = (selected !== undefined && s.pos.get(selected)) || { x: s.cam.x, y: s.cam.y };
    let best = Infinity;
    let hit: number | undefined;
    for (const [id, q] of s.pos) {
      if (id === selected || !byId.has(id)) continue;
      const [x, y] = [q.x - from.x, q.y - from.y];
      const along = x * dx + y * dy;
      const across = Math.abs(x * dy - y * dx);
      if (along <= 4 || across > along * 1.6) continue;
      const cost = along + across * 2;
      if (cost < best) [best, hit] = [cost, id];
    }
    if (hit === undefined) return;
    onSelect(hit);
    const q = s.to.get(hit)!;
    moveCamera({ ...(s.camTo ?? s.cam), x: q.x, y: q.y });
  };

  return (
    <div className="graph">
      <canvas
        ref={canvas}
        tabIndex={0}
        role="application"
        aria-label={`Graph of ${nodes.length} objects. Arrow keys move between them, Enter expands, plus and minus zoom.${current ? ` Selected: ${current.name}` : ""}`}
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          drag.current = { x: e.clientX, y: e.clientY, moved: false };
        }}
        onPointerMove={(e) => {
          const s = live.current;
          const d = drag.current;
          if (d) {
            const [dx, dy] = [e.clientX - d.x, e.clientY - d.y];
            if (!d.moved && Math.hypot(dx, dy) < 4) return;
            d.moved = true;
            s.camTo = undefined;
            s.cam.x -= dx / s.cam.k;
            s.cam.y -= dy / s.cam.k;
            d.x = e.clientX;
            d.y = e.clientY;
            setTip(undefined);
            schedule();
            return;
          }
          const p = world(e);
          const n = nodeAt(p);
          const edge = n === undefined ? edgeAt(p) : undefined;
          e.currentTarget.style.cursor = n !== undefined || edge ? "pointer" : "grab";
          if (n !== s.hover || edge?.id !== s.hoverEdge) {
            s.hover = n;
            s.hoverEdge = edge?.id;
            const r = e.currentTarget.getBoundingClientRect();
            setTip(
              edge
                ? { x: e.clientX - r.left, y: e.clientY - r.top, text: `${byId.get(edge.source)?.name} ${connectionLabel(edge.type).toLowerCase()} ${byId.get(edge.target)?.name}, strength ${Math.round(edge.confidence * 100)}` }
                : undefined,
            );
            schedule();
          }
        }}
        onPointerUp={(e) => {
          const d = drag.current;
          drag.current = null;
          if (d?.moved) return;
          const p = world(e);
          const n = nodeAt(p);
          const edge = n === undefined ? edgeAt(p) : undefined;
          if (edge) onSelect(edge.source, edge.id);
          else onSelect(n);
        }}
        onPointerLeave={() => {
          live.current.hover = live.current.hoverEdge = undefined;
          setTip(undefined);
          schedule();
        }}
        onDoubleClick={(e) => {
          const n = nodeAt(world(e));
          if (n !== undefined) onExpand(n);
        }}
        onKeyDown={(e) => {
          const go: Record<string, () => void> = {
            ArrowRight: () => step(1, 0),
            ArrowLeft: () => step(-1, 0),
            ArrowUp: () => step(0, -1),
            ArrowDown: () => step(0, 1),
            Enter: () => selected !== undefined && onExpand(selected),
            Escape: () => onSelect(undefined),
            "+": () => zoom(1.3),
            "=": () => zoom(1.3),
            "-": () => zoom(1 / 1.3),
            "0": fit,
          };
          const f = !e.ctrlKey && !e.altKey && go[e.key];
          if (f) {
            e.preventDefault();
            f();
          }
        }}
      />
      {tip && (
        <div className="tip" style={{ left: tip.x + 12, top: tip.y + 12 }}>
          {tip.text}
        </div>
      )}
    </div>
  );
}

const cache = new Map<string, Path2D>();
function glyph(kind: string): Path2D {
  let p = cache.get(kind);
  if (!p) cache.set(kind, (p = new Path2D(GLYPHS[kind])));
  return p;
}

const middle = (a: Point, b: Point): Point => ({ x: (a.x + b.x) / 2 + (b.y - a.y) * 0.12, y: (a.y + b.y) / 2 - (b.x - a.x) * 0.12 });

function arrow(g: CanvasRenderingContext2D, from: Point, to: Point) {
  const a = Math.atan2(to.y - from.y, to.x - from.x);
  const x = to.x - Math.cos(a) * 15;
  const y = to.y - Math.sin(a) * 15;
  g.beginPath();
  g.moveTo(x - Math.cos(a - 0.45) * 7, y - Math.sin(a - 0.45) * 7);
  g.lineTo(x, y);
  g.lineTo(x - Math.cos(a + 0.45) * 7, y - Math.sin(a + 0.45) * 7);
  g.stroke();
}
