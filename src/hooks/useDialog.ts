import { useEffect, useRef, type RefObject } from "react";

const FOCUSABLE = 'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), summary, [tabindex]:not([tabindex="-1"])';

/** The places Tab stops at inside `root`, in order. Hidden ones, and tabs that are reached with the arrow keys, are left out. */
function stops(root: HTMLElement): HTMLElement[] {
  const all = [...root.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((el) => el.tabIndex >= 0 && (el.checkVisibility?.() ?? el.getClientRects().length > 0));
  // Tab stops once in a group of radio buttons: at the chosen one, or the first when none is.
  return all.filter((el) => {
    if (!(el instanceof HTMLInputElement) || el.type !== "radio" || !el.name) return true;
    const group = all.filter((o): o is HTMLInputElement => o instanceof HTMLInputElement && o.type === "radio" && o.name === el.name);
    return el === (group.find((o) => o.checked) ?? group[0]);
  });
}

/**
 * Keyboard behaviour every dialog needs: focus moves in when it opens, Tab goes round inside it and never reaches the
 * page behind, Escape closes it, and focus goes back to whatever opened it.
 * `initial` is what gets the focus first; without it the dialog itself does (give it `tabIndex={-1}`).
 */
export function useDialog(ref: RefObject<HTMLElement>, onClose: () => void, initial?: RefObject<HTMLElement>, open = true) {
  // The newest `onClose`, so that a parent drawing again does not take the focus back to the start.
  const close = useRef(onClose);
  close.current = onClose;

  useEffect(() => {
    if (!open) return;
    const before = document.activeElement as HTMLElement | null;
    (initial?.current ?? ref.current)?.focus();
    function onKey(e: KeyboardEvent) {
      const root = ref.current;
      if (e.key === "Escape") return close.current();
      if (e.key !== "Tab" || !root) return;
      const all = stops(root);
      if (all.length === 0) return e.preventDefault();
      const [first, last] = [all[0], all[all.length - 1]];
      const at = document.activeElement;
      const outside = !root.contains(at);
      if (e.shiftKey ? at === first || at === root || outside : at === last || outside) {
        e.preventDefault();
        (e.shiftKey ? last : first).focus();
      }
    }
    // A Mac web view may skip buttons on Tab, and so step over the last stop: bring the focus back if it lands behind.
    function onFocus(e: FocusEvent) {
      const root = ref.current;
      if (root && e.target instanceof Node && !root.contains(e.target)) (stops(root)[0] ?? root).focus();
    }
    document.addEventListener("keydown", onKey);
    document.addEventListener("focusin", onFocus);
    return () => {
      document.removeEventListener("focusin", onFocus);
      document.removeEventListener("keydown", onKey);
      before?.focus?.();
    };
  }, [open, ref, initial]);
}
