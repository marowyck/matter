import { X } from "lucide-react";
import { useEffect, useRef, type CSSProperties, type ReactNode } from "react";
import { EmptyTerrain } from "../micrographics";

export function Modal({ label, onClose, className, children }: { label: string; onClose: () => void; className?: string; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    // jsdom has no modal dialogs; the fallback keeps components testable.
    const d = ref.current!;
    if (d.showModal) d.showModal();
    else d.setAttribute("open", "");
  }, []);
  return (
    <dialog
      ref={ref}
      className={className}
      aria-label={label}
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onMouseDown={(e) => e.target === e.currentTarget && onClose()}
    >
      {children}
    </dialog>
  );
}

export function Confirm({ title, body, action, onAnswer }: { title: string; body: string; action: string; onAnswer: (yes: boolean) => void }) {
  return (
    <Modal label={title} className="confirm" onClose={() => onAnswer(false)}>
      <h2>{title}</h2>
      <p>{body}</p>
      <menu>
        <button onClick={() => onAnswer(false)}>Cancel</button>
        <button className="primary" onClick={() => onAnswer(true)}>{action}</button>
      </menu>
    </Modal>
  );
}

/** Form that covers the inspector, so lists stay in view while editing. */
export function Panel({ title, onClose, onSubmit, submit, disabled, children }: { title: string; onClose: () => void; onSubmit?: () => void; submit?: string; disabled?: boolean; children: ReactNode }) {
  return (
    <form
      className="panel"
      aria-label={title}
      onSubmit={(e) => {
        e.preventDefault();
        onSubmit?.();
      }}
      onKeyDown={(e) => e.key === "Escape" && onClose()}
    >
      <header>
        <h2>{title}</h2>
        <IconButton label="Close" onClick={onClose}><X size={16} /></IconButton>
      </header>
      <div className="panel-body">{children}</div>
      {onSubmit && (
        <footer>
          <button type="button" onClick={onClose}>Cancel</button>
          <button className="primary" disabled={disabled}>{submit ?? "Save"}</button>
        </footer>
      )}
    </form>
  );
}

export function IconButton({ label, onClick, pressed, disabled, children }: { label: string; onClick: () => void; pressed?: boolean; disabled?: boolean; children: ReactNode }) {
  return (
    <button type="button" className="icon" aria-label={label} title={label} aria-pressed={pressed} disabled={disabled} onClick={onClick}>
      {children}
    </button>
  );
}

export function Segmented<T extends string>({ label, value, options, onChange }: { label: string; value: T; options: [T, string][]; onChange: (v: T) => void }) {
  return (
    <div className="segmented" role="group" aria-label={label}>
      {options.map(([v, name]) => (
        <button key={v} type="button" aria-pressed={v === value} onClick={() => onChange(v)}>{name}</button>
      ))}
    </div>
  );
}

export function Empty({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="empty">
      <EmptyTerrain />
      <h2>{title}</h2>
      {children}
    </div>
  );
}

export const Failed = ({ message }: { message: string }) => <p className="failed" role="alert">{message}</p>;

export const accent = (color: string) => ({ "--accent": color }) as CSSProperties;

/** Marks each occurrence of the searched words. */
export function Highlight({ text, words }: { text: string; words: string[] }) {
  const clean = words.filter(Boolean).map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  if (!clean.length) return <>{text}</>;
  const parts = text.split(new RegExp(`(${clean.join("|")})`, "gi"));
  return <>{parts.map((p, i) => (i % 2 ? <mark key={i}>{p}</mark> : p))}</>;
}

/** Snippets arrive with matches between two control characters. */
export function Snippet({ text }: { text: string }) {
  return (
    <span className="snippet">
      {text.split("\u0002").map((part, i) => {
        if (i === 0) return part;
        const [hit, rest] = part.split("\u0003");
        return <span key={i}><mark>{hit}</mark>{rest}</span>;
      })}
    </span>
  );
}
