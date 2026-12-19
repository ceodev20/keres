import { useRef, useState } from "react";
import type { ReactNode } from "react";
import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  ClipboardPaste,
  Copy,
  CornerDownLeft,
  Delete,
  Keyboard,
  LogOut,
  Maximize,
  MoreHorizontal,
  RotateCw,
  Search,
  Undo2,
} from "lucide-react";

export type CloudKey =
  "Escape" | "Tab" | "Enter" | "Backspace" | "ArrowLeft" | "ArrowUp" | "ArrowDown" | "ArrowRight";

export type CloudMacro = "selectAll" | "cut" | "undo" | "find" | "reload" | "back" | "forward";

export type CloudModifier = "ctrl" | "shift" | "alt";

export interface CloudBrowserBarProps {
  state: "starting" | "connecting" | "connected" | "reconnecting" | "error";
  keyboardOpen: boolean;
  modifiers: Record<CloudModifier, boolean>;
  canCopy: boolean;
  blocked: boolean;
  onToggleKeyboard: () => void;
  onModifier: (modifier: CloudModifier) => void;
  onKey: (key: CloudKey) => void;
  onMacro: (macro: CloudMacro) => void;
  onPaste: () => void;
  onCopy: () => void;
  onFullscreen: () => void;
  onClose: () => void;
}

const statusLabel: Record<CloudBrowserBarProps["state"], string> = {
  starting: "Starting",
  connecting: "Connecting",
  connected: "Connected",
  reconnecting: "Reconnecting",
  error: "Not connected",
};

export function CloudBrowserBar({
  state,
  keyboardOpen,
  modifiers,
  canCopy,
  blocked,
  onToggleKeyboard,
  onModifier,
  onKey,
  onMacro,
  onPaste,
  onCopy,
  onFullscreen,
  onClose,
}: CloudBrowserBarProps) {
  const [moreOpen, setMoreOpen] = useState(false);
  const lastPointerAction = useRef(0);
  const activate = (action: () => void) => ({
    onPointerDown: (event: React.PointerEvent<HTMLButtonElement>) => {
      event.preventDefault();
      lastPointerAction.current = Date.now();
      action();
    },
    onClick: (event: React.MouseEvent<HTMLButtonElement>) => {
      if (event.detail === 0 && Date.now() - lastPointerAction.current > 400) action();
    },
  });

  const button = (label: ReactNode, action: () => void, extra = "", disabled = false) => (
    <button
      type="button"
      className={`cloud-bar-btn ${extra}`}
      disabled={blocked || disabled}
      {...activate(action)}
    >
      {label}
    </button>
  );
  const moreButton = (label: ReactNode, action: () => void, extra = "") =>
    button(
      label,
      () => {
        action();
        setMoreOpen(false);
      },
      extra,
    );

  return (
    <div
      className={`cloud-bar ${keyboardOpen ? "keyboard-open" : ""}`}
      role="toolbar"
      aria-label="Cloud browser controls"
    >
      <div className="cloud-bar-pinned">
        <span
          className={`cloud-bar-dot ${state === "connected" ? "green" : state === "error" ? "red" : "amber"}`}
          title={statusLabel[state]}
          aria-label={statusLabel[state]}
        />
        <button
          type="button"
          className={`cloud-bar-btn ${keyboardOpen ? "active" : ""}`}
          disabled={blocked}
          {...activate(onToggleKeyboard)}
          aria-label={keyboardOpen ? "Close keyboard" : "Open keyboard"}
          title={keyboardOpen ? "Hide keyboard" : "Show keyboard"}
        >
          <Keyboard size={17} />
        </button>
      </div>

      <div className="cloud-bar-scroll" aria-label="Browser controls">
        {button(<ArrowLeft size={15} aria-label="Back" />, () => onMacro("back"), "icon")}
        {button(<ArrowRight size={15} aria-label="Forward" />, () => onMacro("forward"), "icon")}
        {button(<RotateCw size={15} aria-label="Reload" />, () => onMacro("reload"), "icon")}
        {button("All", () => onMacro("selectAll"))}
        {button(<Copy size={15} aria-label="Copy from browser" />, onCopy, "icon", !canCopy)}
        {button(<ClipboardPaste size={15} aria-label="Paste from phone" />, onPaste, "icon")}
        <button
          type="button"
          className="cloud-bar-btn icon"
          disabled={blocked}
          {...activate(() => setMoreOpen((value) => !value))}
          aria-label="More browser controls"
          title="More"
          aria-expanded={moreOpen}
        >
          <MoreHorizontal size={17} />
        </button>
      </div>

      <div className="cloud-bar-pinned right">
        <button
          type="button"
          className="cloud-bar-btn close"
          {...activate(onClose)}
          aria-label="Quit cloud browser"
          title="Quit"
        >
          <LogOut size={15} />
          <span className="cloud-bar-quit-label">Quit</span>
        </button>
      </div>

      {moreOpen && !blocked ? (
        <div className="cloud-more" role="menu" aria-label="More browser controls">
          <div className="cloud-more-grid">
            {moreButton("Esc", () => onKey("Escape"))}
            {moreButton("Tab", () => onKey("Tab"))}
            {moreButton(
              <ArrowLeft size={15} aria-label="Left" />,
              () => onKey("ArrowLeft"),
              "icon",
            )}
            {moreButton(<ArrowUp size={15} aria-label="Up" />, () => onKey("ArrowUp"), "icon")}
            {moreButton(
              <ArrowDown size={15} aria-label="Down" />,
              () => onKey("ArrowDown"),
              "icon",
            )}
            {moreButton(
              <ArrowRight size={15} aria-label="Right" />,
              () => onKey("ArrowRight"),
              "icon",
            )}
            {moreButton(
              <CornerDownLeft size={15} aria-label="Enter" />,
              () => onKey("Enter"),
              "icon",
            )}
            {moreButton(
              <Delete size={15} aria-label="Backspace" />,
              () => onKey("Backspace"),
              "icon",
            )}
            {moreButton("Ctrl", () => onModifier("ctrl"), modifiers.ctrl ? "active" : "")}
            {moreButton("Shift", () => onModifier("shift"), modifiers.shift ? "active" : "")}
            {moreButton("Alt", () => onModifier("alt"), modifiers.alt ? "active" : "")}
            {moreButton("Cut", () => onMacro("cut"))}
            {moreButton(<Undo2 size={15} aria-label="Undo" />, () => onMacro("undo"), "icon")}
            {moreButton(<Search size={15} aria-label="Find" />, () => onMacro("find"), "icon")}
            {moreButton(<Maximize size={15} aria-label="Fullscreen" />, onFullscreen, "icon")}
          </div>
        </div>
      ) : null}
    </div>
  );
}
