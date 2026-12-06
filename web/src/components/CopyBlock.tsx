import { useState } from "react";
import { Check, Copy } from "lucide-react";

export function CopyBlock({ code, label = "Code" }: { code: string; label?: string }) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      setCopied(false);
    }
  };
  return (
    <div className="code-wrap">
      <code className="code" aria-label={label}>
        {code}
      </code>
      <button type="button" className="copy" onClick={copy} aria-label={`Copy ${label}`}>
        {copied ? <Check size={12} aria-hidden="true" /> : <Copy size={12} aria-hidden="true" />}
        {copied ? " Copied" : " Copy"}
      </button>
    </div>
  );
}

export function Command({ children }: { children: string }) {
  return <CopyBlock code={children} label="command" />;
}
