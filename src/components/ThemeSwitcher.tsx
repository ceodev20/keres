import { Monitor, Moon, Sun } from "lucide-react";

import { useThemeStore, type ThemeChoice } from "../stores/themeStore";

const OPTIONS: { value: ThemeChoice; label: string; icon: typeof Sun }[] = [
  { value: "light", label: "Light", icon: Sun },
  { value: "dark", label: "Dark", icon: Moon },
  { value: "system", label: "System", icon: Monitor },
];

export function ThemeSwitcher() {
  const choice = useThemeStore((state) => state.choice);
  const setChoice = useThemeStore((state) => state.setChoice);

  return (
    <div
      role="radiogroup"
      aria-label="Theme"
      data-testid="theme-switcher"
      className="flex items-center gap-0.5 rounded-xl border border-line bg-surface2 p-0.5"
    >
      {OPTIONS.map(({ value, label, icon: Icon }) => (
        <button
          key={value}
          type="button"
          role="radio"
          aria-checked={choice === value}
          aria-label={`${label} theme`}
          title={`${label} theme`}
          onClick={() => setChoice(value)}
          className={`rounded-lg p-1.5 transition-all duration-150 focus-visible:outline-2 focus-visible:outline-brand-500 ${
            choice === value
              ? "bg-surface text-brand-600 shadow-sm dark:text-brand-300"
              : "text-faint hover:text-text"
          }`}
        >
          <Icon size={15} aria-hidden="true" />
        </button>
      ))}
    </div>
  );
}
