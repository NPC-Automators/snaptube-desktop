// toast.js — transient feedback + confirmation dialogs.
//
// Port of the Kotlin shell's two feedback primitives:
//   * SnackbarHost / SnackbarHostState.showSnackbar(...) in Main.kt —
//     short-lived, auto-dismissing messages stacked at the bottom of
//     the window (queued downloads, playback failures, "Moved to
//     private Vault", conversion results, …).
//   * AlertDialog in DownloadTabScreen.kt / PlayTabScreen.kt — a modal
//     question with a confirm button (brand-coloured, bold) and a
//     "Cancel" dismiss button; dismissing via the backdrop or the
//     dismiss button means "no".
//
// Exports (per rust/CONTRACT.md brief for this module):
//   toast(msg)                 -> show an informational toast
//   toastError(e)              -> show an error toast from an Error /
//                                 string / Tauri error string
//   confirmDialog(msg)         -> Promise<boolean>, true only when the
//                                 user explicitly confirms
//
// Vanilla ES module, no framework, no CDN. This module never talks to
// the Tauri backend (so it does not go through js/api.js): it is pure
// DOM. All user/backend text is assigned via textContent only —
// messages routinely contain URLs and raw backend error strings and
// must never be parsed as HTML.

// ---------------------------------------------------------------------------
// Toasts
// ---------------------------------------------------------------------------

/** Auto-dismiss delay for normal toasts (matches main.js). */
const TOAST_TIMEOUT_MS = 4200;

/** Errors stay up longer so they can actually be read. */
const ERROR_TOAST_TIMEOUT_MS = 6500;

/** Never stack more than this many toasts; the oldest is dropped. */
const MAX_TOASTS = 4;

let toastRoot = null;

/**
 * The toast stack element: the #toast-root declared in index.html
 * (given the shared .toast-container positioning from app.css), an
 * existing .toast-container, or a container created on demand so the
 * module also works on pages without the root element.
 */
function ensureToastRoot() {
  if (toastRoot && document.body.contains(toastRoot)) return toastRoot;

  toastRoot =
    document.getElementById("toast-root") ||
    document.getElementById("toast-container") ||
    document.querySelector(".toast-container");
  if (!toastRoot) {
    toastRoot = document.createElement("div");
    toastRoot.id = "toast-root";
    document.body.appendChild(toastRoot);
  }
  toastRoot.classList.add("toast-root", "toast-container");
  toastRoot.setAttribute("role", "status");
  toastRoot.setAttribute("aria-live", "polite");
  toastRoot.setAttribute("aria-atomic", "false");
  return toastRoot;
}

/** Normalise any toast input to a plain message string. */
function messageOf(input) {
  if (input == null) return "";
  if (input instanceof Error) return input.message || String(input);
  if (typeof input === "object") {
    return String(input.message || input.error || "");
  }
  return String(input);
}

/**
 * Core renderer. `kind` is "info" | "success" | "error" and maps to
 * the .toast.<kind> styles in app.css.
 */
function showToast(input, kind = "info", timeoutMs = TOAST_TIMEOUT_MS) {
  const message = messageOf(input).trim();
  if (!message) return null;

  const root = ensureToastRoot();
  while (root.children.length >= MAX_TOASTS) {
    root.firstElementChild.remove();
  }

  const el = document.createElement("div");
  el.className = `toast ${kind}`;
  el.dataset.type = kind;
  if (kind === "error") el.setAttribute("role", "alert");

  const text = document.createElement("span");
  text.className = "toast-message";
  text.textContent = message;
  el.appendChild(text);

  const close = document.createElement("button");
  close.type = "button";
  close.className = "toast-close";
  close.textContent = "×";
  close.setAttribute("aria-label", "Dismiss");
  el.appendChild(close);

  let timer = null;
  const dismiss = () => {
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
    el.remove();
  };
  const restart = () => {
    if (timer !== null) clearTimeout(timer);
    timer = setTimeout(dismiss, timeoutMs);
  };

  close.addEventListener("click", dismiss);
  // Hovering pauses the countdown so a long message can be read.
  el.addEventListener("mouseenter", () => {
    if (timer !== null) clearTimeout(timer);
    timer = null;
  });
  el.addEventListener("mouseleave", restart);

  restart();
  root.appendChild(el);
  return el;
}

/**
 * Show an informational toast.
 *
 * @param {string|Error|{message?: string, type?: string}} msg
 *   The message to show. An optional second argument may override the
 *   kind: toast(msg, "success") or toast(msg, { type, timeoutMs }).
 */
export function toast(msg, options) {
  let kind = "info";
  let timeoutMs = TOAST_TIMEOUT_MS;
  if (typeof options === "string") {
    kind = options;
  } else if (options && typeof options === "object") {
    if (options.type) kind = options.type;
    if (options.kind) kind = options.kind;
    if (Number.isFinite(options.timeoutMs)) timeoutMs = options.timeoutMs;
    if (Number.isFinite(options.durationMs)) timeoutMs = options.durationMs;
  } else if (msg && typeof msg === "object" && !(msg instanceof Error)) {
    if (msg.type) kind = msg.type;
    if (msg.kind) kind = msg.kind;
  }
  if (kind === "error") timeoutMs = Math.max(timeoutMs, ERROR_TOAST_TIMEOUT_MS);
  showToast(msg, kind, timeoutMs);
}

/**
 * Show an error toast. Accepts an Error, a Tauri rejection string, or
 * any value messageOf() understands; unknown/empty values fall back to
 * a generic message so a failure is never silently swallowed. The
 * original value is also logged for diagnosis.
 *
 * @param {unknown} e
 */
export function toastError(e) {
  console.error("[snaptube] error:", e);
  const message = messageOf(e).trim() || "Something went wrong.";
  showToast(message, "error", ERROR_TOAST_TIMEOUT_MS);
}

// ---------------------------------------------------------------------------
// Confirm dialog
// ---------------------------------------------------------------------------

/** Dialogs are shown one at a time; further calls queue in order. */
let confirmChain = Promise.resolve();

/**
 * Ask the user a yes/no question in a modal dialog (the AlertDialog
 * port). Resolves true only on an explicit confirm click; Cancel, the
 * backdrop, and Escape all resolve false, matching the Kotlin
 * onDismissRequest = "no change" behaviour.
 *
 * @param {string} msg  Question / explanation shown in the dialog body.
 * @param {object} [options]
 * @param {string} [options.title]        Optional heading above the message.
 * @param {string} [options.confirmLabel] Confirm button text (default "OK").
 * @param {string} [options.cancelLabel]  Cancel button text (default "Cancel").
 * @param {boolean} [options.danger]      Style the confirm button as
 *                                        destructive (.btn-danger) and
 *                                        focus Cancel first.
 * @returns {Promise<boolean>}
 */
export function confirmDialog(msg, options = {}) {
  const run = () => showConfirmDialog(msg, options || {});
  const result = confirmChain.then(run, run);
  // Keep the chain alive even if a dialog render ever throws.
  confirmChain = result.then(
    () => undefined,
    () => undefined,
  );
  return result;
}

function showConfirmDialog(msg, options) {
  return new Promise((resolve) => {
    const message = messageOf(msg).trim();
    const title = options.title ? String(options.title) : "";
    const confirmLabel = options.confirmLabel
      ? String(options.confirmLabel)
      : "OK";
    const cancelLabel = options.cancelLabel
      ? String(options.cancelLabel)
      : "Cancel";
    const danger = Boolean(options.danger);

    // Host: the shared #modal-root from index.html when present (it is
    // the generic root for "vault PIN, confirmations, …"), otherwise a
    // private overlay appended to <body>.
    const host = document.getElementById("modal-root");
    const usingHost = Boolean(host);
    const wasHidden = usingHost ? host.hidden : false;
    if (usingHost) host.hidden = false;

    const overlay = document.createElement("div");
    overlay.className = "modal-overlay dialog-overlay confirm-overlay";

    const dialog = document.createElement("div");
    dialog.className = "dialog confirm-dialog";
    dialog.setAttribute("role", "alertdialog");
    dialog.setAttribute("aria-modal", "true");

    const previouslyFocused = document.activeElement;

    let titleEl = null;
    if (title) {
      titleEl = document.createElement("h2");
      titleEl.className = "dialog-title modal-title confirm-title";
      titleEl.id = `confirm-title-${Date.now()}`;
      titleEl.textContent = title;
      dialog.setAttribute("aria-labelledby", titleEl.id);
      dialog.appendChild(titleEl);
    }

    const body = document.createElement("p");
    body.className = "confirm-message";
    body.id = `confirm-message-${Date.now()}`;
    body.textContent = message;
    dialog.setAttribute("aria-describedby", body.id);
    dialog.appendChild(body);

    const footer = document.createElement("div");
    footer.className = "dialog-footer modal-footer confirm-actions";

    const cancelBtn = document.createElement("button");
    cancelBtn.type = "button";
    cancelBtn.className = "btn btn-ghost confirm-cancel";
    cancelBtn.textContent = cancelLabel;

    const confirmBtn = document.createElement("button");
    confirmBtn.type = "button";
    confirmBtn.className = danger
      ? "btn btn-danger confirm-ok"
      : "btn btn-primary confirm-ok";
    confirmBtn.textContent = confirmLabel;

    footer.appendChild(cancelBtn);
    footer.appendChild(confirmBtn);
    dialog.appendChild(footer);
    overlay.appendChild(dialog);
    (usingHost ? host : document.body).appendChild(overlay);

    let settled = false;
    const finish = (value) => {
      if (settled) return;
      settled = true;
      document.removeEventListener("keydown", onKeyDown, true);
      overlay.remove();
      if (usingHost && wasHidden && host.childElementCount === 0) {
        host.hidden = true;
      }
      if (
        previouslyFocused &&
        previouslyFocused !== document.body &&
        typeof previouslyFocused.focus === "function" &&
        document.contains(previouslyFocused)
      ) {
        previouslyFocused.focus();
      }
      resolve(value);
    };

    const onKeyDown = (event) => {
      if (event.key === "Escape") {
        event.preventDefault();
        finish(false);
      } else if (event.key === "Tab") {
        // Minimal focus trap: keep Tab cycling between the two buttons.
        const focusables = [cancelBtn, confirmBtn];
        const index = focusables.indexOf(document.activeElement);
        if (event.shiftKey && index <= 0) {
          event.preventDefault();
          focusables[focusables.length - 1].focus();
        } else if (!event.shiftKey && index === focusables.length - 1) {
          event.preventDefault();
          focusables[0].focus();
        }
      }
    };

    cancelBtn.addEventListener("click", () => finish(false));
    confirmBtn.addEventListener("click", () => finish(true));
    // Backdrop click dismisses (= false), like onDismissRequest; clicks
    // inside the dialog itself do not.
    overlay.addEventListener("click", (event) => {
      if (event.target === overlay) finish(false);
    });
    document.addEventListener("keydown", onKeyDown, true);

    // Safe default focus: the confirm button normally, Cancel for
    // destructive actions so Enter cannot trigger them by accident.
    (danger ? cancelBtn : confirmBtn).focus();
  });
}
