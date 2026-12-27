import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, type Environment, type MatterObject, type Scope, type Status } from "../lib/ipc";

export type Section = "overview" | "explore" | "spaces" | "collections" | "timeline" | "search" | "indexing" | "settings";

export interface View {
  section: Section;
  spaceId?: number;
  collectionId?: number;
  query?: string;
  /** Object to centre the graph on. */
  focus?: number;
}

export interface Question {
  title: string;
  body: string;
  action: string;
  run: () => Promise<unknown>;
}

interface Store {
  view: View;
  go: (v: View) => void;
  selected?: number;
  select: (id?: number, link?: number) => void;
  /** Connection to point out in the inspector. */
  link?: number;
  /** Increases whenever indexed information changes. */
  version: number;
  refresh: () => void;
  status?: Status;
  env?: Environment;
  reloadEnv: () => Promise<void>;
  run: (p: Promise<unknown>, done?: string) => void;
  message?: { text: string; error: boolean };
  dismiss: () => void;
  ask: (q: Question) => void;
  question?: Question;
  answer: (yes: boolean) => void;
  panel?: ReactNode;
  openPanel: (p?: ReactNode) => void;
  openFile: (o: Pick<MatterObject, "id" | "name">) => void;
  dragging?: number[];
  setDragging: (ids?: number[]) => void;
}

const Ctx = createContext<Store | null>(null);

export function useStore(): Store {
  const s = useContext(Ctx);
  if (!s) throw new Error("useStore needs a StoreProvider");
  return s;
}

export function StoreProvider({ children }: { children: ReactNode }) {
  const [view, setView] = useState<View>({ section: "overview" });
  const [selected, setSelected] = useState<number>();
  const [link, setLink] = useState<number>();
  const [version, setVersion] = useState(0);
  const [status, setStatus] = useState<Status>();
  const [env, setEnv] = useState<Environment>();
  const [message, setMessage] = useState<{ text: string; error: boolean }>();
  const [question, setQuestion] = useState<Question>();
  const [panel, openPanel] = useState<ReactNode>();
  const [dragging, setDragging] = useState<number[]>();

  const refresh = useCallback(() => setVersion((v) => v + 1), []);
  const run = useCallback(
    (p: Promise<unknown>, done?: string) => {
      p.then(
        () => {
          refresh();
          if (done) setMessage({ text: done, error: false });
        },
        (e: unknown) => setMessage({ text: String(e), error: true }),
      );
    },
    [refresh],
  );
  const reloadEnv = useCallback(async () => {
    const e = await api.environment();
    setEnv(e);
    if (e.notice) setMessage({ text: e.notice, error: true });
  }, []);

  useEffect(() => {
    const subs = [api.onStatus(setStatus), api.onChanged(refresh), api.onNotice(() => run(reloadEnv()))];
    run(Promise.all([api.status().then(setStatus), reloadEnv()]));
    return () => subs.forEach((s) => void s.then((off) => off()));
  }, [refresh, run, reloadEnv]);

  // Errors stay until dismissed; confirmations leave on their own.
  useEffect(() => {
    if (!message || message.error) return;
    const t = setTimeout(() => setMessage(undefined), 4000);
    return () => clearTimeout(t);
  }, [message]);

  const value = useMemo<Store>(
    () => ({
      view,
      go: (v) => {
        openPanel(undefined);
        setView(v);
      },
      selected,
      select: (id, l) => {
        setSelected(id);
        setLink(l);
        openPanel(undefined);
      },
      link,
      version,
      refresh,
      status,
      env,
      reloadEnv,
      run,
      message,
      dismiss: () => setMessage(undefined),
      ask: setQuestion,
      question,
      answer: (yes) => {
        if (yes && question) run(question.run());
        setQuestion(undefined);
      },
      panel,
      openPanel,
      openFile: (o) =>
        run(
          api.open(o.id).then((r) => {
            if (r === "needsConfirmation")
              setQuestion({
                title: `Run ${o.name}?`,
                body: "Windows runs this type of file as a program. Continue only if you trust it.",
                action: "Run file",
                run: () => api.open(o.id, true),
              });
          }),
        ),
      dragging,
      setDragging,
    }),
    [view, selected, link, version, refresh, status, env, reloadEnv, run, message, question, panel, dragging],
  );
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

interface Data<T> {
  data?: T;
  error?: string;
  loading: boolean;
}

/**
 * Loads data and reloads it when `deps` or the index change. While a request is
 * running, further index changes are merged into one, so fast indexing cannot
 * pile up queries.
 */
export function useData<T>(load: () => Promise<T>, deps: unknown[], delay = 0): Data<T> {
  const { version } = useStore();
  const [state, setState] = useState<Data<T>>({ loading: true });
  const latest = useRef(load);
  latest.current = load;
  const key = JSON.stringify(deps);
  const job = useRef({ key: "", busy: false, again: false });

  useEffect(() => {
    const j = job.current;
    const fresh = j.key !== key;
    if (!fresh && j.busy) {
      j.again = true;
      return;
    }
    j.key = key;
    if (fresh) setState((s) => ({ ...s, loading: true }));
    const start = () => {
      if (job.current.key !== key) return;
      j.busy = true;
      j.again = false;
      latest.current().then(
        (data) => settle({ data, loading: false }),
        (e: unknown) => settle({ error: String(e), loading: false }),
      );
    };
    const settle = (s: Data<T>) => {
      // A slow answer to an older question never replaces a newer one.
      if (job.current.key !== key) return;
      j.busy = false;
      setState(s);
      if (j.again) start();
    };
    if (fresh && delay) {
      const t = setTimeout(start, delay);
      return () => clearTimeout(t);
    }
    start();
  }, [key, version, delay]);

  return state;
}

export const scopeOf = (v: View): Scope => ({ spaceId: v.spaceId, collectionId: v.collectionId });
